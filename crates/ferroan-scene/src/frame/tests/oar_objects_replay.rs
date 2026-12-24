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
//! them. The one exception is the merge replace, which the walk's `Delete` event
//! forces: `a_merge_replace_deletes_the_object_it_replaces` reads the frame's
//! half of it, and no other case in the recording produces an event that is
//! neither a placement nor a clear. It picks the cases whose members are all
//! owned by an account the fixture's own grid knows, so a reader whose lookups
//! answer "every id exists" places exactly what the pin placed.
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
    admit_job(frame, case_job(fixture, case))
}

/// The same admission over a job the caller has already shaped, which is what
/// the two-scene case needs and `case_job` cannot build.
fn admit_job(frame: &TerrainFrame, job: OarObjectsJob) -> Result<(), OarObjectsRefusal> {
    frame
        .oar_objects_start(job)
        .expect("a running frame answers")
        .blocking_wait()
        .expect("the frame answered the admission")
}

/// The case's own job with a second region named beside it, one grid cell east:
/// the shape the pin's `sceneContexts` dictionary holds when an archive spans
/// two regions and the host runs both (`ArchiveReadRequest.cs` 466-469). The
/// archive is unchanged, so what the two scenes hold is decided by the walk and
/// not by the fixture.
fn two_scene_job(fixture: &Value, case: &Value) -> OarObjectsJob {
    let mut job = case_job(fixture, case);
    job.scenes.push(SimulatorRegion {
        id: uuid("00000000-0000-0000-0000-000000000001"),
        loc_x: 1,
        loc_y: 0,
    });
    job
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

/// A non-merge load clears the groups the region admitted from storage as well
/// as the ones it holds at runtime.
///
/// `Scene.DeleteAllSceneObjects` walks `Entities.GetEntities()` (`Scene.cs`
/// 2890 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and a group the
/// pin loaded from the store is one of those entities: `LoadPrimsFromStorage`
/// (`Scene.cs` 2466-2487) hands every row it read to
/// `AddRestoredSceneObject(group, true, true)` at 2477, which reaches
/// `Entities.Add` at `SceneGraph.cs` 501. Ferroan's stored spans are the same
/// objects and they have no runtime part — `StoredScene::admit` leaves
/// `runtime.parts` empty — so a clear that read the runtime layer alone would
/// delete nothing in a region that opened from the store and place the archive
/// beside what it should have removed, leaving the old rows standing because
/// `delete_without_trash` is what queues the storage delete.
///
/// The oracle's own run cannot witness this, because the scene it drives
/// `LoadObjects` on starts empty; the seed below is what a region open leaves,
/// and the mutation that puts `oar_object_roots` back on `runtime_roots` reddens
/// this test alone with `applied.cleared` at 0.
#[test]
fn the_clear_deletes_a_group_the_region_admitted_from_storage() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "plain");

    // The document the store holds, parsed the way a stored row is parsed, so
    // the seed is a group `admit` builds a span for and not one the load places.
    let text = fixture["objects"]["linkset"]
        .as_str()
        .expect("the fixture records the linkset document");
    let seeded = crate::from_xml2(text).expect("the recorded document parses");
    let archived = uuid(
        fixture["archived"]["linkset"]["parts"][0]["uuid"]
            .as_str()
            .expect("the fixture records the archived root uuid"),
    );

    let frame = link_test_frame(link_parcels(OWNER), vec![seeded]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    let stored_root = frame
        .objects
        .root_of_uuid(archived)
        .expect("the store's group stands before the load");
    assert!(
        frame.objects.runtime_roots().is_empty(),
        "and it is not a runtime root, which is the half of the pin's walk the \
         runtime layer alone cannot reach"
    );
    assert!(
        frame.objects.live_roots().contains(&stored_root),
        "the enumeration the clear reads does hold it"
    );

    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    let after = drained(&frame);
    assert_eq!(
        after.applied.cleared, 1,
        "the clear deleted the group the region admitted from storage"
    );
    assert_eq!(
        after.applied.refused, 0,
        "and it crossed no gate, so the count above is the clear's"
    );
    assert_eq!(
        after.applied.placed, 6,
        "the load then placed the six its own archive holds, beside nothing the \
         clear missed"
    );
    assert!(
        frame.objects.is_removed(stored_root),
        "the admitted group is marked, which is `SceneObjectGroup.IsDeleted` \
         (`Scene.cs` 3009) after the pin's delete"
    );
    // Not `assert_placed`: that helper reads the cases whose placed objects are
    // all single-part, and this one drives the six-member archive.
    assert_eq!(
        frame.objects.runtime_roots().len(),
        case["expected"]["entityCount"]
            .as_u64()
            .expect("the pin counted entities") as usize,
        "and the scene holds the entity count the pin counted, the admitted group \
         having been deleted rather than standing beside them"
    );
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

/// A job naming two scenes is refused before the queue is touched and reports
/// `oar.objects-scenes`. The pin carries no bound here because it needs none:
/// every `DearchiveContext` holds the `Scene` it loads into
/// (`ArchiveReadRequest.cs` 59, 67-73), one per region id (`466-469`), and a
/// non-merge load's `DeleteAllSceneObjects()` runs on that context's own scene
/// (`556`) before that scene's placements (`562`), so the pin's clear is scoped
/// by construction. A region the host does not run never reaches it: the file is
/// skipped at `460-461` (`DearchiveScenesGroup.cs` 153-159, 195-225).
///
/// This frame owns one region's store and the roots its clear enumerates carry
/// no scene identity (`live_roots`, `../../stored_scene.rs`), while the
/// walk pushes one `Clear` per scene it walks into that one queue
/// (`../../oar/objects.rs` 433, 444-445). The second scene's clear would
/// therefore collect the roots the first scene's placements already committed,
/// and the region would hold the last scene alone while the tail counted every
/// load.
///
/// The expectation is Ferroan's own bound and not the pin's, for the reason the
/// budget tests give: no recording carries a scene count and the recorded set
/// holds one region. The test a reviewer would first ask for — both scenes'
/// objects standing after the drain — is not reachable here, because the frame
/// has one scene to stand them in; the refusal is the defined answer, and what
/// it leaves open is one job per region, which is the caller's to build and
/// Q384's to decide.
///
/// The order of the two checks is witnessed rather than asserted in prose: the
/// two-scene job is admitted while a single-scene load is already in flight, and
/// it answers `MultipleScenes` and not `Running`, with `oar.objects-concurrent`
/// unmoved.
#[test]
fn a_two_scene_load_is_refused_and_reports() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "plain");
    let scenes = || crate::parcels::limit_hits(ferroan_diag::OAR_OBJECTS_SCENES, "refuse");
    let concurrent = || crate::parcels::limit_hits(ferroan_diag::OAR_OBJECTS_CONCURRENT, "refuse");

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    // No reader is taken, so the first job waits on the queue and `busy` stays
    // set: the state a second admission has to meet, and the one that makes the
    // order of the two checks observable.
    let scenes_before = scenes();
    let concurrent_before = concurrent();
    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    assert_eq!(
        scenes(),
        scenes_before,
        "a single-scene job reports nothing"
    );

    assert_eq!(
        admit_job(&frame, two_scene_job(&fixture, &case)),
        Err(OarObjectsRefusal::MultipleScenes),
        "a job naming two scenes is refused rather than half applied"
    );
    assert_eq!(
        scenes(),
        scenes_before + 1,
        "one refusal, one readout, under `oar.objects-scenes`"
    );
    assert_eq!(
        concurrent(),
        concurrent_before,
        "and the scene check answers before the busy check, so the running load is not disturbed"
    );
    assert!(
        frame.objects.runtime_roots().is_empty(),
        "nothing was placed, because nothing drained"
    );
}

