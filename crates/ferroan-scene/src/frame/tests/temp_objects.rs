// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q849 (P2.8k) — the end of a temporary object: `Scene.CleanTempObjects`
//! (`Scene.cs` 6010-6030 at Pin10 `7dbaf74dd6`) driven through the frame's own
//! tick, on the gate `frame/run.rs` sets from
//! `Scene.update_temp_cleaning_every_n_frames`.
//!
//! Every case here builds a hand-made scene and calls `run::tick` directly, as
//! [`super::ban_enforcement`]'s frame case does, because the sweep is a leg of
//! `Scene.Update` and the leg's gate is the thing under test. A hand-made scene
//! admits its groups through `StoredScene::admit`, which writes the stored layer
//! and no runtime row, so a box built here carries no deadline of its own: each
//! case stamps one with [`StoredScene::set_temp_expiry_for_test`], the way time
//! running out would. The stamp itself — `ResetExpire`'s minute, written on the
//! 0→1 transition of the bit and on nothing else — is
//! [`StoredScene::note_temporary_expiry`]'s, and `stored_scene.rs`'s own tests
//! witness it; what these witness is the read side, the gate and the sitter.
//!
//! What they are not, on their own, is a witness of the pin: the reference
//! figures above are read off the C# and asserted here, so a sweep that answered
//! the pin's outcome for the wrong reason still passes. [`StoredScene`]'s own
//! tests carry the stamp. What makes the outcome the pin's is the last test in
//! this file, which replays every case of
//! [fixtures/temp-objects/observations.json](../../../../../fixtures/temp-objects/observations.json)
//! through the same sweep — that fixture recorded by
//! [tools/temp-oracle](../../../../../tools/temp-oracle/README.md) from the pin's
//! compiled `CleanTempObjects`, `AddFlag` and `RemFlag` and the delete the sweep
//! runs. The live bot comparison — a bot marking an object temporary and taking
//! the kill at the same moment on both servers, and one whose flag is taken off
//! again staying — is recorded in [docs/found/Q849.md](../../../../../docs/found/Q849.md)
//! and stays pending.

use super::*;
use serde::Deserialize;
use std::sync::Arc;

/// The row's fixed ids, a block no other test on this row uses.
const TO_ROOT: u128 = 0x849_0001;
const TO_AGENT: u128 = 0x849_0101;
const TO_NPC: u128 = 0x849_0102;
/// The recording's second viewer, the one it seats as a user sitter.
const TO_SITTER: u128 = 0x849_0103;
const TO_OWNER: u128 = 0x849_0201;

/// Where the box sits and where its sitter stands: the middle of the region,
/// well inside every border the tick's parcel legs read.
const TO_AT: [f32; 3] = [128.0, 128.0, 25.0];

/// One part of the box: a blank part with the uuid, the owner and the position.
fn to_part(uuid: Uuid, owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = TO_AT;
    part.shape.pcode = 9;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.owner_id = owner;
    part
}

/// The box with a sit target, as [`super::sit_target_replay`]'s seat is: a
/// manual sit and `NPCModule.Sit` both read one, and without it the two sitters
/// below would have nothing to sit on.
fn to_seat(uuid: Uuid, owner: Uuid) -> ObjectPart {
    let mut part = to_part(uuid, owner);
    part.sit_target_position = [0.0, 0.0, 0.5];
    part.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    part.sit_target_active = true;
    part.sit_active_range = 0.0;
    part
}

