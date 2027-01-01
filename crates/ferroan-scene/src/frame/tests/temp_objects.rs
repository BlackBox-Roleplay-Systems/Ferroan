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
//! and no runtime row. A box built here with the bit already on its part does
//! carry a deadline of its own — admission seeds every restored temporary part
//! as already expired, the figure the pin reads off an unstamped `m_expires`
//! (`SceneObjectPart.cs` 562 at Pin10 `7dbaf74dd6`, deleted at `Scene.cs` 6024)
//! — so each case that wants a different minute stamps one with
//! [`StoredScene::set_temp_expiry_for_test`], the way time running out — or
//! still to run — would. A case that wants the box left alone ages its root
//! forward;
//! `a_delinked_child_of_a_startup_linkset_is_deleted_when_its_deadline_is_due`
//! says why at its own call. The stamp itself — `ResetExpire`'s minute, written
//! on the bit's 0→1 transition and dropped on its 1→0 — is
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
/// The two neighbours `a_batch_of_expirations_touches_the_group_it_deletes` seats
/// beside the expired box, in the same block and not in the many-object one below.
const TO_ROOT_NEIGHBOUR: u128 = 0x849_0002;
const TO_ROOT_FURTHER: u128 = 0x849_0003;
/// The two parts of the startup-loaded linkset
/// `a_delinked_child_of_a_startup_linkset_is_deleted_when_its_deadline_is_due`
/// admits, in the row's small block and not in the many-object one below.
const TO_LINK_ROOT: u128 = 0x849_0004;
const TO_LINK_CHILD: u128 = 0x849_0005;
const TO_AGENT: u128 = 0x849_0101;
const TO_NPC: u128 = 0x849_0102;
/// The recording's second viewer, the one it seats as a user sitter.
const TO_SITTER: u128 = 0x849_0103;
const TO_OWNER: u128 = 0x849_0201;
/// The many-object region's uuids, a block the row's small one above never
/// reaches: a hundred thousand of them, handed out in admission order.
const TO_FILLER: u128 = 0x0849_0000_0000_0000;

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
/// The field is the pin's `m_update_temp_cleaning` (`Scene.cs` 391), which a
/// region reads from `[Startup] UpdateTempCleaningEveryNSeconds` at open
/// (`temp_cleaning_interval`, read at `scene_open.rs` 227 and installed at 557)
/// and which `frame::the_temp_cleaning_interval_reads_the_key_and_refuses_what_it_cannot_divide_by`
/// witnesses on the read, `frame::a_configured_sweep_period_reaches_the_scene_through_region_startup`
/// on the handle's `#[cfg(test)]` copy of the install, and
/// `frame::scene_open_installs_the_period_it_read_on_the_scene_and_not_on_the_constant`
/// on the install the `Scene` itself takes. A hand-made scene does not pass through
/// the open, so a case here sets the field by hand — and the period is what the
/// gate reads, so a case whose sweep never fires under 3 would redden on a gate
/// that went back to the constant.
fn temp_scene(groups: Vec<crate::ObjectGroup>, period: u64) -> Scene {
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));
    scene.update_temp_cleaning_every_n_frames = period;
    scene
}

