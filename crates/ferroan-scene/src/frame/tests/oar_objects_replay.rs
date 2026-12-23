// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame driver of the OAR object load (Q219b), driven end to end over a
//! small archive: the admission, the queue the region's reader feeds and one
//! frame drains, and the three things the commit leaves behind — the scene, the
//! updates a connected viewer is sent, and the rows handed to the store.
//!
//! Every expectation is the pin's own, recorded in
//! `fixtures/oar-objects/load.json` by `tools/oar-objects-oracle` calling the
//! private `LoadObjects` on a bare `Scene` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. This test reads the case's
//! members, its options and its recorded placement out of that file and drives
//! the archive through [`crate::oar::drive::run`] and [`TerrainFrame`]; it
//! decodes nothing itself. What it asserts is the frame half of the pin's one
//! run — `DeleteAllSceneObjects` at `ArchiveReadRequest.cs` 556, the
//! `AddRestoredSceneObject(sceneObject, true, false)` at 781 whose
//! `attachToBackup` mark is the store row below, the
//! `ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)` at `SceneGraph.cs`
//! 523-524 that the three-argument overload reaches by forwarding
//! `sendClientUpdates: true` (`Scene.cs` 2806-2809), and the telehub fix-up's
//! `RegionSettings.Save()` at 775.
//!
//! The placement decisions those cases record — the rotation, the bounding
//! cube, the displacement clip, the merge skip and replace, the id reset, the
//! owner rewrite — are `oar/objects/tests.rs`'s, and this test does not repeat
//! them. It picks the cases whose members are all owned by an account the
//! fixture's own grid knows, so a reader whose lookups answer "every id exists"
//! places exactly what the pin placed.
//!
//! The archive is a hand-built tar and not a round trip through this crate's
//! `TarWriter`, because a container built by the writer would prove the reader
//! against itself. The four builders below are the crate's fourth copy of them
//! (`oar/mod.rs`, `oar/assets.rs`, `oar/settings.rs` and `oar/objects/tests.rs`
//! each hold one); they are not shared because the other three live in
//! `#[cfg(test)]` scopes inside the `oar` module, and sharing them would mean
//! editing files this branch does not own.

use super::*;

use std::future::Future;

use serde_json::Value;

use crate::environment_door::{SettingsSave, SettingsSaveInbox};
use crate::oar::drive;
use crate::oar::{OarObjectsJob, OarSource, ObjectOptions, SceneObjects, SimulatorRegion};
use crate::oar_owners::{OwnerLookups, OwnerOptions};
use crate::settings::SpawnPoint;

/// The pin's own recording: six `ToXml2Format` documents and what the pin's
/// `LoadObjects` returned for thirteen combinations of options, scene seed and
/// archive.
const LOAD_FIXTURE: &str = include_str!("../../../../../fixtures/oar-objects/load.json");

/// The region the fixture's own replay loads into, and the owner the test frame's
/// parcels are built for.
const REGION: Uuid = Uuid::nil();
const OWNER: Uuid = Uuid::from_u128(219);

fn fixture() -> Value {
    serde_json::from_str(LOAD_FIXTURE).expect("the recorded fixture reads")
}

/// One case by the name the oracle gave it.
fn fixture_case(fixture: &Value, name: &str) -> Value {
    fixture["cases"]
        .as_array()
        .expect("the fixture carries cases")
        .iter()
        .find(|case| case["input"]["name"] == *name)
        .unwrap_or_else(|| panic!("the fixture has no case named {name}"))
        .clone()
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

fn triple(value: &Value) -> [f32; 3] {
    let items = value.as_array().expect("the fixture records a triple");
    let mut out = [0.0f32; 3];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64().expect("a triple is numbers") as f32;
    }
    out
}

/// A quaternion, which is four numbers and not three: the rotation the pin
/// records is `SceneObjectPart.Rotation`, an `LLQuaternion`.
fn quad(value: &Value) -> [f32; 4] {
    let items = value.as_array().expect("the fixture records a quaternion");
    let mut out = [0.0f32; 4];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64().expect("a quaternion is numbers") as f32;
    }
    out
}