/// An attachment-shaped root is placed and not refused, and the pin's position
/// clamp skips it: the whole block sits behind `!((PCode == Prim) && State != 0)`
/// (`SceneGraph.cs` 303 at Pin10). The recorded set holds no attachment — every
/// one of its six documents is `PCode 9` with `State 0` — so this case takes one
/// recorded document and loads it twice, the second time with the shape changed
/// and nothing else, which is what makes the pair a proof that the shape decides
/// rather than an assertion about one position. The expectation is one line of
/// C#, `SceneGraph.cs` 311-315 at Pin10: `else if (npos.X > regionSizeX)` at 311
/// and `npos.X = regionSizeX - 1.0f` at 313, so the archived position sits past
/// the region's east edge, a clamp that runs moves it back to that exact bound
/// and a clamp that is skipped leaves it. The `- 1.0` is the pin's and not a
/// margin Ferroan chose: `clamp_position` (`../../arrival.rs` 155) is that line,
/// and `clamp_position_follows_the_pin_bounds` (`../../arrival.rs` 203) reads the
/// bound against the pin on its own. Each of the two replacements is required to
/// have matched exactly once, so a recording that stops carrying the field
/// reddens the test instead of quietly testing nothing.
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
        "the clamp ran, and `SceneGraph.cs` 313 put the position back at \
         `regionSizeX - 1.0f` rather than anywhere inside the edge"
    );
}
/// One limit's refuse count out of a `ferroan_diag::metrics()` snapshot. The
/// reading is `ferroan-region`'s give drive's, at `give_drive.rs` 1605, and the
/// reason a frame test takes it at all is that the two OAR budgets report once
/// per load and not once per tick: the count moving by exactly one is the only
/// witness that the readout did not fire on every frame.
fn refuse_count(snapshot: &str, limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    snapshot
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// One archive of `count` copies of a recorded document, each copy's own
/// identity replaced (Q219b).
///
/// A load past either frame bound has to be assembled and not recorded, and
/// that is a measurement rather than a convenience. The pin's archives hold one
/// document per object; `fixtures/oar-objects/load.json` holds six, and the
/// largest of its thirteen cases walks six members, so no case in the recording
/// reaches 64 placements — and the recording's `archived` view names only those
/// same six objects, so no case's `seedLive` reaches 256 deletions either.
///
/// The recorded document still carries the weight here. Its shape, its position,
/// its permissions and its owner are the pin's; the only thing this changes is
/// the two elements that name the object itself — `SceneObjectPart/FolderID/UUID`
/// and `SceneObjectPart/UUID/UUID`, which hold the same uuid in the recording
/// and which is what `archived.<name>.parts[0].uuid` reads — and the count the
/// substitution matches is asserted before it runs, so a recording that stops
/// carrying the field reddens here the way the attachment test's two do. The
/// creator, the owner and the group keep the recorded ids, so `Known` answers
/// every lookup and the estate's flags apply as they do to the recorded
/// document. The fresh ids run up from `0x8000` in the last twelve hex digits,
/// clear of every uuid the recording carries.
fn bulk_archive(fixture: &Value, named: &str, count: usize) -> Vec<u8> {
    let recorded = fixture["objects"][named]
        .as_str()
        .unwrap_or_else(|| panic!("the fixture has no document for {named}"));
    let identity = fixture["archived"][named]["parts"][0]["uuid"]
        .as_str()
        .unwrap_or_else(|| panic!("the fixture has no archived view for {named}"));
    assert_eq!(
        recorded.matches(identity).count(),
        2,
        "{named}: the recording carries the object's own uuid in FolderID and in UUID, and the substitution below needs both"
    );
    let members: Vec<(String, Vec<u8>)> = (0..count)
        .map(|index| {
            let fresh = format!("00000000-0000-4000-8000-{:012x}", 0x8000 + index);
            (
                format!("objects/{index}.xml"),
                recorded.replace(identity, &fresh).into_bytes(),
            )
        })
        .collect();
    archive(&members)
}

/// Start a load whose archive this test assembled, and wait for its admission,
/// which is not its outcome. The job's options, owner lookups and live state are
/// the recorded case's; only the bytes are this test's.
fn admit_bytes(
    fixture: &Value,
    frame: &TerrainFrame,
    case: &Value,
    bytes: Vec<u8>,
) -> Result<(), OarObjectsRefusal> {
    let mut job = case_job(fixture, case);
    job.bytes = Arc::from(bytes.into_boxed_slice());
    frame
        .oar_objects_start(job)
        .expect("a running frame answers")
        .blocking_wait()
        .expect("the frame answered the admission")
}

/// The clear's bound, crossed: one root more than a frame deletes, so the drain
/// spans two frames and the readout fires once for the load (Q219b).
///
/// `oar.objects-clear-per-frame` is a Ferroan bound with no C# counterpart — the
/// pin's `DeleteAllSceneObjects` runs to completion inside one thread
/// (`Scene.cs` 2885-2913, called at `ArchiveReadRequest.cs` 556) and so has
/// neither a budget nor anything to report — and no recorded case can reach it,
/// for the reason `bulk_archive` gives. The expectation is therefore the bound's
/// own contract beside the pin's rule that the clear takes every live root the
/// scene holds: 257 roots give 257 deletions across two frames, the placement
/// budget is untouched, and the id reports once rather than once per tick.
///
/// The 257 roots are placed by a merge load and not handed to the frame as
/// stored objects, because that is the one step that builds 257 distinct
/// objects out of one recorded document: `bulk_archive` substitutes a fresh
/// identity into each copy, and `oar/objects.rs` 444 pushes `ObjectEvent::Clear`
/// only under `!options.merge`, so the seeding load leaves them standing for
/// this one to count. Both layers are roots the clear reaches —
/// `oar_object_roots` reads `StoredScene::live_roots`, the stored spans and the
/// runtime layer together — and the stored half is witnessed on one group by
/// `the_clear_deletes_a_group_the_region_admitted_from_storage`. The recorded
/// `merge-duplicate-archived-id` case supplies those options and its own live
/// state — `merge`, no replace, an empty `seedLive` — so neither of the pin's
/// merge outcomes, replacing a collision (`ArchiveReadRequest.cs` 703-704) or
/// skipping it (705-706), can fire against the fresh ids `bulk_archive`
/// derives, and no flag here is invented. The case differs from `plain` in that
/// one field and in nothing else, so the seeding load places exactly what the
/// placement bound's load places.
#[test]
fn a_clear_past_its_bound_deletes_across_frames_and_reports_once() {
    use crate::frame::oar_objects::OAR_OBJECTS_CLEARED_PER_TICK;

    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let over = OAR_OBJECTS_CLEARED_PER_TICK + 1;

    // No viewer: this test reads the clear's count and the two readouts, and a
    // feed would only interleave 257 kills with them.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    assert_eq!(
        admit_bytes(
            &fixture,
            &frame,
            &fixture_case(&fixture, "merge-duplicate-archived-id"),
            bulk_archive(&fixture, "north", over)
        ),
        Ok(()),
        "a merge load of {over} copies is admitted"
    );
    let seeded = drained(&frame);
    assert_eq!(
        seeded.applied.placed, over,
        "the merge load placed every copy"
    );
    assert_eq!(
        seeded.applied.refused, 0,
        "and refused nothing, so all of them are roots the clear can reach"
    );
    assert_eq!(
        seeded.applied.cleared, 0,
        "a merge load clears nothing, which is what leaves them standing"
    );
    assert_eq!(
        frame.objects.runtime_roots().len(),
        over,
        "the scene holds one root more than one frame's clear budget"
    );

    // Both readouts are taken after the seeding load and not before it: that
    // load crosses the placement bound in its own right, and what this test
    // claims is about the load that follows.
    let clear_before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::OAR_OBJECTS_CLEAR_PER_FRAME,
    );
    let per_before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::OAR_OBJECTS_PER_FRAME,
    );

    assert_eq!(
        admit(&frame, &fixture, &fixture_case(&fixture, "plain")),
        Ok(())
    );
    let after = drained(&frame);
    assert_eq!(
        after.applied.cleared, over,
        "every seeded root went, which is more than one frame can delete"
    );
    assert_eq!(
        after.applied.placed, 6,
        "and the load then placed the six its own archive holds"
    );
    assert_eq!(
        frame.objects.runtime_roots().len(),
        6,
        "the seeded roots are gone rather than merely counted"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::OAR_OBJECTS_CLEAR_PER_FRAME
        ) - clear_before,
        1,
        "the clear's bound reported once for the load and not once per tick"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::OAR_OBJECTS_PER_FRAME
        ) - per_before,
        0,
        "the clear owning the frame left the placement budget alone"
    );
}