fn to_group(parts: Vec<ObjectPart>) -> crate::ObjectGroup {
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// A scene holding `groups`, with the sweep's period set to `period` frames.
/// The field is the pin's `m_update_temp_cleaning` (`Scene.cs` 391), which the
/// config key `UpdateTempCleaningEveryNSeconds` would write once it is read;
/// until then the region's value is the constant and a test sets it by hand.
fn temp_scene(groups: Vec<crate::ObjectGroup>, period: u64) -> Scene {
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.update_temp_cleaning_every_n_frames = period;
    scene
}

/// One box on the row's root uuid, the bit already on its part and the period
/// set. The local id is resolved from the store and not assumed: `object_scene`
/// hands out 1, 2, 3, … in part order, and the sweep reads the table by that id.
fn temp_box(sitter: bool, period: u64) -> (Scene, u32) {
    let owner = Uuid::from_u128(TO_OWNER);
    let root = Uuid::from_u128(TO_ROOT);
    let mut part = if sitter {
        to_seat(root, owner)
    } else {
        to_part(root, owner)
    };
    part.flags |= crate::prim_flags::TEMPORARY_ON_REZ;
    let scene = temp_scene(vec![to_group(vec![part])], period);
    let local_id = scene.objects.root_of_uuid(root).expect("the box");
    (scene, local_id)
}

/// Puts a deadline on the box, `ticks` from the wall clock: negative for one
/// `CleanTempObjects` has already passed and positive for one still to come.
fn age_box(scene: &Scene, root: u32, ticks: i64) {
    scene
        .objects
        .set_temp_expiry_for_test(root, crate::viewer_cache::utc_ticks() + ticks);
}

/// One minute ahead, the figure `ResetExpire` writes (`SceneObjectPart.cs`
/// 2153-2156) and the one a box that has just been marked carries.
fn fresh_box(scene: &Scene, root: u32) {
    age_box(scene, root, crate::persist::TICKS_PER_MINUTE);
}

/// Attaches a viewer and arrives it, so `Scene::presences` holds the key: the
/// sitter figure walks the presences and the kill goes to the open viewer.
fn arrive(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = open_stored_viewer(scene, agent);
    let (reply, _stored) = pending();
    assert!(
        answer(
            Request::Arrive {
                agent,
                pose: pose_at(TO_AT),
                look_at: [1.0, 0.0, 0.0],
                reply,
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the viewer arrived"
    );
    drain_feed(&feed);
    feed
}

/// Seats an arrived agent through the viewer's own sit request, the path
/// `HandleAgentRequestSit` (3569-3605) runs and the one that writes the
/// presence's `Avatar::seat` record.
fn seat_viewer(scene: &mut Scene, agent: Uuid, seat: Uuid) {
    apply(
        Inbound::SitRequest {
            agent,
            target: seat,
            offset: [0.0, 0.0, 0.0],
        },
        scene,
    );
    assert!(
        scene.presences[&agent].seat.is_some(),
        "the viewer's sit held the seat on the presence's own record"
    );
}

/// Creates an NPC and seats it through `NPCModule.Sit` (329-340), the door that
/// writes the body's seat and not the viewer's — the second pipeline
/// [`Scene::temp_sitter_roots`] has to read.
fn seat_npc(scene: &mut Scene, npc: Uuid, seat: Uuid) {
    let input = crate::npc::NpcCreate {
        agent_id: Some(npc),
        first_name: "Sitter".to_owned(),
        last_name: "Npc".to_owned(),
        position: TO_AT,
        owner: Uuid::from_u128(TO_OWNER),
        sense_as_agent: true,
        group_title: "- NPC -".to_owned(),
        group_id: Uuid::nil(),
        appearance: crate::npc::NpcAppearance {
            visual_params: vec![9, 8, 7],
            texture: vec![6, 5],
            height: 1.85,
            hover: 0.25,
        },
    };
    let created = create_npc(scene, input).expect("the npc");
    assert_eq!(created, npc);
    assert!(npc_sit(scene, npc, seat), "the NPC module seated the npc");
    assert!(
        scene.presences[&npc].body.sitting_on().is_some(),
        "the NPC door holds the seat on the body and not on the viewer's record"
    );
    assert!(
        scene.presences[&npc].seat.is_none(),
        "and leaves the viewer's record alone: the two pipelines write different halves of the pin's one sitter list"
    );
}

/// The box is gone: its group left the store and every open viewer took both
/// kills, the immediate `SendKillObject` and the delayed
/// `SendEntityUpdate(part, PrimUpdateFlags.Kill)` (`SceneObjectGroup.cs`
/// 3014-3052).
fn assert_deleted(scene: &Scene, feed: &ViewerFeed, root: u32) {
    assert!(
        scene.objects.describe(root).is_none(),
        "the temporary box left the store"
    );
    let (immediate, delayed) = take_kills(feed, root);
    assert!(
        immediate >= 1,
        "the viewer took the immediate kill, {immediate} of them"
    );
    assert!(
        delayed >= 1,
        "the viewer took the delayed kill, {delayed} of them"
    );
}

/// The box is there and nothing was sent for it.
fn assert_stayed(scene: &Scene, feed: &ViewerFeed, root: u32) {
    assert!(
        scene.objects.describe(root).is_some(),
        "the temporary box is still in the store"
    );
    assert_eq!(
        take_kills(feed, root),
        (0, 0),
        "and no viewer was told anything about it"
    );
}

/// `CleanTempObjects`'s four tests and its delete (6012-6025): the group is not
/// deleted, its root carries `PrimFlags.TemporaryOnRez`, `GetSittingAvatarsCount()`
/// is 0 and `RootPart.Expires` is at or behind `DateTime.UtcNow` — then
/// `DeleteSceneObject(grp, false)`, the 2-arg overload that forwards with
/// `removeScripts: true` (2923-2926) and is the same door a viewer derez takes.
/// Ferroan's counterpart is `Scene::delete_without_trash`, which the frame's own
/// tick reaches through `clean_temp_objects`.
///
/// A `<=` in place of the pin's `Expires <= now` and a missing call in `tick`
/// both fail here, and so does a sweep that read the region's objects instead of
/// the deadline table: the box below holds no runtime row until `age_box` gives
/// it one.
#[test]
fn the_expired_temporary_box_leaves_on_its_sweep_frame() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    // `tick` counts the frame first (`Scene.Update` 1768), so the
    // second call runs at frame 3 and the gate `3 % 3 == 0` lets the sweep in.
    let _ = tick(&mut scene, None, 2);

    assert_deleted(&scene, &feed, root);
    assert_eq!(
        scene.objects.temp_expiry_ticks(root),
        None,
        "the group left, and its deadline left with it"
    );
}

/// The same box with a minute still to run: `Expires <= now` is false, so the
/// pass refuses it and the deadline survives to the next one. The pin's
/// `ResetExpire` writes `new TimeSpan(600000000)` and its sweep compares against
/// `DateTime.UtcNow`, so the figure is a minute and not the frame's own period —
/// a sweep that deleted on the first frame it saw would pass the case above and
/// fail here.
#[test]
fn a_fresh_temporary_box_stays_past_its_sweep_frames() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    fresh_box(&scene, root);

    for frames in 0..9 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, root);
    let deadline = scene.objects.temp_expiry_ticks(root).expect("the deadline");
    let now = crate::viewer_cache::utc_ticks();
    assert!(
        deadline > now,
        "the refused box kept its own deadline, {deadline}, against the clock {now}"
    );
}