fn control_xml() -> &'static [u8] {
    b"<archive major_version=\"0\" minor_version=\"8\">\n\
      <id>11111111-1111-1111-1111-111111111111</id>\n\
      <size_in_meters>256,256</size_in_meters></archive>"
}

fn header(path: &str, size: i32) -> Vec<u8> {
    let mut head = vec![0u8; 512];
    head[..path.len()].copy_from_slice(path.as_bytes());
    head[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
    head[156] = b'0';
    head
}

fn member(path: &str, data: &[u8]) -> Vec<u8> {
    let mut bytes = header(path, i32::try_from(data.len()).unwrap());
    bytes.extend(data);
    if !data.len().is_multiple_of(512) {
        bytes.extend(vec![0u8; 512 - (data.len() % 512)]);
    }
    bytes
}

/// One uncompressed tar: the control file, then the members, then the trailer.
fn archive(members: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = member("archive.xml", control_xml());
    for (name, data) in members {
        bytes.extend(member(name, data));
    }
    bytes.extend(vec![0u8; 1024]);
    bytes
}

/// The archive one case loads: the control file, then each member the case
/// names, in order, under the `objects/` prefix the walk keeps. The names are
/// this test's own — the walk matches on the prefix and not on the file name —
/// and the unreadable member is the fixture's own malformed document.
fn case_archive(fixture: &Value, case: &Value) -> Vec<u8> {
    let unreadable = fixture["unreadable"]
        .as_str()
        .expect("the fixture names its unreadable member");
    let members: Vec<(String, Vec<u8>)> = case["input"]["members"]
        .as_array()
        .expect("a case names its members")
        .iter()
        .enumerate()
        .map(|(index, named)| {
            let named = named.as_str().expect("a member is a name");
            let text = if named == unreadable {
                fixture["unreadableXml"]
                    .as_str()
                    .expect("the fixture records the unreadable document")
                    .to_owned()
            } else {
                fixture["objects"][named]
                    .as_str()
                    .unwrap_or_else(|| panic!("the fixture has no document for {named}"))
                    .to_owned()
            };
            (format!("objects/{index}.xml"), text.into_bytes())
        })
        .collect();
    archive(&members)
}

/// The job one case drives, built the way `ArchiverModule` builds it: the
/// bounding options only when the case has one, and `--no-objects` never,
/// because that gate is `DearchiveRegion`'s at 477 and `LoadObjects` does not
/// read it.
///
/// The region is the nil uuid the fixture's own replay loads into, and the live
/// state is seeded from the case's telehub, spawn points and pre-existing roots.
/// That state is the caller's and not the frame's: the load reads it and the
/// frame applies what the walk decided, so the job carries it in and nothing
/// carries it back. [`docs/found/Q219b.md`](../../../../../docs/found/Q219b.md)
/// records where that leaves the region's own startup state.
fn case_job(fixture: &Value, case: &Value) -> OarObjectsJob {
    let input = &case["input"];
    let estate_owner = uuid(
        fixture["estateOwner"]
            .as_str()
            .expect("the fixture names an estate owner"),
    );
    let side = fixture["regionSize"]
        .as_u64()
        .expect("the fixture names a region size") as u32;
    let mut options = ObjectOptions::new([side, side]);
    options.merge = input["merge"].as_bool().expect("a case records --merge");
    options.merge_replace_objects = input["mergeReplaceObjects"]
        .as_bool()
        .expect("a case records --mergeReplaceObjects");
    options.displacement = triple(&input["displacement"]);
    options.rotation = input["rotation"]
        .as_f64()
        .expect("a case records --rotation") as f32;
    if input["boundingOrigin"].is_array() {
        options = options.with_bounding_origin(triple(&input["boundingOrigin"]));
    }
    if input["boundingSize"].is_array() {
        options = options.with_bounding_size(triple(&input["boundingSize"]));
    }
    let mut owners = OwnerOptions::new(None, estate_owner);
    owners.no_default_user = input["noDefaultUser"]
        .as_bool()
        .expect("a case records --no-defaultuser");
    owners.lookup_aliases = input["lookupAliases"]
        .as_bool()
        .expect("a case records --lookup-aliases");

    let root = SimulatorRegion {
        id: REGION,
        loc_x: 0,
        loc_y: 0,
    };
    let spawn_points: Vec<SpawnPoint> = input["spawnPoints"]
        .as_array()
        .expect("a case records its spawn points")
        .iter()
        .map(|point| SpawnPoint {
            yaw: point["yaw"].as_f64().expect("a spawn point") as f32,
            pitch: point["pitch"].as_f64().expect("a spawn point") as f32,
            distance: point["distance"].as_f64().expect("a spawn point") as f32,
        })
        .collect();
    let roots: Vec<Uuid> = input["seedLive"]
        .as_array()
        .expect("a case records its seeded roots")
        .iter()
        .map(|named| {
            let named = named.as_str().expect("a seeded root is a name");
            uuid(
                fixture["archived"][named]["parts"][0]["uuid"]
                    .as_str()
                    .unwrap_or_else(|| panic!("the fixture has no archived view for {named}")),
            )
        })
        .collect();
    let mut live = std::collections::HashMap::new();
    live.insert(
        REGION,
        SceneObjects {
            telehub: input["telehub"]
                .as_str()
                .map(uuid)
                .unwrap_or_else(Uuid::nil),
            spawn_points,
            roots,
        },
    );

    OarObjectsJob {
        bytes: Arc::from(case_archive(fixture, case).into_boxed_slice()),
        source: OarSource::TarNoSeek,
        root: SimulatorRegion {
            id: root.id,
            loc_x: root.loc_x,
            loc_y: root.loc_y,
        },
        scenes: vec![root],
        live,
        options,
        owners,
    }
}

/// Every account and every group exists, so the owner rewrite keeps every id
/// and these tests read the frame's decisions and not the rewrite's. The same
/// stand-in `oar/objects/tests.rs` and `oar/drive.rs` hold, for the same reason
/// and copied rather than shared for the reason this module's head gives.
struct Known;

impl OwnerLookups for Known {
    fn user_exists(&mut self, _id: Uuid) -> impl Future<Output = bool> + Send {
        let exists = true;
        async move { exists }
    }
    fn group_exists(&mut self, _id: Uuid) -> impl Future<Output = bool> + Send {
        let exists = true;
        async move { exists }
    }
    fn alias_user(&mut self, _alias: Uuid) -> impl Future<Output = Option<Uuid>> + Send {
        let user: Option<Uuid> = None;
        async move { user }
    }
    fn add_creator_user(&mut self, _id: Uuid, _creator_data: &str) {}
}

/// A frame with a connected viewer and the region's reader running: the three
/// things one admitted load needs. The reader is on a runtime of its own, as the
/// region's is, and the settings queue is taken so the telehub save is observable
/// here where the store is not — the row is `ferroan-region`'s write worker's and
/// no `ferroan-scene` test can see it.
fn driven_frame(
    agent: u128,
) -> (
    TerrainFrame,
    Arc<ViewerFeed>,
    SettingsSaveInbox,
    tokio::runtime::Runtime,
) {
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let (_local_id, feed, _seeds) = attach(&frame, Uuid::from_u128(agent));
    let settings = frame
        .settings_save_inbox()
        .expect("the region holds a settings-save queue");
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));
    (frame, feed, settings, runtime)
}