/// The placement bound, crossed: one event more than a frame places, so the
/// drain spans two frames and the readout fires once for the load (Q219b).
///
/// As with the clear, `oar.objects-per-frame` is a Ferroan bound and not the
/// pin's — `LoadObjects` places every object inside the calling thread's single
/// run (`ArchiveReadRequest.cs` 549-577) — so no recording carries an
/// expectation for it and the archive is assembled by `bulk_archive`. What the
/// assembled archive cannot prove is the placement: all `over` groups are the
/// recorded `north` document with a fresh identity, so what this test witnesses
/// is the drain and the readout, and the placement decisions themselves are the
/// recorded cases' and `oar/objects/tests.rs`'s.
#[test]
fn a_load_past_the_placement_bound_places_across_frames_and_reports_once() {
    use crate::frame::oar_objects::OAR_OBJECTS_PER_TICK;

    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "plain");
    let over = OAR_OBJECTS_PER_TICK + 1;

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    let per_before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::OAR_OBJECTS_PER_FRAME,
    );
    let clear_before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::OAR_OBJECTS_CLEAR_PER_FRAME,
    );

    assert_eq!(
        admit_bytes(
            &fixture,
            &frame,
            &case,
            bulk_archive(&fixture, "north", over)
        ),
        Ok(()),
        "an archive past the placement budget is admitted like any other"
    );
    let after = drained(&frame);
    assert_eq!(
        after.tail.expect("the tail arrived").loaded,
        over,
        "the walk placed every copy"
    );
    assert_eq!(
        after.applied.placed, over,
        "and the frame committed all of them, which is more than one frame's budget"
    );
    assert_eq!(
        frame.objects.runtime_roots().len(),
        over,
        "the scene holds every one"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::OAR_OBJECTS_PER_FRAME
        ) - per_before,
        1,
        "the placement budget reported once for the load and not once per tick"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::OAR_OBJECTS_CLEAR_PER_FRAME
        ) - clear_before,
        0,
        "an empty scene's clear has no roots and reports nothing"
    );
}