/// The gate is `Frame % m_update_temp_cleaning == 0` (`Scene.cs` 1857), not every
/// frame and not a countdown: with the period at 5 the sweep runs on frames 5,
/// 10 and 15 and on no frame between. `tick` counts the frame first, so the call
/// carrying `frames` runs at `frames + 1`.
///
/// A region with no temporary object takes one map read on those frames and
/// nothing at all on the rest, which is the whole reason the candidate list is
/// the deadline table and not `GetEntities()` (5992).
#[test]
fn the_sweep_runs_on_its_frame_and_not_on_the_ones_between() {
    let (mut scene, root) = temp_box(false, 5);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    for frames in 0..4 {
        let _ = tick(&mut scene, None, frames);
        assert_stayed(&scene, &feed, root);
    }

    let _ = tick(&mut scene, None, 4);
    assert_deleted(&scene, &feed, root);
}

/// The third of the pin's four tests: `GetSittingAvatarsCount()` is not 0
/// (`SceneObjectGroup.cs` 6777-6781), so the group stays and its deadline stays
/// with it, to be compared again on the next due frame. The sitter here is an
/// NPC, seated through `NPCModule.Sit` (329-340) onto the body's seat — the
/// pipeline [`Scene::npc_sitters_of_group`] reads and
/// [`Scene::sitters_of_group`] does not, and the one the parcel sweep's own
/// sitter set drops. This one keeps it, because `CleanTempObjects` compares a
/// count and not a parcel rule.
///
/// The stand at the end is what makes the case about the sitter and not about
/// something else in the scene: the same box, the same deadline and the same
/// frame leave once nobody is on it.
#[test]
fn an_npc_sitter_keeps_the_temporary_box_until_it_stands() {
    let (mut scene, root) = temp_box(true, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    let npc = Uuid::from_u128(TO_NPC);
    let seat = Uuid::from_u128(TO_ROOT);
    seat_npc(&mut scene, npc, seat);
    age_box(&scene, root, -1);

    // Frames 1 to 6, the sweep running at 3 and at 6 and refusing the box both
    // times: the sitter is read on every pass, not only on the one the deadline
    // falls due.
    for frames in 0..6 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, root);
    assert!(
        scene.objects.temp_expiry_ticks(root).is_some(),
        "a box with a sitter keeps its deadline for the next due frame"
    );

    // The stand is what makes the case about the sitter and not about something
    // else in the scene: the same box, the same deadline and the same period. The
    // tick after it runs at frame 7, which a period of 3 refuses, so the box is
    // still there on the frame the gate would have swept it — and frame 9 is the
    // pass that reads it with nobody on it and deletes it.
    assert!(npc_stand(&mut scene, npc), "the npc stood up");
    let _ = tick(&mut scene, None, 6);
    assert_stayed(&scene, &feed, root);

    let _ = tick(&mut scene, None, 8);
    assert_deleted(&scene, &feed, root);
}