/// One solo part on `root`, the bit on or off as `temporary` says: a group with
/// a single admitted part, which is the shape the deadline table's roots are in
/// most often and the one a span of one part covers.
fn solo_group(root: Uuid, temporary: bool) -> crate::ObjectGroup {
    let mut part = to_part(root, Uuid::from_u128(TO_OWNER));
    if temporary {
        part.flags |= crate::prim_flags::TEMPORARY_ON_REZ;
    }
    to_group(vec![part])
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

/// One part of a temporary linkset. `blank_part` carries no permission masks and
/// `ObjectDelink` reads `PERM_MODIFY` off the owner's (`object_permissions.rs`
/// 264, over the `unlocked` bit `client_flags.rs` 150 reads off the root's
/// `owner_mask`), so the part takes the three masks `link_part` gives the link
/// tests' parts, beside the bit the sweep reads.
fn to_temp_part(uuid: Uuid, owner: Uuid) -> ObjectPart {
    let mut part = to_part(uuid, owner);
    part.base_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.next_owner_mask = ferroan_types::PERM_MOVE | ferroan_types::PERM_TRANSFER;
    part.flags |= crate::prim_flags::TEMPORARY_ON_REZ;
    part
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
                active_group: None,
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
            outfit: Default::default(),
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
/// past.
///
/// `RemFlag` (`SceneObjectPart.cs` 3207-3210) clears the mask and writes nothing
/// else, so the pin still holds the stale deadline when the sweep reads it —
/// harmless there only because the flag gate (6022) reads first. Ferroan does not
/// carry the stale entry: the deadline table's invariant is that an entry exists
/// only while the bit is on, and the edit that clears the bit drops it
/// (`StoredScene::note_temporary_expiry`), so a candidate list built from the
/// table cannot hold a box the pin would refuse. The sweep still retires an entry
/// whose bit is off, for a door that changed the bit without telling the table.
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
    assert_eq!(
        scene.objects.temp_expiry_ticks(root),
        None,
        "the edit that took the bit off dropped the deadline, before any pass ran"
    );

    for frames in 0..6 {
        let _ = tick(&mut scene, None, frames);
    }

    assert_stayed(&scene, &feed, root);
}

/// A due box is deleted while its crossing is in flight, and the crossing's later
/// reply then does nothing. That is the pin's race and Ferroan matches it:
/// `CleanTempObjects` names no transit among its four tests (`Scene.cs`
/// 6020-6025) and fires the sweep on the work-manager pool beside
/// `CrossAsyncCore` (1859-1861), so an expired, unseated group that is crossing is
/// removed with both kills. Ferroan's `begin_crossing` is the `AbsolutePosition`
/// setter's mark only (`Scene.cs` 943-945 through `StoredScene::begin_crossing`);
/// nothing else reads it, so it is not a hold.
///
/// Both replies are then the pin's own late ones. The one that keeps the group
/// (`SceneObjectGroup.cs` 1840-1880) clears the transit ids before its hidden test
/// and answers nothing, so the frame's `keep_after_crossing` offers no appearance.
/// The one that deletes it (`EntityTransferModule.cs` 2988 at Pin9,
/// `DeleteSceneObject(grp, silent: true)`) finds the group already gone: the pin's
/// lookup by uuid fails and its `RemoveObject` never runs, and Ferroan's
/// `end_crossing_left` answers false through `remove_group`'s `removed` guard and
/// queues no second row delete.
#[test]
fn a_due_box_is_deleted_while_its_crossing_is_in_flight() {
    let (mut scene, root) = temp_box(false, 3);
    let root_id = Uuid::from_u128(TO_ROOT);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    assert!(
        scene.objects.begin_crossing(root).is_some(),
        "the crossing started and marked the root"
    );
    assert!(scene.objects.in_transit(root));

    let _ = tick(&mut scene, None, 2);
    assert_deleted(&scene, &feed, root);
    assert_eq!(
        scene.objects.temp_expiry_ticks(root),
        None,
        "the deadline left with the group"
    );
    assert!(
        scene.objects.in_transit(root),
        "nothing told the crossing its group went, so the mark is still set"
    );
    assert!(
        take_storage_deletes(&mut scene).contains(&root_id),
        "the sweep queued the box's own row delete"
    );

    assert!(
        scene.objects.end_crossing_kept(root, &[root]).is_empty(),
        "the keeping reply offers no part for the frame to update"
    );
    assert!(
        !scene.objects.in_transit(root),
        "and clears the mark, as `CrossAsyncCompleted` does"
    );

    // The deleting reply. The flush before the drain is what makes the last
    // assertion mean something: `end_crossing_left` queues and does not flush, and
    // a queued-but-unflushed delete is invisible to the hold channel.
    scene.flush_storage_deletes();
    assert!(
        !scene.objects.end_crossing_left(root, root_id),
        "the group is already gone, so the crossing's delete answers false"
    );
    scene.flush_storage_deletes();
    assert!(
        take_storage_deletes(&mut scene).is_empty(),
        "and queues no second row delete for an object the pin never found"
    );
}

/// The ordering the review's second FIX names (Q849): the sweep deletes an
/// expired box that is crossing, and the crossing's success reply arrives
/// **before** the viewer drains. The pin queues the delayed kill inside the
/// delete the sweep runs — `DeleteSceneObject(grp, false)` forwarding with
/// `removeScripts: true` (2923-2926) into `DeleteGroupFromScene(silent: false)`,
/// whose `!silent` half sends the immediate `SendKillObject` (3044) and enqueues
/// the delayed `SendEntityUpdate(part, PrimUpdateFlags.Kill)` (3046) — and its
/// drain loop consumes a queued `Kill` **ahead of** the `inTransit` test
/// (`LLClientView.cs` 5055-5061 against 5070), so the kill rides through a reply
/// that finds the group gone. Nothing in the pin's crossing path removes one
/// either: `CrossPrimGroupIntoNewRegion` calls `ClearUpdateSchedule` on the root
/// (`EntityTransferModule.cs` 2975), which clears the part's `UpdateFlag` word
/// (`SceneObjectPart.cs` 2083) and not the queue. Ferroan's `finish_crossing`
/// emptied the queue whatever it held, taking the delayed kill with it and
/// leaving the viewer holding an object the region had deleted — the immediate
/// kill arrived and the delayed one never did.
///
/// `a_due_box_is_deleted_while_its_crossing_is_in_flight` above cannot see this,
/// and the review names why: it drains the feed through `assert_deleted`'s
/// `take_kills` before it exercises the storage completion methods, so the kill
/// is already gone by the time the reply runs. This case starts the crossing
/// through `start_crossing` —
/// the door the frame's own border check reaches, and the one that populates
/// `crossings`, where the store-level `begin_crossing` above does not — and
/// answers the reply before any drain.
#[test]
fn a_crossing_reply_after_the_sweep_keeps_the_delayed_kill() {
    let (mut scene, root) = temp_box(false, 3);
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    age_box(&scene, root, -1);

    scene.start_crossing(root, [264.0, 128.0, 40.0]);
    assert!(
        scene.crossings.contains_key(&root),
        "the crossing is in flight, as `start_crossing` leaves it"
    );

    // The sweep deletes the box on its own frame, with both kills.
    let _ = tick(&mut scene, None, 2);
    assert!(
        scene.objects.describe(root).is_none(),
        "the sweep deleted the box while it was crossing"
    );

    // The reply, before the viewer drains anything.
    scene.finish_crossing(root, true);
    assert!(
        !scene.crossings.contains_key(&root),
        "and the mark is cleared"
    );

    let (immediate, delayed) = take_kills(&feed, root);
    assert!(
        immediate >= 1,
        "the viewer took the immediate kill, {immediate} of them"
    );
    assert!(
        delayed >= 1,
        "the viewer took the delayed kill, {delayed} of them: the reply must not \
         erase the kill the delete queued, as the pin's drain loop reads one ahead \
         of the transit test (LLClientView.cs 5055-5061 against 5070)"
    );
}

/// The member list a batch's deletions act on comes from the group's own span
/// run, and this is the case that reddens if it comes from anywhere else: three
/// solo boxes admitted one after another, the first due and the other two
/// candidates with a minute still to run. A deletion that read one part too far
/// would hide a neighbour or retire its deadline, one that read a run too short
/// would leave the expired box's entry behind for a later pass, and the third
/// box is what a run stopping at the second group's end would skip.
///
/// Q849's FIX replaced a walk of every admitted part with the contiguous run
/// `group_spans` (`stored_scene.rs` 2553-2592) leaves for the group. The two
/// agree on the member set; what this witnesses is that the run read is the
/// group's and not its neighbour's.
#[test]
fn a_batch_of_expirations_touches_the_group_it_deletes_and_no_other() {
    let first = Uuid::from_u128(TO_ROOT);
    let second = Uuid::from_u128(TO_ROOT_NEIGHBOUR);
    let third = Uuid::from_u128(TO_ROOT_FURTHER);
    let mut scene = temp_scene(
        vec![
            solo_group(first, true),
            solo_group(second, true),
            solo_group(third, true),
        ],
        3,
    );
    let agent = Uuid::from_u128(TO_AGENT);
    let feed = arrive(&mut scene, agent);
    let ids = [first, second, third]
        .map(|uuid| scene.objects.root_of_uuid(uuid).expect("a box on the row"));
    age_box(&scene, ids[0], -1);
    fresh_box(&scene, ids[1]);
    fresh_box(&scene, ids[2]);

    let _ = tick(&mut scene, None, 2);

    assert_deleted(&scene, &feed, ids[0]);
    assert_eq!(
        scene.objects.temp_expiry_roots(),
        vec![ids[1], ids[2]],
        "the two boxes with a minute to run are still the candidates"
    );
    for id in [ids[1], ids[2]] {
        assert!(
            scene.objects.describe(id).is_some(),
            "the neighbour's box is still in the store"
        );
        assert_eq!(
            take_kills(&feed, id),
            (0, 0),
            "and no viewer was told anything about it"
        );
    }
}

/// A thousand expired solos among a hundred thousand admitted parts — the scale
/// Q849's FIX names and the many-object case the brief asks to be verified. Every
/// due group leaves and nothing else does: the filler groups carry the bit off,
/// keep their roots and their parts, and the deadline table empties, so a member
/// list read from the wrong run would hide a filler part or leave a deadline
/// behind for a later pass to walk.
///
/// What the FIX buys is the walk's cost and not this outcome, and the outcome is
/// all a test can witness without a clock. The walk each deletion used to make
/// cost expired × admitted part visits — 10^8 at this scale against the span's
/// thousand — and a budget tight enough to redden the walk would redden on a
/// loaded host instead. The two measurements, the fixed code's and the unfixed
/// walk's, are quoted in this row's report block.
///
/// No viewer arrives here, unlike every case above: `Request::Arrive` offers the
/// region's objects to the agent, and a hundred thousand of them are this test's
/// whole point rather than its setup. The kills a deletion sends are
/// `assert_deleted`'s and the replay's business.
#[test]
fn a_thousand_expirations_among_a_hundred_thousand_parts_take_their_own_groups() {
    const FILLER_GROUPS: u128 = 1_000;
    const FILLER_PARTS: u128 = 100;
    const EXPIRED: u128 = 1_000;

    let owner = Uuid::from_u128(TO_OWNER);
    let mut groups = Vec::with_capacity((FILLER_GROUPS + EXPIRED) as usize);
    let mut next = TO_FILLER;
    for _ in 0..FILLER_GROUPS {
        let parts = (0..FILLER_PARTS)
            .map(|_| {
                let part = to_part(Uuid::from_u128(next), owner);
                next += 1;
                part
            })
            .collect();
        groups.push(to_group(parts));
    }
    let filler_root = Uuid::from_u128(TO_FILLER);
    let filler_last = Uuid::from_u128(TO_FILLER + FILLER_GROUPS * FILLER_PARTS - 1);
    let expired_at = TO_FILLER + FILLER_GROUPS * FILLER_PARTS;
    let mut expired = Vec::with_capacity(EXPIRED as usize);
    for _ in 0..EXPIRED {
        expired.push(solo_group(Uuid::from_u128(next), true));
        next += 1;
    }
    let mut scene = temp_scene(groups.into_iter().chain(expired).collect(), 3);

    let mut due = Vec::with_capacity(EXPIRED as usize);
    for index in 0..EXPIRED {
        let uuid = Uuid::from_u128(expired_at + index);
        let id = scene.objects.root_of_uuid(uuid).expect("an expired box");
        age_box(&scene, id, -1);
        due.push(id);
    }
    let first_filler = scene
        .objects
        .root_of_uuid(filler_root)
        .expect("the first filler group's root");
    let last_filler = scene
        .objects
        .root_of_uuid(filler_last)
        .expect("the last filler group's root");

    let _ = tick(&mut scene, None, 2);

    for id in &due {
        assert!(
            scene.objects.describe(*id).is_none(),
            "the expired box {id} left the store"
        );
    }
    assert!(
        scene.objects.temp_expiry_roots().is_empty(),
        "the deadline table is empty once every due box has left"
    );
    for (root, id) in [("the first", first_filler), ("the last", last_filler)] {
        assert!(
            scene.objects.describe(id).is_some(),
            "{root} filler group kept its root"
        );
    }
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

/// The delink dress the review's first FIX names (Q849): a group the region
/// admitted with two parts, its child delinked through `ObjectDelink`, and the
/// child's deadline due. The pin builds a new group around the delinked part and
/// reuses the part object it already holds, copying `Rezzed` onto it and nothing
/// else of the kind (`SceneObjectGroup.cs` 4630-4632, `DelinkFromGroup` 4489
/// reached from `SceneGraph.DelinkObjects` 2071), so the part carries the
/// `m_expires` it had as a member into the group of one it becomes — and the pin's
/// pass then offers it, because `CleanTempObjects` walks `GetEntities()` and tests
/// `obj is SceneObjectGroup` before reading a root part (6015, 6022-6025).
///
/// Ferroan's candidate list is the deadline table and not the pin's entity list,
/// and a group the region admitted holds no `link_of` entry for either part until
/// the frame links them, so a filter reading the admitted structure alone keeps a
/// delinked child out of the list for the life of the region: the box survives its
/// minute with the deadline the delink handed on still standing in the table.
/// `StoredScene`'s own `a_delinked_temporary_part_is_a_candidate_of_its_own` pins
/// the filter; this one pins the sweep that reads it, which is the half a reader
/// of the review's report would have seen.
#[test]
fn a_delinked_child_of_a_startup_linkset_is_deleted_when_its_deadline_is_due() {
    // The owner arrives as the viewer: `ObjectDelink` reads the owner's modify
    // permission and a hand-built scene has no administrator, `allows_by_id`
    // pinning `is_god: false`.
    let owner = Uuid::from_u128(TO_OWNER);
    let root_uuid = Uuid::from_u128(TO_LINK_ROOT);
    let child_uuid = Uuid::from_u128(TO_LINK_CHILD);
    // A stored linkset's own link numbers: the root 1 and its first child 2, the
    // shape `link_parts` leaves (`link.rs` 513-516 over `SceneObjectGroup.cs`
    // 4404-4413 at Pin10) and the one `plan_delink` classifies on, its `< 2` test
    // at 722 telling a root from a child. A part the region admitted carries what
    // the store wrote and nothing has numbered it, so both halves are set here.
    let mut root_part = to_temp_part(root_uuid, owner);
    root_part.link_num = 1;
    let mut child_part = to_temp_part(child_uuid, owner);
    child_part.link_num = 2;
    child_part.offset = [8.0, 0.0, 0.0];
    let mut scene = temp_scene(vec![to_group(vec![root_part, child_part])], 3);
    let root = scene
        .objects
        .root_of_uuid(root_uuid)
        .expect("the linkset root");
    let child = scene
        .objects
        .group_local_ids(root)
        .expect("the linkset")
        .into_iter()
        .find(|id| *id != root)
        .expect("the child");
    let feed = arrive(&mut scene, owner);

    // Only the child is due. Before the delink it is a member and not a
    // candidate, and the root holds a deadline that has not run, so the pass
    // offers nothing.
    //
    // The root's deadline is stood here by hand and not left to admission.
    // Admission seeds every part a restore brings with the bit on as already
    // expired — the pin's `RootPart.Expires` at `DateTime.MinValue`, which
    // `CleanTempObjects` deletes at 6024 — and a restored temporary linkset
    // with nobody on it therefore leaves whole, root and child together, on
    // the pin's first pass and long before any delink. This case is about the
    // child becoming a root and being offered; the restored root's own
    // deletion is `a_restored_temporary_root_leaves_on_the_first_sweep_a_marked_
    // one_does_not` in `derez_transfer_ownership_replay.rs`. Giving the root
    // the minute `ResetExpire` writes (`SceneObjectPart.cs` 2153-2156) keeps
    // the premise below true and the two cases apart.
    age_box(&scene, root, crate::persist::TICKS_PER_MINUTE);
    age_box(&scene, child, -crate::persist::TICKS_PER_MINUTE);
    for frames in 0..9 {
        let _ = tick(&mut scene, None, frames);
    }
    assert_stayed(&scene, &feed, child);
    assert_stayed(&scene, &feed, root);
    assert!(
        scene.objects.temp_expiry_ticks(child).is_some(),
        "the pass left a member's deadline alone, which is what makes the delink \
         below hand a figure on rather than stamp a fresh minute"
    );

    // `ObjectDelink` on the child, through the inbound post the viewer's packet
    // reaches (`inbound.rs` 1497) and so through the same door the pin's
    // `HandleObjectDelink` (9642) reaches.
    apply(
        Inbound::ObjectDelink {
            agent: owner,
            local_ids: vec![child],
        },
        &mut scene,
    );
    assert_eq!(
        scene.objects.root_local(child),
        Some(child),
        "the delinked part is a runtime solo and resolves as its own root"
    );
    assert_ne!(
        scene
            .objects
            .view(child)
            .expect("the delinked part")
            .part
            .flags
            & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "the bit travels with the part into the new group"
    );
    assert!(
        scene.objects.temp_expiry_ticks(child).is_some(),
        "the delink hands the deadline on untouched"
    );

    for frames in 0..9 {
        let _ = tick(&mut scene, None, frames);
    }
    assert_deleted(&scene, &feed, child);
    assert_stayed(&scene, &feed, root);
    assert_eq!(
        scene.objects.temp_expiry_ticks(child),
        None,
        "the deadline left with the group"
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
/// deadline every surviving box carried at the instant the pass read it, the
/// storage delete the pass ran, and the kills every open viewer took, by agent,
/// kind, box and count. Three recorded figures are not compared, and the reason
/// is each rig's shape rather than the port's. `sitting` is the pin's own per-group
/// count and Ferroan holds no mirror of that list; its counterpart is the
/// outcome — a seated box staying, an unseated one leaving — which the cases
/// above assert directly. The immediate kill's `detail` is the pin allocator's
/// local id, a number Ferroan's allocator does not share; the box it names is
/// compared, as the `tag` standing beside it is. And `removed`'s second half is
/// the region the pin names the delete for — `ISimulationDataService`
/// `RemoveObject`, the oracle's proxy at `tools/temp-oracle/Program.cs` 255-266 —
/// where Ferroan's queue carries the object and nothing beside it, so the object
/// half is what is compared.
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
    /// The storage deletes the pass ran, one `"<object>|<region>"` per
    /// `RemoveObject` call, sorted by uuid as the oracle leaves them. The region
    /// half is not compared; the doc above says why.
    removed: Vec<String>,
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
        // answers the same two questions before it — the bit off the root's flags
        // and the deadline off the table, the table holding no entry for a box
        // whose bit is off — and a box the pass deletes loses its deadline with
        // it, so this is the last reading either side takes while the box is still
        // there.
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
            // The retire, and with it the one recorded figure this replay does
            // not compare. Ferroan drops the entry when a door takes the bit off
            // (`note_temporary_expiry`'s 1→0), where the pin's `RemFlag` leaves
            // the stale `m_expires` standing (`SceneObjectPart.cs` 3207-3210)
            // and only its flag gate (6022) keeps that box out of the next pass;
            // both sides answer "not a candidate", and the pin's `expired` for
            // such a box is a value no reader should act on. So the relation is
            // compared where Ferroan holds a deadline and, where it holds none,
            // the invariant is read back: no entry without the bit, so a box
            // with no deadline is a box whose bit is off. That is implied for
            // this one box by the assertion above and is still worth the line,
            // because the loop runs over every box of every case and a writer
            // that retired a bit-on part would redden here.
            match scene.objects.temp_expiry_ticks(root) {
                Some(deadline) => assert_eq!(
                    deadline <= now,
                    recorded.expired,
                    "case {name}: the deadline the pass read on {}",
                    recorded.tag
                ),
                None => assert!(
                    !recorded.temporary,
                    "case {name}: {} holds no deadline while the pass still read \
                     the bit on it",
                    recorded.tag
                ),
            }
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

        // And the storage delete the pass ran (Q849). The pin's delete reaches
        // for one service, `ISimulationDataService.RemoveObject`, and the oracle
        // records every call; Ferroan queues the root's uuid and
        // `flush_storage_deletes` hands the batch to the writer. A sweep that
        // answered in memory alone — the group gone and no row delete behind it —
        // reads as an empty list here and fails, which is the shape this comparison
        // exists for.
        let mut ferroan_removed: Vec<Uuid> = take_storage_deletes(&mut scene);
        ferroan_removed.sort_unstable();
        let mut recorded_removed: Vec<Uuid> = sweep
            .removed
            .iter()
            .map(|entry| {
                let (object, _) = entry.split_once('|').unwrap_or((entry, ""));
                Uuid::parse_str(object).unwrap_or_else(|err| {
                    panic!(
                        "case {name}: the recording's removed entry {entry} carries no uuid: {err}"
                    )
                })
            })
            .collect();
        recorded_removed.sort_unstable();
        assert_eq!(
            ferroan_removed, recorded_removed,
            "case {name}: the storage deletes the pass ran"
        );

        // And the kills, one drain per viewer per pass so a pass's own sends are
        // the ones compared, and each viewer's exact count beside the box (Q849):
        // reducing a count to presence let a pass send two immediate kills to one
        // viewer for one box and still match a recording holding one. The pin's
        // immediate kill names the root part's local id in `detail`; that number
        // is the pin allocator's and is not compared, the box it names being the
        // `tag` beside it.
        let mut ferroan_kills: Vec<(String, String, String, usize)> = Vec::new();
        for (agent, feed) in &feeds {
            for (tag, immediate, delayed) in take_kills_by_box(feed, &roots) {
                if immediate > 0 {
                    ferroan_kills.push((
                        agent.clone(),
                        "immediate".to_owned(),
                        tag.clone(),
                        immediate,
                    ));
                }
                if delayed > 0 {
                    ferroan_kills.push((agent.clone(), "delayed".to_owned(), tag, delayed));
                }
            }
        }
        ferroan_kills.sort();
        let mut recorded_kills: Vec<(String, String, String, usize)> = Vec::new();
        for kill in &sweep.kills {
            match recorded_kills.iter_mut().find(|(agent, kind, tag, _)| {
                *agent == kill.agent && *kind == kill.kind && *tag == kill.tag
            }) {
                Some((_, _, _, count)) => *count += 1,
                None => recorded_kills.push((
                    kill.agent.clone(),
                    kill.kind.clone(),
                    kill.tag.clone(),
                    1,
                )),
            }
        }
        recorded_kills.sort();
        assert_eq!(
            recorded_kills, ferroan_kills,
            "case {name}: the kills the pass sent, by agent, kind, box and count"
        );
    }
}

/// The storage deletes the pass queued, by object uuid, every message off the
/// writer's hold drained. The drain is one per pass and not one per box, for the
/// reason [`take_kills_by_box`] gives: a message holds the whole batch, and
/// leaving it on the channel would attribute the next pass's delete to this one.
/// A land write rides the same channel and this scene queues none — the replay
/// edits no parcel — so nothing is dropped by taking the batch alone.
fn take_storage_deletes(scene: &mut Scene) -> Vec<Uuid> {
    let mut out = Vec::new();
    loop {
        let Some(message) = take_queued(scene) else {
            return out;
        };
        out.extend(message.batch.delete);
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