/// The placement bound's other side: a load that fits one frame's budget leaves
/// `oar.objects-per-frame` alone (`oar_objects.rs` 372-384). The fit is
/// `OAR_OBJECTS_PER_TICK - 2` copies and not `OAR_OBJECTS_PER_TICK - 1`, because
/// the budget is spent on messages and a non-merge load's walk sends three kinds
/// of them. `oar/objects.rs` 444-445 pushes `ObjectEvent::Clear` ahead of the
/// first placement while `merge` is false, and the reader ends with
/// `OarObjectMessage::Tail` (`oar/drive.rs` 194-200), so `n` copies reach the
/// drain as `1 + n + 1` messages — and the tail is the message that ends the tick
/// at `oar_objects.rs` 390-398 without spending a unit of budget. At
/// `OAR_OBJECTS_PER_TICK - 1` copies the budget reaches 0 with the tail still
/// queued, the drain returns through 372-384, and the report it makes is true:
/// that load did need a second frame, which is what the test above measures.
///
/// The expectation is the bound's own contract and not the pin's, for the reason
/// the test above gives: `LoadObjects` places every object inside the calling
/// thread's single run (`ArchiveReadRequest.cs` 549-577), so no recording carries
/// a frame budget. The archive is assembled by `bulk_archive` from the recorded
/// `north` document, so what this test witnesses is the drain and the silence of
/// the readout and not the placement decisions. A merge load is not covered
/// because it sends no clear and so fits `OAR_OBJECTS_PER_TICK - 1` copies; the
/// bound and the drain are the same code and the difference is the one message.
#[test]
fn a_load_that_fits_one_frames_budget_reports_nothing() {
    use crate::frame::oar_objects::OAR_OBJECTS_PER_TICK;

    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "plain");
    // The clear and the tail each take one of the budget's messages.
    let fits = OAR_OBJECTS_PER_TICK - 2;

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    let per_before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::OAR_OBJECTS_PER_FRAME,
    );

    assert_eq!(
        admit_bytes(
            &fixture,
            &frame,
            &case,
            bulk_archive(&fixture, "north", fits)
        ),
        Ok(()),
        "an archive that fits the budget is admitted like any other"
    );
    let after = drained(&frame);
    assert_eq!(
        after.tail.expect("the tail arrived").loaded,
        fits,
        "the walk placed every copy"
    );
    assert_eq!(
        after.applied.placed, fits,
        "and the frame committed all of them"
    );
    assert_eq!(
        frame.objects.runtime_roots().len(),
        fits,
        "the scene holds every one"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::OAR_OBJECTS_PER_FRAME
        ) - per_before,
        0,
        "a load that fit the budget spent the last of it on the tail and reported nothing"
    );
}