/// The fourth pipeline: a viewer's own sit request writes the presence's
/// `Avatar::seat` record and not the body's (`ScenePresence.cs` 3528 and 3747,
/// the two `AddSittingAvatar` callers a viewer reaches), so a sitter figure that
/// read only the NPC door's seat would delete a box somebody is sitting on. The
/// pin's `m_sittingAvatars` takes both, because `AddSittingAvatar`
/// (`SceneObjectPart.cs` 5863-5882) adds to the group's list whatever part it is
/// called on, sit target or none.
#[test]
fn a_viewer_sitter_keeps_the_temporary_box() {
    let (mut scene, root) = temp_box(true, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    let seat = Uuid::from_u128(TO_ROOT);
    seat_viewer(&mut scene, agent, seat);
    age_box(&scene, root, -1);

    for frames in 0..6 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, root);
}

/// The bit is the pin's second test (`Scene.cs` 6020-6022) and it is read on
/// every pass, not only when the deadline is written: a box whose
/// `TemporaryOnRez` came off stays, however long its `Expires` has been in the
/// past. `RemFlag` (`SceneObjectPart.cs` 3207-3210) clears the mask and writes
/// nothing else, so the stale deadline is still in the part when the sweep reads
/// it — and the sweep is what drops it here, because Ferroan's candidate list is
/// that deadline and a stale entry would be re-tested forever.
///
/// An edit is the door, not a field write: `prim_flags::update_prim_flags` is the
/// only production writer of the bit, and `Scene::apply_flag_edit` is what a
/// viewer's `UpdateFlags` reaches.
#[test]
fn the_flag_taken_off_keeps_the_box_and_retires_its_deadline() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: root,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: None,
        });
    assert_eq!(
        scene.objects.root_is_temporary(root),
        Some(false),
        "the bit is off"
    );

    for frames in 0..6 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, root);
    assert_eq!(
        scene.objects.temp_expiry_ticks(root),
        None,
        "the stale deadline was retired by the pass that refused the box"
    );
}

/// The one guard here with no pin counterpart, and the reason it is here:
/// Ferroan's crossing removes the group from the runtime layer the candidate walk
/// reads, and a delete mid-crossing would kill an id no viewer holds. The pin's
/// `CleanTempObjects` has no such test — it snapshots `GetEntities()` and deletes
/// whatever is due — so a crossing box in the pin is swept like any other.
///
/// `begin_crossing` is the `AbsolutePosition` setter's mark (`Scene.cs`
/// 943-945 through `StoredScene::begin_crossing`) and `clear_transit` is the end
/// of the crossing that keeps the group.
#[test]
fn a_crossing_box_holds_its_deadline_until_the_crossing_ends() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    assert!(
        scene.objects.begin_crossing(root).is_some(),
        "the crossing started and marked the root"
    );
    assert!(scene.objects.in_transit(root));

    let _ = tick(&mut scene, None, 2);
    assert_stayed(&scene, &feed, root);
    assert!(
        scene.objects.temp_expiry_ticks(root).is_some(),
        "a box in transit keeps its deadline for the next due frame"
    );

    scene.objects.clear_transit(&[root]);
    let _ = tick(&mut scene, None, 5);

    assert_deleted(&scene, &feed, root);
}