/// Start one load and wait for its admission, which is not its outcome.
fn admit(frame: &TerrainFrame, fixture: &Value, case: &Value) -> Result<(), OarObjectsRefusal> {
    let job = case_job(fixture, case);
    frame
        .oar_objects_start(job)
        .expect("a running frame answers")
        .blocking_wait()
        .expect("the frame answered the admission")
}

/// Wait for the walk's tail, which is the last message the frame drains.
fn drained(frame: &TerrainFrame) -> OarObjectState {
    wait_until(frame, |frame| frame.oar_objects_state().tail.is_some());
    frame.oar_objects_state()
}

fn assert_close(got: &[f32], want: &[f32], tolerance: f32, at: &str) {
    assert_eq!(got.len(), want.len(), "{at}: length");
    for axis in 0..got.len() {
        assert!(
            (got[axis] - want[axis]).abs() <= tolerance,
            "{at} component {axis}: Ferroan {} and the pin {} differ by more than {tolerance:e}",
            got[axis],
            want[axis]
        );
    }
}

/// What one group holds, read the same way from the scene and from the batch the
/// store is handed.
fn group_facts(frame: &TerrainFrame, root: u32) -> (String, Uuid, [f32; 3], Uuid) {
    let view = frame.objects.view(root).expect("a root has a view");
    (
        view.part.name.clone(),
        view.part.uuid,
        view.part.group_position,
        view.part.owner_id,
    )
}