/// The clear's worn-attachment rule: `Scene.DeleteAllSceneObjects` deletes every
/// group the scene holds but one an avatar is wearing (`Scene.cs` 2895), and the
/// filter in `oar_object_roots` is the whole of that rule on this side (Q219b).
///
/// The pin states it twice, in the doc comment of both overloads — "Delete every
/// object from the scene.  This does not include attachments worn by avatars"
/// (`Scene.cs` 2875 and 2883) — and runs it at 2890-2907, where the walk deletes
/// a group only inside `if (!sog.IsAttachment)`. `ArchiveReadRequest.cs` 556
/// calls the parameterless overload at 2877-2879, which passes `exceptNoCopy`
/// false, so the pin's no-copy branch at 2897-2904 is dead for a load and
/// `returnObjects` at 2911 never runs: every group but a worn one goes.
/// Ferroan's clear reads the same rule off the wear registry
/// `StoredScene::is_attachment` answers (`stored_scene.rs` 8896), which is a
/// runtime write and not the group's shape, so an attachment-shaped root that no
/// avatar wears is deleted and a shaped-zero root that one does is not.
///
/// No recorded case can carry the expectation. A fixture case names the archive's
/// documents and the live state the reader seeds, and neither wears a group: wear
/// has no archive byte behind it, so no observation of a worn root surviving a
/// load exists to replay. The expectation is therefore the pin's own rule read
/// off `Scene.cs` above, and the shape is the one `frame.rs`'s
/// `the_owners_recount_drops_a_runtime_attachment` already sets for this same
/// read in the owners recount (Q655) — wear the root through
/// `StoredScene::set_attachment`, which needs no avatar on the frame, and assert
/// the dependent behaviour changes. Two of this crate's other frame tests wear a
/// root that way with nobody logged in, `lookat_replay.rs` 1239 and
/// `position_replay.rs` 822.
///
/// The three roots are seeded by a merge load for the reason the clear-bound test
/// gives, and the worn one is among them and not among the load's own six
/// placements: a non-merge load clears first and then places the recorded
/// documents, so a worn root that was one of them would meet its own
/// re-placement on a uuid the clear had just left standing, and the pin's two
/// collision outcomes (`ArchiveReadRequest.cs` 698-708) are merge-only. The fresh
/// ids `bulk_archive` derives keep the two loads' objects apart, so every count
/// below is the clear's and the placement's and nothing else's.
#[test]
fn the_clear_leaves_a_worn_root_standing() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let seeded = 3;

    // No viewer: this test reads the clear's count and the scene's roots, and a
    // feed would only interleave the kills with them.
    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    assert_eq!(
        admit_bytes(
            &fixture,
            &frame,
            &fixture_case(&fixture, "merge-duplicate-archived-id"),
            bulk_archive(&fixture, "north", seeded)
        ),
        Ok(()),
        "a merge load of {seeded} copies is admitted"
    );
    let first = drained(&frame);
    assert_eq!(
        first.applied.placed, seeded,
        "the merge load placed every copy"
    );
    assert_eq!(
        first.applied.cleared, 0,
        "a merge load clears nothing, which is what leaves them standing"
    );

    let roots = frame.objects.runtime_roots();
    assert_eq!(roots.len(), seeded, "the scene holds the seeded roots");
    let worn = roots[0];
    frame.objects.set_attachment(worn, 4);
    assert!(
        frame.objects.is_attachment(worn),
        "the wear registry holds it, which is the read the filter makes"
    );

    assert_eq!(
        admit(&frame, &fixture, &fixture_case(&fixture, "plain")),
        Ok(())
    );
    let after = drained(&frame);
    assert_eq!(
        after.applied.cleared,
        seeded - 1,
        "the clear took the roots no avatar is wearing"
    );
    assert_eq!(
        after.applied.refused, 0,
        "and refused none of them, so the count above is the filter's and not a placement's"
    );
    assert_eq!(
        after.applied.placed, 6,
        "the load then placed the six its own archive holds"
    );

    let standing = frame.objects.runtime_roots();
    assert!(
        standing.contains(&worn),
        "the worn root stands, which is `Scene.cs` 2895's `!sog.IsAttachment`"
    );
    assert!(
        frame.objects.is_attachment(worn),
        "and it stands as worn: nothing detached it on the way past the clear"
    );
    assert_eq!(
        standing.len(),
        1 + 6,
        "the scene holds the worn root beside the six the load placed, so the \
         two others went rather than the clear taking nothing"
    );
}