/// The deadline leaves with its owner. `remove_group` drops the entry for every
/// part of the group, so a box that left through any other door — a viewer's
/// derez, a return, a crossing that ended by leaving — leaves no candidate behind
/// for a later pass to walk, and the sweep's candidate list stays the region's
/// temporary parts and not every id the region ever marked.
#[test]
fn a_deleted_temporary_box_takes_its_deadline_with_it() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    fresh_box(&scene, root);
    assert!(
        scene.objects.temp_expiry_ticks(root).is_some(),
        "the box is a candidate before it leaves"
    );

    assert!(
        scene.delete_without_trash(root),
        "the box left through the door"
    );
    assert!(
        scene.objects.temp_expiry_roots().is_empty(),
        "the candidate list is empty once the box is gone"
    );
    assert_eq!(
        take_kills(&feed, root),
        (1, 1),
        "the door itself sent the immediate and the delayed kill"
    );

    for frames in 0..6 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_eq!(
        take_kills(&feed, root),
        (0, 0),
        "and the sweep sent none of its own for a box that had already left"
    );
}

/// A region with no temporary object: the sweep is one map read on the frames the
/// gate lets through and nothing at all on the rest, and a box that carries no
/// bit is not a candidate however its deadline reads. This is the ordinary case
/// the candidate list was chosen for — the pin's pass walks every entity in the
/// region (`Scene.cs` 5992, 6013) and costs the object count every 180 frames.
#[test]
fn a_permanent_box_is_never_a_candidate() {
    let owner = Uuid::from_u128(TO_OWNER);
    let root = Uuid::from_u128(TO_ROOT);
    let mut part = to_part(root, owner);
    part.flags &= !crate::prim_flags::TEMPORARY_ON_REZ;
    let mut scene = temp_scene(vec![to_group(vec![part])], 3);
    let local_id = scene.objects.root_of_uuid(root).expect("the box");
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    // A deadline with no bit behind it: the shape `RemFlag` leaves, and the shape
    // a stored row from a region that has since cleared the bit would carry.
    age_box(&scene, local_id, -crate::persist::TICKS_PER_MINUTE);

    for frames in 0..9 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, local_id);
    assert_eq!(
        scene.objects.temp_expiry_ticks(local_id),
        None,
        "the pass retired the entry whose bit had come off"
    );
}
/// The pin's own recording, read back as a fixture:
/// [observations.json](../../../../../fixtures/temp-objects/observations.json),
/// written by `cargo xtask temp-objects generate` from the compiled
/// `CleanTempObjects`, `AddFlag` and `RemFlag` at Pin10 and the delete the sweep
/// runs. `cargo xtask temp-objects verify` re-runs that oracle against the pin;
/// what this replays is the recording through Ferroan's own sweep, so the two
/// rigs have to agree on the outcome and not only on the figures.
///
/// Compared is what both sides witness: which boxes a pass left, the bit and the
/// deadline every surviving box carried at the instant the pass read it, and the
/// kills every open viewer took, by agent, kind and box. Three recorded fields
/// are not compared, and the reason is each rig's shape rather than the port's.
/// `sitting` is the pin's own per-group count and Ferroan holds no mirror of that
/// list; its counterpart is the outcome — a seated box staying, an unseated one
/// leaving — which the cases above assert directly. The immediate kill's
/// `detail` is the pin allocator's local id, a number Ferroan's allocator does
/// not share. And `removed` names the box by the oracle's fixed uuid: Ferroan's
/// store row carries that uuid and its frame does not read it.
#[derive(Deserialize)]
struct Fixture {
    revision: String,
    cases: Vec<RecordedCase>,
}

#[derive(Deserialize)]
struct RecordedCase {
    input: RecordedInput,
    expected: RecordedExpected,
}

#[derive(Deserialize)]
struct RecordedInput {
    name: String,
    objects: Vec<RecordedObject>,
    before: Option<String>,
    between: Option<String>,
    sweeps: i32,
}

/// One box the rig built: the bit, the deadline it was moved to and the presence
/// seated on it, if any.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedObject {
    tag: String,
    temporary: bool,
    expires_minutes: Option<f64>,
    sitter: Option<String>,
}

#[derive(Deserialize)]
struct RecordedExpected {
    sweeps: Vec<RecordedSweep>,
}

#[derive(Deserialize)]
struct RecordedSweep {
    boxes: Vec<RecordedBox>,
    kills: Vec<RecordedKill>,
}