/// The placed objects one case recorded, against the scene the frame left.
fn assert_placed(frame: &TerrainFrame, case: &Value) -> usize {
    let expected = &case["expected"];
    let entities = expected["entityCount"]
        .as_u64()
        .expect("the pin counted entities") as usize;
    let roots = frame.objects.runtime_roots();
    assert_eq!(
        roots.len(),
        entities,
        "the pin's `Entities` map holds one entity per group"
    );
    let mut parts = 0usize;
    for placed in expected["placed"]
        .as_array()
        .expect("a case records what it placed")
    {
        let name = placed["name"].as_str().expect("a placed object has a name");
        let root = roots
            .iter()
            .copied()
            .find(|root| {
                frame
                    .objects
                    .view(*root)
                    .is_some_and(|view| view.part.name == *name)
            })
            .unwrap_or_else(|| panic!("the scene holds no object named {name}"));
        let recorded = placed["parts"]
            .as_array()
            .expect("a placed object records its parts");
        parts += recorded.len();
        assert_eq!(
            recorded.len(),
            1,
            "{name}: these cases place single-part objects, and the frame's part-by-part check is the root's"
        );
        let recorded = &recorded[0];
        let view = frame.objects.view(root).expect("a root has a view");
        let part = &view.part;
        assert_eq!(
            part.link_num,
            recorded["linkNum"].as_i64().expect("a link number") as i32,
            "{name}: link num"
        );
        assert_eq!(
            part.inventory_serial,
            Some(recorded["inventorySerial"].as_u64().expect("a serial") as u32),
            "{name}: the serial the pin's placed part carries"
        );
        assert_close(
            &part.group_position,
            &triple(&recorded["groupPosition"]),
            1e-3,
            &format!("{name}: group position"),
        );
        assert_close(
            &part.offset,
            &triple(&recorded["offsetPosition"]),
            1e-3,
            &format!("{name}: offset"),
        );
        assert_close(
            &part.rotation,
            &quad(&recorded["rotation"]),
            1e-5,
            &format!("{name}: rotation"),
        );
        assert_eq!(
            part.owner_id,
            uuid(recorded["ownerId"].as_str().expect("an owner")),
            "{name}: owner"
        );
        assert_eq!(
            part.last_owner_id,
            uuid(recorded["lastOwnerId"].as_str().expect("a last owner")),
            "{name}: last owner"
        );
        assert_eq!(
            part.group_id,
            uuid(recorded["groupId"].as_str().expect("a group")),
            "{name}: group"
        );
        assert_eq!(
            crate::xml::part_creator(&part.creator_id).0,
            uuid(recorded["creatorId"].as_str().expect("a creator")),
            "{name}: creator"
        );
    }
    parts
}

/// The telehub the load's fix-up saved (`ArchiveReadRequest.cs` 764-777). The id
/// is the placed object's own regenerated uuid, so the fixture records that it is
/// a placed root and not which one; the check below is that it is one.
fn telehub_saved(settings: &mut SettingsSaveInbox) -> Uuid {
    match settings
        .try_recv()
        .expect("the telehub fix-up saved the settings row")
        .what
    {
        SettingsSave::Telehub(telehub) => telehub,
        other => panic!("the load saved {other:?} and not the telehub"),
    }
}