/// A merge load with `--mergeReplaceObjects` replaces the object the live scene
/// already holds under the archived uuid instead of duplicating it:
/// `TryGetSceneObjectGroup(sceneObject.UUID)` at `ArchiveReadRequest.cs` 700
/// finds the live group and `DeleteSceneObject(oldSog, false)` at 704 removes
/// it: the two-argument form at `Scene.cs` 2923 forwards to the three-argument
/// one, which reaches `UnlinkSceneObject` at 2971, and that drops it from the
/// scene graph at 2994, marks it `IsDeleted` at 3009 and calls
/// `SimulationDataService.RemoveObject` at 3005 — the call the recording holds
/// for the uuid the seed carries. The walk then goes on to place the incoming
/// one at 781, so two members give the recording `loaded` 2 and `mergeskip` 1.
/// The replacement is a different object: `ResetIDs` at 769 gives every incoming
/// group fresh uuids, under the comment at 766-768 "For now, give all incoming
/// scene objects new uuids", which is also why two copies of one document
/// inside one load never collide — `merge-duplicate-archived-id` records
/// `loaded` 2 and no skip line.
///
/// The seed is the region's own store holding the document the archive carries.
/// A group admitted from storage keeps its uuid, and an OAR written from that
/// region carries the same one, so the collision at 700 is the case the pin
/// records and not a synthetic one. The case is then admitted exactly as
/// recorded, `seedLive: ["linkset"]` and both members, and every figure below is
/// the fixture's own. What this reads is the frame's half — `applied.deleted`,
/// the group marked and its uuid free, the replacement standing under a new one
/// — while the reader's half of the same case stays in `oar/objects/tests.rs`'s
/// `a_merge_collision_skips_and_a_replace_deletes_first`.
#[test]
fn a_merge_replace_deletes_the_object_it_replaces() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "merge-replace");

    // The document the store holds, parsed the way a stored row is parsed, so
    // the seed carries the uuid the case seeds the live scene with.
    let text = fixture["objects"]["linkset"]
        .as_str()
        .expect("the fixture records the linkset document");
    let seeded = crate::from_xml2(text).expect("the recorded document parses");
    let archived = uuid(
        fixture["archived"]["linkset"]["parts"][0]["uuid"]
            .as_str()
            .expect("the fixture records the archived root uuid"),
    );
    assert_eq!(
        seeded.parts[0].uuid, archived,
        "the seed carries the uuid the case's `seedLive` names, and the uuid the \
         recording's `SimulationDataService.RemoveObject` call carries"
    );
    assert_eq!(
        seeded.parts.len(),
        case["expected"]["placed"][0]["parts"]
            .as_array()
            .expect("the recording lists the placed linkset's parts")
            .len(),
        "and the document is the linkset the recording places, part for part"
    );

    let frame = link_test_frame(link_parcels(OWNER), vec![seeded]);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    runtime.spawn(drive::run(inbox.jobs, inbox.events, || Known));

    let stored_root = frame
        .objects
        .root_of_uuid(archived)
        .expect("the store's group stands before the load");
    assert!(
        frame.objects.runtime_roots().is_empty(),
        "and it is not a runtime root, so every root below is one this load placed"
    );

    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    let after = drained(&frame);
    let tail = after.tail.expect("the tail arrived");
    assert_eq!(tail.loaded, 2, "the recording loaded two");
    assert_eq!(
        tail.mergeskip, 1,
        "and merged past one, which the recording's own `expected.logs` holds as \
         `Replaced 1 scene objects` — the pin's 797 under `m_mergeReplaceObjects`, \
         not the Skipped line at 799, both outcomes of one `++mergeskip` at 702"
    );
    assert_eq!(
        tail.ignored, 0,
        "the pin's `ignoredObjects` at 792 is 2 - 2 - 1, negative, and its \
         warning is not written"
    );
    assert_eq!(
        after.applied.deleted, 1,
        "the frame deleted the root the walk named"
    );
    assert_eq!(
        after.applied.placed, 2,
        "and placed both of the archive's own"
    );
    assert_eq!(
        after.applied.cleared, 0,
        "a merge load emits no clear, so the root left by the replace arm at 704 \
         and not by the clear"
    );
    assert_eq!(
        after.applied.refused, 0,
        "and refused neither, so every count above is the arm's and not a gate's"
    );

    assert!(
        frame.objects.is_removed(stored_root),
        "the group the store held is marked, which is `SceneObjectGroup.IsDeleted` \
         (`Scene.cs` 3009) after the pin's delete"
    );
    assert!(
        frame.objects.root_of_uuid(archived).is_none(),
        "and its uuid is free again, so the scene no longer answers to it"
    );

    let placed: Vec<(String, Uuid, [f32; 3], Uuid)> = frame
        .objects
        .runtime_roots()
        .into_iter()
        .map(|root| group_facts(&frame, root))
        .collect();
    assert_eq!(
        placed.len(),
        case["expected"]["entityCount"]
            .as_u64()
            .expect("the pin counted entities") as usize,
        "the scene holds the two the recording placed, and neither the object it \
         replaced nor a duplicate of it"
    );
    for recorded in case["expected"]["placed"]
        .as_array()
        .expect("a case records what it placed")
    {
        let name = recorded["name"]
            .as_str()
            .expect("a placed object has a name");
        let fact = placed
            .iter()
            .find(|fact| fact.0 == *name)
            .unwrap_or_else(|| panic!("the scene holds no object named {name}"));
        let part = &recorded["parts"][0];
        assert_close(
            &fact.2,
            &triple(&part["groupPosition"]),
            1e-3,
            &format!("{name}: group position"),
        );
        assert_eq!(
            fact.3,
            uuid(part["ownerId"].as_str().expect("an owner")),
            "{name}: owner"
        );
        if name == "linkset" {
            assert_ne!(
                fact.1, archived,
                "the replacement carries the fresh uuid `ResetIDs` at 769 gave it, \
                 and not the archived one the load deleted"
            );
        }
    }
}