/// One box as the pin read it after one pass. The recording's `sitting` is not
/// here: it is the pin's own per-group count, Ferroan holds no mirror of that
/// list, and the doc above says what stands in its place.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedBox {
    tag: String,
    in_scene: bool,
    deleted: bool,
    temporary: bool,
    expired: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordedKill {
    agent: String,
    kind: String,
    tag: String,
}

/// The fixture's box uuids — the table the oracle writes
/// (`tools/temp-oracle/Program.cs`, `BoxUuid`), so both rigs name a box by the
/// same uuid and the recording's `removed` entries read against it.
fn recorded_box_uuid(tag: &str) -> Uuid {
    let low: u128 = match tag {
        "expired" => 0x61,
        "fresh" => 0x62,
        "stamped" => 0x63,
        "sitterbox" => 0x64,
        "npcbox" => 0x65,
        "plain" => 0x66,
        "offbox" => 0x67,
        other => panic!("the recording names an unknown box {other}"),
    };
    Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | low)
}

/// The three presences the rigs seat, by the name the recording gives them.
fn recorded_agent(kind: &str) -> Uuid {
    match kind {
        "watcher" => Uuid::from_u128(TO_AGENT),
        "user" => Uuid::from_u128(TO_SITTER),
        "npc" => Uuid::from_u128(TO_NPC),
        other => panic!("the recording names an unknown presence {other}"),
    }
}

#[test]
fn the_temporary_object_recording_replays_through_ferroans_sweep() {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../fixtures/temp-objects/observations.json"
    ))
    .unwrap();
    assert_eq!(
        fixture.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording is of the pinned revision"
    );
    assert_eq!(fixture.cases.len(), 10, "the recording's case count");
    for case in &fixture.cases {
        replay_case(case);
    }
}