/// The admitted load places the archive, tells the connected viewer about every
/// part it placed, hands the store the groups where it placed them, and saves the
/// telehub the fix-up matched.
#[test]
fn an_admitted_load_reaches_the_scene_the_viewer_and_the_store() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "telehub");

    let (frame, feed, mut settings, _reader) = driven_frame(2190);
    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    let state = drained(&frame);

    // The walk's own counts, which the frame carries forward untouched.
    let tail = state.tail.expect("the tail arrived");
    assert_eq!(
        tail.loaded,
        case["expected"]["loaded"]
            .as_u64()
            .expect("the pin counted") as usize,
        "the pin's `sceneObjectsLoadedCount`"
    );
    assert_eq!(tail.scenes, vec![REGION], "the load reached the one scene");
    assert!(
        tail.error.is_none(),
        "the walk did not abort: {:?}",
        tail.error
    );
    assert!(
        tail.telehub_missing.is_none(),
        "the fix-up matched the telehub"
    );
    assert_eq!(
        state.applied.placed, tail.loaded,
        "every placement committed"
    );
    assert_eq!(state.applied.refused, 0, "and none was refused");
    assert_eq!(state.applied.cleared, 0, "the clear found an empty scene");

    let parts = assert_placed(&frame, &case);

    // `SceneGraph.cs` 523-524: one full update per part, with the animations and
    // material override, reached from the OAR path through the three-argument
    // `AddRestoredSceneObject` overload's `sendClientUpdates: true`.
    let fulls = wait_fulls(&feed, parts);
    assert_eq!(
        sorted_full_ids(&fulls),
        frame.objects.runtime_roots(),
        "the viewer is told about every group the load placed, and about nothing else"
    );

    // `AddRestoredSceneObject(sceneObject, true, false)` at 781: the
    // `attachToBackup` mark, which is the row the next backup hands the store.
    frame
        .install_backup(crate::persist::BackupPolicy::default())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let batch = frame.force_backup().unwrap().blocking_wait().unwrap().batch;
    assert_eq!(batch.save.len(), 2, "the store is handed both groups");
    assert!(batch.delete.is_empty(), "and deletes nothing");
    let mut stored: Vec<(String, Uuid, [f32; 3], Uuid)> = batch
        .save
        .iter()
        .map(|group| {
            assert_eq!(group.parts.len(), 1, "the case places single-part objects");
            let part = &group.parts[0];
            (
                part.name.clone(),
                part.uuid,
                part.group_position,
                part.owner_id,
            )
        })
        .collect();
    let mut placed: Vec<(String, Uuid, [f32; 3], Uuid)> = frame
        .objects
        .runtime_roots()
        .into_iter()
        .map(|root| group_facts(&frame, root))
        .collect();
    stored.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    placed.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(
        stored, placed,
        "the store is handed the groups the scene holds, at the positions the load \
         placed them and under the uuids the load gave them, which is what a restart \
         reads back"
    );

    // The fix-up's `RegionSettings.Save()` at 775, on the region's
    // settings-save queue and not on the frame thread.
    let telehub = telehub_saved(&mut settings);
    assert!(
        frame.objects.root_of_uuid(telehub).is_some(),
        "the saved telehub is an object the load placed"
    );
    assert_ne!(
        telehub,
        Uuid::nil(),
        "and not the nil id a missing telehub leaves"
    );
    assert!(
        settings.try_recv().is_err(),
        "the load saves once, as the pin's one `Save()` at 775 does"
    );
}

/// A non-merge load clears the scene before it places (`ArchiveReadRequest.cs`
/// 553-557), and the clear runs to completion first: an object placed under a
/// clear that had not reached it would survive the load.
#[test]
fn the_clear_deletes_what_the_scene_held_before_the_load_places() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let first = fixture_case(&fixture, "telehub-missing");
    let second = fixture_case(&fixture, "telehub");

    // No viewer here: the clear's kills and the placements' full updates are not
    // what this test reads, and a feed would only interleave them.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    assert_eq!(admit(&frame, &fixture, &first), Ok(()));
    let before = drained(&frame);
    assert_eq!(before.tail.expect("the tail arrived").loaded, 1);
    assert_eq!(
        before.applied.cleared, 0,
        "the first clear found an empty scene"
    );
    assert_eq!(frame.objects.runtime_roots().len(), 1);
    let seeded = group_facts(&frame, frame.objects.runtime_roots()[0]);

    assert_eq!(admit(&frame, &fixture, &second), Ok(()));
    let after = drained(&frame);
    assert_eq!(
        after.applied.cleared, 1,
        "the clear deleted the one object the scene held"
    );
    assert_eq!(
        after.applied.placed, 2,
        "and the load placed both of its own"
    );
    assert!(
        frame.objects.root_of_uuid(seeded.1).is_none(),
        "the object the first load placed is gone, and its uuid is free"
    );
    assert_placed(&frame, &second);
}