/// A reader that ends without its tail leaves the region admittable again, and
/// the next admission names the region's real condition. The drain's
/// `Disconnected` arm can only fire if the reader is the queue's only writer,
/// which is why `TerrainFrame::oar_object_inbox` takes the handle's sender
/// instead of cloning it: while the handle held one, the queue had a writer
/// alive for the region's whole life, so a reader that died left `busy` set and
/// every later load was refused under `oar.objects-concurrent` — the opposite of
/// the `oar.objects-stopped` the reader had already written for the same event.
/// `docs/limits/oar.objects-stopped.md` claims that recovery, and nothing could
/// make the claim true while the sender stayed behind.
///
/// The second admission is not a successful one and cannot be: the inbox is
/// taken once, so no second reader arrives and the job queue answers `Closed`.
/// What the recovery buys is the accurate refusal, and that is what this test
/// requires. The frame clears `busy` on its own tick and no other witness reads
/// that tick, so the admission is retried inside `wait_until` — whose timeout
/// message belongs to a different test — and every retry that still meets `busy`
/// reports `oar.objects-concurrent`, which is why this test asserts the answer
/// and not that counter's delta.
#[test]
fn a_reader_that_ends_without_its_tail_leaves_the_region_admittable() {
    let _limits = crate::parcels::limits_lock();
    let fixture = fixture();
    let case = fixture_case(&fixture, "plain");

    let frame = link_test_frame(link_parcels(OWNER), vec![]);
    let inbox = frame
        .oar_object_inbox()
        .expect("the region holds the OAR job queue");
    // Admitted while both of the reader's ends are still held, so the job queue
    // takes the job and `busy` is set: the state a reader that dies afterwards
    // has to leave behind, and the one this recovery exists to clear.
    assert_eq!(admit(&frame, &fixture, &case), Ok(()));
    drop(inbox);

    wait_until(&frame, |f| {
        matches!(
            admit_job(f, case_job(&fixture, &case)),
            Err(OarObjectsRefusal::ReaderGone)
        )
    });
    assert_eq!(
        admit_job(&frame, case_job(&fixture, &case)),
        Err(OarObjectsRefusal::ReaderGone),
        "and it stays the answer: the inbox is taken once, so no reader comes back"
    );
    assert!(
        frame.objects.runtime_roots().is_empty(),
        "nothing was placed, because the reader died before it walked"
    );
}