/// One recorded case rebuilt in Ferroan and run through the same sweep, pass by
/// pass. A period of 1 makes every frame a sweep frame, so one tick is one pass
/// and the passes line up with the recording's by index.
fn replay_case(case: &RecordedCase) {
    let name = case.input.name.as_str();
    let owner = Uuid::from_u128(TO_OWNER);
    assert_eq!(
        case.expected.sweeps.len() as i32,
        case.input.sweeps.max(1),
        "case {name}: one recorded sweep per pass the rig ran"
    );

    let mut groups = Vec::new();
    for (index, spec) in case.input.objects.iter().enumerate() {
        let uuid = recorded_box_uuid(&spec.tag);
        let mut part = if spec.sitter.is_some() {
            to_seat(uuid, owner)
        } else {
            to_part(uuid, owner)
        };
        // A little apart, so no two roots share a spot the tick's other legs
        // read. The pin stacks them all on one position; the sweep reads no
        // position, and nothing here compares one.
        part.group_position = [TO_AT[0] + 8.0 * index as f32, TO_AT[1], TO_AT[2]];
        part.flags &= !crate::prim_flags::TEMPORARY_ON_REZ;
        if spec.temporary {
            part.flags |= crate::prim_flags::TEMPORARY_ON_REZ;
        }
        groups.push(to_group(vec![part]));
    }
    let mut scene = temp_scene(groups, 1);

    // The deadline each box carries. `AddFlag` stamps a minute (`ResetExpire`,
    // `SceneObjectPart.cs` 2153-2156) and `ExpiresMinutes` then moves it; a box
    // the rig never stamped holds `DateTime.MinValue` — its field has no
    // initialiser (562) and nothing in the pin assigns it but the `Expires`
    // setter — which reads expired, and Ferroan's counterpart of that is a
    // deadline in the past: the same relation, and the bit is what keeps the box
    // either way.
    let mut roots = Vec::new();
    for spec in &case.input.objects {
        let root = scene
            .objects
            .root_of_uuid(recorded_box_uuid(&spec.tag))
            .unwrap_or_else(|| {
                panic!(
                    "the recording names a box Ferroan did not admit: {}",
                    spec.tag
                )
            });
        let now = crate::viewer_cache::utc_ticks();
        let ticks = match spec.expires_minutes {
            Some(minutes) => now + (minutes * crate::persist::TICKS_PER_MINUTE as f64) as i64,
            None if spec.temporary => now + crate::persist::TICKS_PER_MINUTE,
            None => now - crate::persist::TICKS_PER_MINUTE,
        };
        scene.objects.set_temp_expiry_for_test(root, ticks);
        roots.push((spec.tag.clone(), root));
    }

    // The watcher every case seats. `DeleteGroupFromScene` walks every presence,
    // root agent and child alike (`SceneObjectGroup.cs` 3029-3050), so this is
    // the feed that carries the kills whatever else the scene holds.
    let mut feeds = vec![(
        "watcher".to_owned(),
        arrive(&mut scene, recorded_agent("watcher")),
    )];
    for spec in &case.input.objects {
        let Some(kind) = spec.sitter.as_deref() else {
            continue;
        };
        let agent = recorded_agent(kind);
        let seat = recorded_box_uuid(&spec.tag);
        match kind {
            // A viewer's own sit request, the door that writes the presence's
            // `Avatar::seat` record.
            "user" => {
                let feed = arrive(&mut scene, agent);
                seat_viewer(&mut scene, agent, seat);
                feeds.push(("user".to_owned(), feed));
            }
            // An NPC, seated through `NPCModule.Sit` onto the body's seat. It
            // takes no feed: no case in the recording deletes a box an NPC sits
            // on, so there is nothing sent to it to compare.
            "npc" => seat_npc(&mut scene, agent, seat),
            other => panic!("the recording names an unknown sitter {other}"),
        }
    }

    for (index, sweep) in case.expected.sweeps.iter().enumerate() {
        let action = if index == 0 {
            case.input.before.as_deref()
        } else {
            case.input.between.as_deref()
        };
        replay_act(&mut scene, action, &case.input.objects, &roots);

        // What each surviving box carries at the instant the pass reads it. The
        // pin reads both figures off the part inside the sweep; Ferroan's store
        // answers the same two questions before it, and a box the pass deletes
        // loses its deadline with it, so this is the last reading either side
        // takes while the box is still there.
        let now = crate::viewer_cache::utc_ticks();
        for recorded in &sweep.boxes {
            // The pin answers two questions about a box it deleted — the graph's
            // and the group's mark — and the answer below is the one question
            // Ferroan's store can carry, so the recording has to hold them
            // agreeing for it to stand in.
            assert_eq!(
                recorded.in_scene, !recorded.deleted,
                "case {name}: the pin's two answers for {} disagree",
                recorded.tag
            );
            let root = replay_root(name, &roots, &recorded.tag);
            if scene.objects.describe(root).is_none() {
                continue;
            }
            assert_eq!(
                scene.objects.root_is_temporary(root),
                Some(recorded.temporary),
                "case {name}: the bit the pass read on {}",
                recorded.tag
            );
            let deadline = scene
                .objects
                .temp_expiry_ticks(root)
                .unwrap_or_else(|| panic!("case {name}: {} carries no deadline", recorded.tag));
            assert_eq!(
                deadline <= now,
                recorded.expired,
                "case {name}: the deadline the pass read on {}",
                recorded.tag
            );
        }

        let _ = tick(&mut scene, None, index as u64);

        // The boxes the pass left: a group the pin deleted is out of the graph it
        // reads, and a group Ferroan deleted is out of its store.
        let mut recorded_left: Vec<&str> = sweep
            .boxes
            .iter()
            .filter(|recorded| recorded.deleted)
            .map(|recorded| recorded.tag.as_str())
            .collect();
        recorded_left.sort_unstable();
        let mut ferroan_left: Vec<&str> = roots
            .iter()
            .filter(|(_, root)| scene.objects.describe(*root).is_none())
            .map(|(tag, _)| tag.as_str())
            .collect();
        ferroan_left.sort_unstable();
        assert_eq!(
            ferroan_left, recorded_left,
            "case {name}: the boxes the pass left"
        );

        // And the kills, one drain per viewer per pass so a pass's own sends are
        // the ones compared. The pin's immediate kill names the root part's
        // local id in `detail`; that number is the pin allocator's and is not
        // compared, the box it names being the `tag` beside it.
        let mut ferroan_kills: Vec<(String, String, String)> = Vec::new();
        for (agent, feed) in &feeds {
            for (tag, immediate, delayed) in take_kills_by_box(feed, &roots) {
                if immediate > 0 {
                    ferroan_kills.push((agent.clone(), "immediate".to_owned(), tag.clone()));
                }
                if delayed > 0 {
                    ferroan_kills.push((agent.clone(), "delayed".to_owned(), tag));
                }
            }
        }
        ferroan_kills.sort();
        let mut recorded_kills: Vec<(String, String, String)> = sweep
            .kills
            .iter()
            .map(|kill| (kill.agent.clone(), kill.kind.clone(), kill.tag.clone()))
            .collect();
        recorded_kills.sort();
        assert_eq!(
            recorded_kills, ferroan_kills,
            "case {name}: the kills the pass sent, by agent, kind and box"
        );
    }
}