/// A member that will not parse leaves what the pin leaves: the objects the walk
/// decided before the throw are placed and stay placed, the tail carries the
/// catch's own line, and the pin's tail line is not written.
/// `ArchiveReadRequest.cs` 559-576 at Pin10, recorded by the oracle's own run
/// over an archive it wrote with the pin's `TarArchiveWriter`.
#[test]
fn an_unreadable_member_leaves_what_the_pin_leaves() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "unreadable-in-the-middle");
    let expected = &case["expected"];

    let (frame, _feed, _settings, _reader) = driven_frame(2191);
    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    let state = drained(&frame);
    let tail = state.tail.expect("the tail arrived");

    assert_eq!(
        tail.loaded,
        expected["loaded"].as_u64().expect("the pin counted") as usize,
        "the one member the walk read before the throw was placed"
    );
    assert!(
        tail.loaded
            < case["input"]["members"]
                .as_array()
                .expect("a case names its members")
                .len(),
        "the archive holds three members and the load placed one, which is the pin's \
         per-scene tail not having run: the fixture's own run wrote no `Loaded` line"
    );
    // The abort text, against the pin's own. The oracle drove the same members
    // through `DearchiveRegion`, the caller the console uses, and recorded the
    // line its catch wrote verbatim, so neither half of this string is composed
    // here.
    assert_eq!(
        tail.error.as_deref(),
        Some(
            expected["dearchive"]["catchLog"]
                .as_str()
                .expect("the fixture recorded the pin's catch line")
        ),
        "the abort text is the line the pin's catch wrote"
    );
    let reported = tail
        .unreadable
        .as_deref()
        .unwrap_or_else(|| panic!("the pin threw and Ferroan reported no unreadable member"));
    assert!(
        reported.starts_with(
            expected["abortMessage"]
                .as_str()
                .expect("the fixture records the throw's message")
        ),
        "Ferroan reported {reported:?}, which does not carry the pin's message"
    );
    assert_eq!(
        tail.scenes,
        vec![REGION],
        "the walk reached the scene before the member that would not parse, so it \
         reports the scene it reached; a control file that does not read reports none, \
         which is `oar/mod.rs`'s own case and not this one"
    );
    let parts = assert_placed(&frame, &case);
    assert_eq!(parts, 1, "and it placed the one member it read");

    // The abort is the load's end and not a stuck one: nothing was refused and
    // the counts the frame keeps describe the one placement.
    assert_eq!(state.applied.refused, 0);
    assert_eq!(state.applied.placed, tail.loaded);
}

/// A second `load oar` while one is draining is refused and reports
/// `oar.objects-concurrent`, and the load already running is untouched. The pin
/// serialises two loads by being one thread; a driver that answered a second one
/// by replacing the first would leave the region holding a half of each.
#[test]
fn a_second_load_while_one_drains_is_refused_and_reports() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "telehub-missing");
    let hits = || crate::parcels::limit_hits(ferroan_diag::OAR_OBJECTS_CONCURRENT, "refuse");

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    // No reader is taken, so the first job waits on the queue and its tail never
    // arrives: that is the state `busy` describes, and the state a second
    // admission has to meet.
    let before = hits();
    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    assert_eq!(hits(), before, "the first admission reports nothing");

    assert_eq!(
        admit(&frame, &fixture, &case),
        Err(OarObjectsRefusal::Running),
        "the second is refused while the first drains"
    );
    assert_eq!(
        hits(),
        before + 1,
        "one refusal, one readout, under `oar.objects-concurrent`"
    );
    assert!(
        frame.objects.runtime_roots().is_empty(),
        "and nothing was placed, because nothing drained"
    );
}

/// A load with no reader is refused with a lifecycle state and not with a bound:
/// no outside size crossed anything, so nothing reports.
#[test]
fn a_load_with_no_reader_is_refused_and_reports_nothing() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "telehub-missing");
    let hits = || crate::parcels::limit_hits(ferroan_diag::OAR_OBJECTS_CONCURRENT, "refuse");

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    drop(inbox);

    let before = hits();
    assert_eq!(
        admit(&frame, &fixture, &case),
        Err(OarObjectsRefusal::ReaderGone)
    );
    assert_eq!(hits(), before, "no bound was crossed and nothing reports");
    assert!(frame.objects.runtime_roots().is_empty());
}

/// An attachment-shaped root is placed and not refused, and the pin's position
/// clamp skips it: the whole block sits behind `!((PCode == Prim) && State != 0)`
/// (`SceneGraph.cs` 303 at Pin10). The recorded set holds no attachment — every
/// one of its six documents is `PCode 9` with `State 0` — so this case takes one
/// recorded document and loads it twice, the second time with the shape changed
/// and nothing else, which is what makes the pair a proof that the shape decides
/// rather than an assertion about one position. The expectation is that one line
/// of C#: the archived position sits past the region's east edge, so a clamp that
/// runs moves it back inside and a clamp that is skipped leaves it. Each of the
/// two replacements is required to have matched exactly once, so a recording that
/// stops carrying the field reddens the test instead of quietly testing nothing.
///
/// The pin's second shape gate, the root's `ParentID` zero at
/// `SceneObjectGroup.cs` 2383-2384, is not reproduced and cannot be witnessed
/// here: `xml_read`'s `finish_parts` puts 0 in that field for every group
/// before the frame sees one, so the archived value never arrives.
/// [`docs/found/Q219b.md`](../../../../../docs/found/Q219b.md) records the
/// divergence and the file that owns it.
#[test]
fn an_attachment_shaped_root_keeps_its_position() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let side = fixture["regionSize"]
        .as_u64()
        .expect("the fixture names a region size");
    let east = format!("<GroupPosition><X>{}</X>", side + 44);

    let recorded = fixture["objects"]["north"]
        .as_str()
        .expect("the fixture records the north document")
        .to_owned();
    for field in ["<State>0</State>", "<GroupPosition><X>200</X>"] {
        assert_eq!(
            recorded.matches(field).count(),
            1,
            "the recorded north document no longer carries {field} exactly once"
        );
    }
    let moved = |shape: &str| {
        recorded
            .replace("<State>0</State>", shape)
            .replace("<GroupPosition><X>200</X>", &east)
    };
    let mut shaped = fixture.clone();
    shaped["objects"]["north"] = Value::String(moved("<State>2</State>"));
    let mut plain = fixture.clone();
    plain["objects"]["north"] = Value::String(moved("<State>0</State>"));

    // No viewer: this test reads the placed part and not the updates, and a feed
    // would only interleave them.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    let only_north = |source: &Value| {
        let mut case = fixture_case(source, "plain");
        case["input"]["members"] = Value::Array(vec![Value::String("north".to_owned())]);
        case
    };

    assert_eq!(
        admit(&frame, &shaped, &only_north(&shaped)),
        Ok(()),
        "an attachment-shaped root is admitted like any other"
    );
    let first = drained(&frame);
    assert_eq!(
        first.tail.expect("the tail arrived").loaded,
        1,
        "and the reader places it rather than ignoring it"
    );
    let view = frame
        .objects
        .view(frame.objects.runtime_roots()[0])
        .expect("the group has a view");
    assert_eq!(
        view.part.group_position[0],
        side as f32 + 44.0,
        "`SceneGraph.cs` 303 skipped the clamp, so the position past the east edge stands"
    );

    // The same document with the state back at 0. Nothing else differs, so
    // everything below is the shape's doing.
    assert_eq!(admit(&frame, &plain, &only_north(&plain)), Ok(()));
    let second = drained(&frame);
    assert_eq!(
        second.applied.cleared, 1,
        "the second load's clear took the first's group"
    );
    let view = frame
        .objects
        .view(frame.objects.runtime_roots()[0])
        .expect("the group has a view");
    assert_eq!(
        view.part.group_position[0],
        side as f32 - 1.0,
        "the clamp ran, so the position came back inside the east edge"
    );
}