/// One viewer's kills in one pass, counted per box. The drain is one per feed and
/// pass and not one per box, which is where this part ways with
/// [`super::take_kills`]: that helper empties the feed whatever box it is asked
/// about and counts only the kills naming that box, so asking it box by box lets
/// the first box swallow the whole pass and leaves the box that actually went
/// with nothing to count. Every other case in the recording holds one box, where
/// the two shapes agree; the mixed case holds four and deletes one.
fn take_kills_by_box(feed: &ViewerFeed, roots: &[(String, u32)]) -> Vec<(String, usize, usize)> {
    use crate::terse::ViewerUpdate;
    let mut immediate = vec![0usize; roots.len()];
    let mut delayed = vec![0usize; roots.len()];
    loop {
        let batch = feed.take_avatar_packets(64);
        if batch.is_empty() {
            break;
        }
        for packet in &batch {
            let crate::avatars::AvatarPacket::Kill(ids) = packet else {
                continue;
            };
            for (index, (_, root)) in roots.iter().enumerate() {
                if ids.contains(root) {
                    immediate[index] += 1;
                }
            }
        }
    }
    feed.begin_update_pass();
    while let Some(update) = feed.take_update() {
        let ViewerUpdate::Kill { local_id } = update else {
            continue;
        };
        for (index, (_, root)) in roots.iter().enumerate() {
            if root == &local_id {
                delayed[index] += 1;
            }
        }
    }
    roots
        .iter()
        .enumerate()
        .map(|(index, (tag, _))| (tag.clone(), immediate[index], delayed[index]))
        .collect()
}

/// One named action, ahead of the first pass or between two, on the doors the
/// recording's own rig used: the two flag writes through the edit that produces
/// them in production, and the stand through the presence's own release.
fn replay_act(
    scene: &mut Scene,
    action: Option<&str>,
    objects: &[RecordedObject],
    roots: &[(String, u32)],
) {
    match action {
        None => {}
        Some("rem") => replay_flag(scene, objects, roots, false),
        Some("rem-then-add") => {
            replay_flag(scene, objects, roots, false);
            replay_flag(scene, objects, roots, true);
        }
        Some("stand") => {
            let spec = objects
                .iter()
                .find(|spec| spec.sitter.as_deref() == Some("user"))
                .unwrap_or_else(|| panic!("the case names a sitter to stand and holds none"));
            let agent = recorded_agent("user");
            scene.stand_up_sitter(agent, recorded_box_uuid(&spec.tag));
            assert!(
                scene.presences[&agent].seat.is_none(),
                "the stand released the viewer's seat"
            );
        }
        Some(other) => panic!("the recording names an unknown action {other}"),
    }
}

/// The bit off or on through `Scene::apply_flag_edit`, the door a viewer's
/// `UpdateFlags` reaches and the only production writer of the transition. The
/// two cases that use it hold one box each, as the oracle's rig requires.
fn replay_flag(
    scene: &mut Scene,
    objects: &[RecordedObject],
    roots: &[(String, u32)],
    temporary: bool,
) {
    let (spec, rest) = objects
        .split_first()
        .unwrap_or_else(|| panic!("the action names one box and the case holds none"));
    assert_eq!(
        rest.len(),
        0,
        "the action names one box and the case holds {}",
        objects.len()
    );
    scene
        .objects
        .apply_flag_edit(&crate::prim_flags::PrimFlagEdit::Flags {
            local_id: replay_root("the flag action", roots, &spec.tag),
            use_physics: false,
            temporary,
            phantom: false,
            extra: None,
        });
}

fn replay_root(name: &str, roots: &[(String, u32)], tag: &str) -> u32 {
    roots
        .iter()
        .find(|(held, _)| held == tag)
        .map(|(_, root)| *root)
        .unwrap_or_else(|| {
            panic!("case {name}: the recording names a box the rig did not build: {tag}")
        })
}
