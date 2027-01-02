// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571h (P2.13f1) — the inventory detach's frame half: the three exits that
//! hand a save over and the one that hands none, and the snapshot each save
//! carries.
//!
//! The pin's bodies are
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` — `DeRezAttachments` (546–574),
//! `DeleteAttachmentsFromScene` (576–592), `DetachSingleAttachmentToInv`
//! (916–977), `UpdateDetachedObject` (1242–1277) and the two client-event
//! handlers `Client_OnObjectDetach` (1505–1516) and
//! `Client_OnDetachAttachmentIntoInv` (1518–1534) — reached from packets 113 and
//! 397 and from `Scene.RemoveClient`'s 4083 and `ScenePresence.HasMovedAway`'s
//! 7590 and 7626. `UpdateKnownItem`'s own half is the region's worker
//! (`crates/ferroan-region/src/attachment_save.rs`), which these tests stop at
//! the queue door: what they pin is which exit posts, what it posts, and that
//! the group has left the scene and the wearer's list by the time it does.
//!
//! The posts run through the frame's own inbound apply, which is what the
//! circuit's arms reach through `SceneCall::ObjectDetach` and
//! `SceneCall::DetachAttachmentIntoInv`, and the two presence exits through the
//! frame's own doors, as Q571d's detach tests do for packet 114.

use super::*;
use crate::terse::{ViewerFeed, ViewerUpdate};

/// This item's own uuid block, so an id that leaked from one case into another
/// could not be the same id twice.
fn fixture(n: u128) -> Uuid {
    Uuid::from_u128(0x5710_0000_0000_4000_8000_0000_0000_0000 | n)
}

/// The wearer.
fn agent_of_scene() -> Uuid {
    fixture(1)
}

/// The worn item's id, the group's `FromItemID` and the job's item.
fn worn_item() -> Uuid {
    fixture(2)
}

/// An item no worn group carries, which packet 397 must not match.
fn stranger_item() -> Uuid {
    fixture(3)
}

/// The asset the appearance record carries for the worn item.
fn worn_asset() -> Uuid {
    Uuid::from_u128(0x9999_9999_9999_4333_8444_5555_5555_5555)
}

/// The worn group's script item, the id a `llTakeControls` from it would key
/// `Scene::control_records` by. Q478 posts the `attach` event to a script on a
/// seated group, so a worn attachment's script runs here as anywhere else and
/// can hold a record.
fn scripted_item() -> Uuid {
    fixture(4)
}

/// The point the fixture wears: the pin's own harness point,
/// `AttachmentPoint.Chest` (1), as `AttachmentCameraTests.cs` 66 wears it.
const WORN_POINT: u8 = 1;

/// A point inside `HasPrivateAttachmentPoint`'s inclusive range
/// (`SceneObjectGroup.cs` 467–474), as Q571c's attach case wears it: the one
/// point 3039–3041 withholds a kill for.
const PRIVATE_HUD_POINT: u8 = 31;

/// A second viewer, for the cases 3039–3041's skip and 7621's list turn on.
fn witness() -> Uuid {
    fixture(9)
}

/// The root's attached position, which 1269 copies onto every part's group
/// position. Set to something no default carries so the copy is observable.
const ATTACHED_POS: [f32; 3] = [3.0, 4.0, 5.0];

/// The wearer's local id in the root's parent word, which 1262 zeroes. Set to
/// something no default carries so the zeroing is observable.
const WORN_PARENT: u32 = 77;

/// The module's resolved section, as Q571b's and Q571d's scenes install it.
fn module_config() -> crate::attachments::AttachmentsModuleConfig {
    crate::attachments::AttachmentsModuleConfig {
        enabled: true,
        wear_replaces_all: true,
    }
}

/// A two-prim box attachment whose root carries the worn item's id, the
/// wearer's local id in its parent word and a non-zero attached position, so
/// both of the un-attach writes the snapshot carries are observable.
fn fixture_group() -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5555);
    root.name = "Box".to_owned();
    root.parent_id = WORN_PARENT;
    root.attached_pos = ATTACHED_POS;
    root.shape.pcode = 9;
    root.shape.scale = [1.0, 1.0, 1.0];
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x2222_2222_3333_4444_8555_6666_6666_6666);
    child.name = String::new();
    child.parent_id = 1;
    child.shape.pcode = 9;
    child.shape.scale = [1.0, 1.0, 1.0];
    crate::ObjectGroup {
        from_item_id: worn_item(),
        rez_parameter: None,
        parts: vec![root, child],
    }
}

/// [`fixture_group`] with the root holding [`scripted_item`] as an
/// `AssetType.LSLText` row, the same row `controls_state.rs`'s `ctrl_part`
/// gives. The asset type is the substance: `StoredScene::script_item_ids`
/// admits only that row, so without it the group carries no script item, a
/// retirement at its doors reads an empty list and the case proves nothing.
fn scripted_group() -> crate::ObjectGroup {
    let mut group = fixture_group();
    let mut script = crate::xml::blank_item(1);
    script.item_id = scripted_item();
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    group.parts[0].items.push(script);
    group
}

/// The record one `llTakeControls` from [`scripted_item`] would have written —
/// the three words `register_taken_controls` stores beside the registration, as
/// Q799's controls cases read them back.
fn scripted_record() -> crate::frame::scene_state::ControlTake {
    crate::frame::scene_state::ControlTake {
        controls: 1,
        accept: 1,
        pass_on: 0,
    }
}

/// A cull setting with the viewer cache off, as Q571b's and Q571d's are.
fn save_interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// The save scene's four outputs: the scene, the wearer, the wearer's feed and
/// the save channel's end.
type SaveScene = (
    Scene,
    Uuid,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<crate::attachment_save::AttachmentSave>,
);

/// The save scene with the group worn at [`WORN_POINT`].
fn save_scene(group: crate::ObjectGroup) -> SaveScene {
    save_scene_at(group, WORN_POINT)
}

/// The save scene: the given group admitted over land the wearer holds, one
/// viewer seated, the attachments module installed and the group worn at
/// `point` with the appearance record the login replay would have left.
/// The save channel is handed out so a case can read the job the exit posts,
/// and the feed is drained so a case reads only what its own exit wrote.
fn save_scene_at(group: crate::ObjectGroup, point: u8) -> SaveScene {
    let mut scene = object_scene(vec![group], save_interest());
    let agent = agent_of_scene();
    // The wearer owns the land under their own pose, as Q571d's seat does.
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(agent, 0)));
    let (save_tx, save_rx) = attachment_save_channel();
    scene.attachment_save_tx = Some(save_tx);
    let feed = seat_viewer(&mut scene, agent);
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config: module_config(),
            inventory_access: true,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();
    scene
        .add_attachment(agent, 1, point)
        .expect("the group seated");
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .appearance_attachments
        .set_attachment(point as i32, worn_item(), worn_asset());
    drain(&feed);
    (scene, agent, feed, save_rx)
}

/// Seat one viewer presence and return its feed, as Q571d's detach seat does.
fn seat_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
    let feed = Arc::new(ViewerFeed::with_objects(
        scene.board.clone(),
        Arc::clone(&scene.objects),
    ));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(true)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: "Worn".to_owned(),
            last_name: "Attachment".to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    let (reply, done) = pending();
    assert!(answer(
        Request::Attach { agent, link, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();
    feed
}

/// The packet-113 post, the way the circuit's arm reaches it.
fn detach_post(scene: &mut Scene, agent: Uuid, local_id: u32) {
    apply(Inbound::ObjectDetach { agent, local_id }, scene);
}

/// The packet-397 post, the way the circuit's arm reaches it.
fn detach_into_inv_post(scene: &mut Scene, agent: Uuid, item: Uuid) {
    apply(Inbound::DetachAttachmentIntoInv { agent, item }, scene);
}

/// Drain one feed so a case reads only what its own call wrote, as Q571c's
/// attach cases do.
fn drain(feed: &ViewerFeed) {
    let _ = feed.take_avatar_packets(usize::MAX);
    while feed.take_update().is_some() {}
}

/// What one feed holds after an exit: the local ids of the immediate
/// `AvatarPacket::Kill` packets, then those of the delayed
/// `PrimUpdateFlags.Kill` the same call queued. The two are read apart because
/// the pin sends them from two different places — 3044's `SendKillObject` and
/// 3046's `SendEntityUpdate` — and 7641's `SendKillTo` sends the first alone.
fn kills_of(feed: &ViewerFeed) -> (Vec<u32>, Vec<u32>) {
    let immediate = feed
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Kill(ids) => Some(ids),
            _ => None,
        })
        .flatten()
        .collect();
    let mut delayed = Vec::new();
    let mut other = 0;
    while let Some(update) = feed.take_update() {
        match update {
            ViewerUpdate::Kill { local_id } => delayed.push(local_id),
            _ => other += 1,
        }
    }
    assert_eq!(
        other, 0,
        "an update rode the queue that is not the delayed kill"
    );
    (immediate, delayed)
}

/// What the scene says about the worn root after an exit: gone from the scene,
/// off the attachment registry, out of the wearer's list and out of the
/// appearance record.
fn assert_gone(scene: &Scene, agent: Uuid) {
    assert!(
        scene.objects.view(1).is_none(),
        "the group has left the scene (DeleteSceneObject, 1257)"
    );
    assert!(
        !scene.objects.is_attachment(1),
        "the attachment registry has retired it (1263)"
    );
    assert_eq!(
        scene.attachments_count(agent),
        0,
        "the presence's list is clear (572, 591, 974)"
    );
    let worn = scene
        .presences
        .get(&agent)
        .expect("the presence")
        .appearance_attachments
        .get_attachments();
    assert!(worn.is_empty(), "the appearance record is clear (970)");
}

/// The one job the exit posted, and that it is the only one.
fn one_job(
    save_rx: &mut tokio::sync::mpsc::Receiver<crate::attachment_save::AttachmentSave>,
) -> crate::attachment_save::AttachmentSave {
    let job = save_rx
        .try_recv()
        .expect("the exit posted exactly one save job");
    assert!(
        save_rx.try_recv().is_err(),
        "one exit posts one job per worn group, and one is worn here"
    );
    job
}

/// The snapshot the pin serializes at 1067, after `DeleteSceneObject` (1257)
/// and the three field writes (1261–1263): the root's parent word back to 0 and
/// every part's group position at the root's attached position (1269).
fn assert_unattached(group: &crate::ObjectGroup) {
    assert_eq!(
        group.parts[0].parent_id, 0,
        "1262's `SetParentLocalId(0)` landed on the snapshot"
    );
    for (index, part) in group.parts.iter().enumerate() {
        assert_eq!(
            part.group_position, ATTACHED_POS,
            "1269's `GroupPosition = RootPart.AttachedPos` landed on part {index}"
        );
    }
}

/// `DetachSingleAttachmentToInv` (916–977) through packet 113: the worn group
/// leaves the scene, the wearer's list and the appearance record, one save job
/// goes to the region carrying the item the group came from and the snapshot the
/// pin would have serialized, and 1257's delete tells the wearer the root left —
/// immediately and delayed, which is the pair a worn attachment's only kill is.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 916–977 and 1242–1277, `SceneObjectGroup.cs` 3034–3047 and
/// `LLClientView.cs` 9424–9435 for the post's shape.
#[test]
fn a_packet_113_detach_saves_the_worn_group_and_leaves_the_scene() {
    let (mut scene, agent, feed, mut save_rx) = save_scene(fixture_group());
    detach_post(&mut scene, agent, 1);

    let job = one_job(&mut save_rx);
    assert_eq!(job.agent, agent, "the wearer the post named");
    assert_eq!(job.item, worn_item(), "the group's `FromItemID`");
    assert_eq!(job.group.parts.len(), 2, "the whole group rides the job");
    assert_unattached(&job.group);
    assert_gone(&scene, agent);
    assert_eq!(
        kills_of(&feed),
        (vec![1], vec![1]),
        "3044's immediate kill of the root and 3046's delayed one, on the viewer that held it"
    );
}

/// The same exit through a linkset member's local id: 1513's
/// `GetGroupByPrim` resolves the member to its root, so the post names the root
/// and the save carries both parts.
#[test]
fn a_packet_113_detach_of_a_child_resolves_to_the_root() {
    let (mut scene, agent, _feed, mut save_rx) = save_scene(fixture_group());
    detach_post(&mut scene, agent, 2);

    let job = one_job(&mut save_rx);
    assert_eq!(
        job.group.parts[0].uuid,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5555),
        "the post named the child and the snapshot carries the root"
    );
    assert_eq!(job.item, worn_item());
    assert_eq!(job.group.parts.len(), 2, "the root and its child");
    assert_gone(&scene, agent);
}

/// `DetachSingleAttachmentToInv` through packet 397: 1525–1532 walk the
/// presence's worn groups and detach the FIRST whose `FromItemID` equals the
/// packet's and is not zero, then return. An item no worn group carries matches
/// nothing and posts nothing, which is the nil test at 1528's other side.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 1518–1534 — and `LLClientView.cs` 9402–9412 for the post's shape.
#[test]
fn a_packet_397_detach_saves_the_group_the_item_names() {
    let (mut scene, agent, _feed, mut save_rx) = save_scene(fixture_group());
    detach_into_inv_post(&mut scene, agent, stranger_item());
    assert!(
        save_rx.try_recv().is_err(),
        "an item no worn group carries matches nothing (1528)"
    );

    detach_into_inv_post(&mut scene, agent, worn_item());
    let job = one_job(&mut save_rx);
    assert_eq!(job.agent, agent);
    assert_eq!(job.item, worn_item(), "the item the packet named");
    assert_unattached(&job.group);
    assert_gone(&scene, agent);
}

/// A temp attachment — a group with no item id — leaves the appearance and the
/// presence, and the scene object is deleted, and **nothing is written**: "If
/// this didn't come from inventory, it also shouldn't go there on detach. It's
/// likely a temp attachment." (930–931). 1045's guard in `UpdateKnownItem` is
/// the same refusal read from the other side. 945's delete still broadcasts:
/// the refusal is of the write, not of the kill.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 932–950 and 1045–1049, over `SceneObjectGroup.cs` 3034–3047.
#[test]
fn a_temp_attachment_detaches_and_writes_nothing() {
    let mut group = fixture_group();
    group.from_item_id = Uuid::nil();
    let (mut scene, agent, feed, mut save_rx) = save_scene(group);

    detach_post(&mut scene, agent, 1);

    assert!(
        save_rx.try_recv().is_err(),
        "a temp attachment stores no asset and writes no item (932–950)"
    );
    assert!(
        scene.objects.view(1).is_none(),
        "the scene object is still deleted (945)"
    );
    assert_eq!(scene.attachments_count(agent), 0, "the presence lift (942)");
    assert_eq!(
        kills_of(&feed),
        (vec![1], vec![1]),
        "945's `DeleteSceneObject(so, false, false)` broadcasts what 932–950 declines to write"
    );
}

/// Q799's review FIX on the inventory detach's door: the group's scripts'
/// `Control` records end with it. The pin ends them by ending the instance the
/// record is a word of — 1257's delete stops the instances and 1275's
/// `RemoveScriptInstances(true)` removes them — and Ferroan holds no instance on
/// this path (Q450), but `Scene::control_records` holds the record per item
/// rather than on the instance, so the end has to be its own here exactly as it
/// is at the object doors.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 1257 and 1274–1276 — over `Scene.cs` 2938–2939 and the record's own write at
/// `LSLSystemAPI.cs` 3439–3440.
#[test]
fn a_detached_attachment_retires_the_record_of_its_scripts() {
    let (mut scene, agent, _feed, mut save_rx) = save_scene(scripted_group());
    scene
        .control_records
        .insert(scripted_item(), scripted_record());

    detach_post(&mut scene, agent, 1);

    let job = one_job(&mut save_rx);
    assert_eq!(
        job.item,
        worn_item(),
        "the exit is 1257's, the one 1275's removal follows"
    );
    assert!(
        scene.objects.view(1).is_none(),
        "the group left the scene (1257)"
    );
    assert!(
        !scene.control_records.contains_key(&scripted_item()),
        "1275's `RemoveScriptInstances(true)` ends the instance the record is a word of"
    );
}

/// The same end at the temp attachment's door, which reaches it by a different
/// route: 945's delete passes `removeScripts: false`, so the pin stops the
/// instances there and 946 removes them itself. The exit is the one 932–950
/// declines to write, which is what tells the two cases apart.
#[test]
fn a_temp_attachment_detach_retires_the_record_of_its_scripts() {
    let mut group = scripted_group();
    group.from_item_id = Uuid::nil();
    let (mut scene, agent, _feed, mut save_rx) = save_scene(group);
    scene
        .control_records
        .insert(scripted_item(), scripted_record());

    detach_post(&mut scene, agent, 1);

    assert!(
        save_rx.try_recv().is_err(),
        "932–950 declines to write a temp attachment"
    );
    assert!(
        scene.objects.view(1).is_none(),
        "the scene object is still deleted (945)"
    );
    assert!(
        !scene.control_records.contains_key(&scripted_item()),
        "946's `RemoveScriptInstances(true)` ends the instance the record is a word of"
    );
}

/// `DeRezAttachments` (546–574) through `Request::Remove`, which is what
/// `Scene.RemoveClient` raises at 4083 for every agent that is not a child:
/// every worn group is saved and the list is cleared once, past the loop,
/// because 572 sits outside its `foreach`. Each group's delete also broadcasts,
/// which is why 4085–4091 kills the avatar alone afterwards.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 546–574, `SceneObjectGroup.cs` 3034–3047 and `Scene.cs` 4081–4091.
#[test]
fn a_logout_derez_saves_the_worn_group_and_clears_the_list() {
    let (mut scene, agent, feed, mut save_rx) = save_scene(fixture_group());

    let (reply, done) = pending();
    assert!(answer(
        Request::Remove {
            agent,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();

    let job = one_job(&mut save_rx);
    assert_eq!(job.agent, agent);
    assert_eq!(job.item, worn_item());
    assert_unattached(&job.group);
    assert_eq!(scene.attachments_count(agent), 0, "572's clear");
    assert!(scene.objects.view(1).is_none(), "1257's delete");
    assert_eq!(
        kills_of(&feed),
        (vec![1], vec![1]),
        "1257's delete broadcast, which is why 4085–4091 then kills the avatar alone"
    );
}

/// 3039–3041's skip, read at the moment 1257's delete runs: the group is still
/// an attachment, so a private HUD is killed for its wearer and withheld from
/// every other viewer. The pair below tells the skip apart from the exit, which
/// is the behavior 3041 names — the same delete at a body point reaches both.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` —
/// `SceneObjectGroup.cs` 3034–3047 and 467–474, over
/// `AttachmentsModule.cs` 916–977.
#[test]
fn a_private_hud_derez_is_killed_for_the_wearer_alone() {
    let (mut scene, agent, feed, _save) = save_scene_at(fixture_group(), PRIVATE_HUD_POINT);
    let witness = witness();
    let witness_feed = seat_viewer(&mut scene, witness);
    drain(&witness_feed);

    detach_post(&mut scene, agent, 1);

    assert_eq!(kills_of(&feed), (vec![1], vec![1]), "3040's wearer");
    assert_eq!(
        kills_of(&witness_feed),
        (Vec::new(), Vec::new()),
        "3041 withholds another viewer's private HUD, and 4905 withholds its queued half too"
    );
}

/// The same exit at `AttachmentPoint.Chest`: not a HUD point, so 3041's third
/// conjunct fails and every open viewer is told. Without this the case above
/// would pass on a delete that killed no one.
#[test]
fn a_body_point_derez_is_killed_for_every_viewer() {
    let (mut scene, agent, feed, _save) = save_scene_at(fixture_group(), WORN_POINT);
    let witness = witness();
    let witness_feed = seat_viewer(&mut scene, witness);
    drain(&witness_feed);

    detach_post(&mut scene, agent, 1);

    assert_eq!(kills_of(&feed), (vec![1], vec![1]), "the wearer");
    assert_eq!(
        kills_of(&witness_feed),
        (vec![1], vec![1]),
        "3041 does not skip a body point"
    );
}

/// `DeleteAttachmentsFromScene` (576–592) through the far arm of
/// `ScenePresence.HasMovedAway` (`ScenePresence.cs` 7626): every attachment
/// leaves the scene and **nothing is written to the inventory** — 586–589's
/// loop deletes and 591 clears, with no `UpdateDetachedObject` between them.
/// The near arm (7590) raises the same call before the parcel-hide return, so
/// both arms post nothing and this is the one exit of the three that does not.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 576–592 and `ScenePresence.cs` 7588–7594 and 7616–7627.
#[test]
fn a_moved_away_delete_writes_nothing_and_clears_the_list() {
    let (mut scene, agent, _feed, mut save_rx) = save_scene(fixture_group());

    scene.moved_away(
        agent,
        &MovedAway {
            near: false,
            known_by: Vec::new(),
        },
    );

    assert!(
        save_rx.try_recv().is_err(),
        "the moved-away delete writes no item and stores no asset (586–591)"
    );
    assert_eq!(scene.attachments_count(agent), 0, "591's clear");
    assert!(scene.objects.view(1).is_none(), "588's delete");
}

/// `HasMovedAway(false)`'s kill loops, 7616–7624: 7621's `SendKillTo(p)` names
/// every root the leaver wears, in list order, then the leaver's own, in one
/// immediate kill, and only then does 7626's silent delete remove them. That
/// list is the only kill those prims get — a worn attachment has no stored row
/// for the interest path to emit a removal from — so a far arm naming the leaver
/// alone left every viewer holding prims the scene no longer had.
///
/// 7623's return kill is the other root alone: those prims stay in the scene and
/// this call does not remove them, which is the gap `kill_hidden` records.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `ScenePresence.cs`
/// 7607–7627 and 7632–7641.
#[test]
fn a_far_hop_kills_the_worn_roots_before_it_deletes_them() {
    let (mut scene, agent, feed, mut save_rx) = save_scene(fixture_group());
    let witness = witness();
    let witness_feed = seat_viewer(&mut scene, witness);
    let leaver_local = scene
        .viewers
        .get(&agent)
        .expect("the leaver's viewer")
        .local_id;
    let witness_local = scene
        .viewers
        .get(&witness)
        .expect("the witness's viewer")
        .local_id;
    drain(&feed);
    drain(&witness_feed);

    scene.moved_away(
        agent,
        &MovedAway {
            near: false,
            known_by: Vec::new(),
        },
    );

    assert!(
        save_rx.try_recv().is_err(),
        "7626's delete writes nothing (586–591)"
    );
    assert_eq!(scene.attachments_count(agent), 0, "591's clear");
    assert!(scene.objects.view(1).is_none(), "588's delete");
    // 7621's list, then the frame's own second kill of the leaver on a root the
    // destination holds no child for, `known_by` being empty.
    assert_eq!(
        kills_of(&witness_feed),
        (vec![1, leaver_local, leaver_local], Vec::new()),
        "the worn root ahead of the leaver, and `SendKillTo` sends no delayed half (7641)"
    );
    assert_eq!(
        kills_of(&feed),
        (vec![witness_local], Vec::new()),
        "7623's return kill names the other root alone"
    );
}

/// `HasMovedAway(true)`'s near arm, 7588–7606, in the pin's order: 7590's delete
/// runs first, and 7603's `p.SendKillTo(this)` builds its list from the witness
/// presence's `m_attachments` and then its own local id, so 7590's
/// `ClearAttachments` (6002–6008) on the leaver does not empty it. The witness
/// wears nothing here, which is what leaves the pin's list a local id alone.
/// Ferroan keeps that order and does not add the leaver's worn roots to it. The
/// case reads the list rather than only the delete, so that symmetrising the two
/// arms is red.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `ScenePresence.cs`
/// 7588–7606, 5999–6008 and 7632–7641.
#[test]
fn a_near_hop_names_no_attachment_root_on_the_kill() {
    let (mut scene, agent, feed, mut save_rx) = save_scene(fixture_group());
    let witness = witness();
    let witness_feed = seat_viewer(&mut scene, witness);
    let leaver_local = scene
        .viewers
        .get(&agent)
        .expect("the leaver's viewer")
        .local_id;
    let witness_local = scene
        .viewers
        .get(&witness)
        .expect("the witness's viewer")
        .local_id;
    // 7592–7601's gate: both presences on the one parcel the leaver hides from.
    let ward = scene
        .parcels
        .as_ref()
        .expect("the parcel map")
        .parcels()
        .first()
        .expect("the covered parcel")
        .id;
    for seated in [&agent, &witness] {
        let avatar = scene.presences.get_mut(seated).expect("the presence");
        avatar.parcel = Some(ward);
        avatar.parcel_hide = true;
    }
    drain(&feed);
    drain(&witness_feed);

    scene.moved_away(
        agent,
        &MovedAway {
            near: true,
            known_by: Vec::new(),
        },
    );

    assert!(save_rx.try_recv().is_err(), "7590 writes nothing");
    assert!(scene.objects.view(1).is_none(), "7590's delete");
    // 7603's `p.SendKillTo(this)`, through `kill_hidden`: the other root alone.
    // Root 1 is not on it because the witness wears no attachment here, not
    // because 7590 emptied anything this list reads.
    assert_eq!(
        kills_of(&feed),
        (vec![witness_local], Vec::new()),
        "the near arm's list carries no attachment root"
    );
    // The parcel loop's own second kill of the leaver, which the pin has no
    // counterpart for and which names no attachment either.
    assert_eq!(
        kills_of(&witness_feed),
        (vec![leaver_local], Vec::new()),
        "the frame's own kill of the leaver on a root it does not know"
    );
}

/// 1250's first conjunct: an NPC's logout derez leaves the scene and clears the
/// list and writes **nothing**. The pin's NPC branch (562–566) differs from the
/// user's (567–571) only in the scripted state it passes, and Ferroan captures
/// no scripted state at all, so one loop serves both — and `saveChanged`'s
/// first conjunct then excludes the NPC from the write, which is what makes
/// 1051's `sp.IsNPC` guard inside `UpdateKnownItem` unreachable rather than
/// merely untested.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 562–571 and 1250–1251, recorded in
/// [docs/found/Q571h.md](../../../../../docs/found/Q571h.md).
#[test]
fn an_npc_logout_derez_leaves_the_scene_and_writes_nothing() {
    let (mut scene, agent, _feed, mut save_rx) = save_scene(fixture_group());
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .presence = crate::npc::PresenceType::Npc;

    let (reply, done) = pending();
    assert!(answer(
        Request::Remove {
            agent,
            owner: None,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let _ = done.blocking_wait().unwrap();

    assert!(
        save_rx.try_recv().is_err(),
        "1250 excludes an NPC from `saveChanged`, so 1271 never runs"
    );
    assert_eq!(scene.attachments_count(agent), 0, "572's clear");
    assert!(scene.objects.view(1).is_none(), "1257's delete");
}

/// The save queue's own bound, which no case above reaches: the job past
/// `ATTACHMENT_SAVE_JOBS` is dropped and reported under
/// `region.attachment-save-jobs`, and the exit still completes. The pin has no
/// queue to fill — `UpdateDetachedObject` runs `UpdateKnownItem` synchronously
/// (1271) — so what this pins is Ferroan's bound over a depth that is outside
/// input: one logout posts one job per worn attachment, up to
/// `crate::attachments::MAX_AGENT_ATTACHMENTS` per presence.
///
/// The queue is filled through the scene's own sender and not through
/// `post_attachment_save`, which stays private to the module that calls it;
/// widening it for a test would put the bound's own write on the crate's
/// surface. That is `the_inventory_delete_reports_every_way_it_can_be_dropped`'s
/// shape in `frame/tests/detach.rs`, and the counter is the witness there for
/// the same reason it is here: the 60-second rate limit suppresses a second
/// line for one id, so the counter does not depend on this test being the first
/// to report this id in the process.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `AttachmentsModule.cs`
/// 1271, the synchronous call this queue replaces — and
/// `docs/limits/region.attachment-save-jobs.md`, which names the two exits that
/// fill the queue and the one that does not.
#[test]
fn a_job_past_the_save_queue_bound_is_dropped_and_reported() {
    let (mut scene, agent, _feed, save_rx) = save_scene(fixture_group());
    // Nothing reads the queue back, so the bound's worth of slots stays full.
    let sender = scene.attachment_save_tx.clone().expect("the save channel");
    for _ in 0..crate::attachment_save::ATTACHMENT_SAVE_JOBS {
        sender
            .try_send(crate::attachment_save::AttachmentSave {
                agent,
                item: worn_item(),
                group: fixture_group(),
            })
            .expect("the queue has room at the bound");
    }

    let before = attachment_save_drop_hits();
    let lines = capture_save_logs(|| detach_post(&mut scene, agent, 1));
    assert_eq!(
        attachment_save_drop_hits(),
        before + 1,
        "the bound's own drop reports exactly once through ferroan-diag: {lines}"
    );
    assert!(
        lines.contains(&format!(
            "limit region.attachment-save-jobs hard drop configured={} observed={}",
            crate::attachment_save::ATTACHMENT_SAVE_JOBS,
            crate::attachment_save::ATTACHMENT_SAVE_JOBS + 1
        )),
        "the readout names the id, the kind, the action, the bound and the job \
         past it: {lines}"
    );
    assert!(
        lines.contains("route=attachment-save-jobs"),
        "the readout names its route: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the readout names the agent whose save was lost: {lines}"
    );
    assert_eq!(
        save_rx.len(),
        crate::attachment_save::ATTACHMENT_SAVE_JOBS,
        "the bound holds: the job past it was dropped, not queued"
    );
    // The exit completed anyway: the group left the scene, the registry, the
    // wearer's list and the appearance record, so what the dropped job leaves
    // behind is the item's asset, permissions and name as they were before the
    // attachment was last worn, and not a lost object or a doubled one.
    assert_gone(&scene, agent);
}

/// This limit's drop counter out of `ferroan_diag::metrics()`. The counter
/// increments on every hit, including the ones the 60-second rate limit
/// suppresses the line for, so it is the witness that does not depend on this
/// test being the first to report the id in the process.
fn attachment_save_drop_hits() -> u64 {
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "ferroan_limit_hits_total{limit=\"region.attachment-save-jobs\",action=\"drop\"} ",
            )
            .and_then(|count| count.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// Runs `body` under a subscriber collecting every line, the capture
/// `frame/tests/detach.rs` carries for the ground detach's own queue.
fn capture_save_logs(body: impl FnOnce()) -> String {
    use std::io::Write;
    use std::sync::Mutex;

    #[derive(Clone)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl Write for Lines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Lines {
        type Writer = Lines;

        fn make_writer(&'a self) -> Lines {
            self.clone()
        }
    }

    let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(Lines(Arc::clone(&lines)))
        .finish();
    ferroan_testkit::log_capture::with_default(subscriber, body);
    String::from_utf8(
        lines
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone(),
    )
    .expect("the captured lines are utf-8")
}

// --- the exit round's fixture replay ---------------------------------------

/// The six cases `tools/attachments-oracle` records over a real pinned scene
/// for this row's three exits: the logout derez at a body point and at a
/// private HUD point, the inventory detach on a worn group and on a temp one,
/// and the near and far arms of a hop.
const EXIT_CASES: [&str; 6] = [
    "logout-body-point",
    "logout-private-hud",
    "detach-inventory-body-point",
    "detach-inventory-temp",
    "moved-away-far",
    "moved-away-near-hidden",
];

/// The header keys, which name the recording, its pin and its harness rather
/// than answer from it.
const EXIT_HEADER_KEYS: [&str; 6] = ["pin", "openmetaverse", "env", "source", "sender", "harness"];

/// The keys that set the scenario up. This side reads the scenario off them
/// rather than off literals, so comparing them would set the fixture against
/// itself; the coverage assertion below still reddens on a key the fixture
/// carries that neither this list nor [`EXIT_COMPARED`] accounts for.
const EXIT_INPUTS: [&str; 9] = [
    "wear",
    "call",
    "point",
    "hide",
    "enabled",
    "attached",
    "group",
    "prim-count",
    "witnesses",
];

/// The keys this replay does not compare, each with the reason.
const EXIT_SKIPPED: [(&str, &str); 13] = [
    (
        "threw",
        "the rig catches a throw so a leg that dies is recorded rather than ending \
         the run; Ferroan's four doors answer nothing and `answer` asserts on its own",
    ),
    (
        "after is-deleted",
        "the pin's own flag on a group 1276 disposes, and `after group-gone` reads \
         the same fact through the scene's lookup, which is the only read a viewer \
         reaches",
    ),
    (
        "after attached-avatar",
        "Ferroan's group side carries no `AttachedAvatar` (Q571a records the same \
         departure for the ground detach's 868); the wearer the pin names is the \
         `agent` argument `kill_derezed_group` takes, which the literal tests assert",
    ),
    (
        "after group-changed",
        "the change mark has no read on the frame's test surface; the door's write \
         is covered in `stored_scene.rs`",
    ),
    (
        "parcel-match",
        "the harness copies the wearer's parcel onto the second presence to reach \
         7601, so the line reports that copy and not a scene state; Ferroan's near \
         gate is `parcel` and `parcel_hide`, which the literal test sets",
    ),
    (
        "after save-queue",
        "the line reads `AvatarFactoryModule.m_savequeue` (267 and 1421), the \
         appearance-save queue Q571d's detach replay compares; this row's own door \
         is the attachment save channel, read below as the three write counts",
    ),
    (
        "get-item-entry",
        "1058's read is answered by the inventory service the region's worker holds, \
         not by the frame; `crates/ferroan-region/src/attachment_save.rs` runs the \
         worker and reads the answer",
    ),
    (
        "asset-store-entry",
        "1093's store is the worker's, and its xml names every part by a local id the \
         scene allocated at random, so the frame side has no copy of it to compare",
    ),
    (
        "update-item-entry",
        "1103's write is the worker's, and its seven fold words depend on the part \
         masks the two rigs seed differently; the fold is compared against the pin's \
         line numbers in the region crate's own tests",
    ),
    (
        "wearer inventory-updates",
        "1106's create-update is the reply the worker sends once the write is \
         admitted, and the frame posts no packet of its own here",
    ),
    (
        "wearer inventory-update-entry",
        "as above: the reply's fields are the region crate's, not the frame's",
    ),
    (
        "other inventory-updates",
        "as above, on the second presence, whose client 1106 never names",
    ),
    (
        "other inventory-update-entry",
        "as above, on the second presence",
    ),
];

/// The keys this replay compares against the frame's own answer.
const EXIT_COMPARED: [&str; 16] = [
    "after is-attachment",
    "after group-gone",
    "after attachment-count",
    "after appearance",
    "after appearance-entry",
    "wearer kills",
    "wearer kill-entry",
    "wearer entity-updates",
    "wearer entity-update-entry",
    "other kills",
    "other kill-entry",
    "other entity-updates",
    "other entity-update-entry",
    "get-item",
    "asset-store",
    "update-item",
];

/// Whether the fixture carries `key` and this replay has no answer for it.
fn exit_skipped(key: &str) -> bool {
    key.starts_with("before ")
        || EXIT_INPUTS.contains(&key)
        || EXIT_SKIPPED.iter().any(|(name, _)| *name == key)
}

/// A local id told apart by role, for the reason the oracle's header gives: the
/// scene seeds its allocation counter from a random value, so no id in the
/// fixture is a value this side could reproduce.
fn exit_role(id: u32, root: u32, leaver: u32, witness: u32) -> &'static str {
    if id == root {
        "root"
    } else if id == leaver {
        "wearer"
    } else if id == witness {
        "other"
    } else {
        "unknown"
    }
}

/// The pin's own recording of this row's three exits, replayed through the
/// frame's own doors.
///
/// The tests above read literals this file transcribed from the pin, so a
/// transcription and the implementation can agree with each other and both be
/// wrong. This one reads the pin's: the scenario comes from the fixture's
/// `wear`, `point`, `call` and `hide` lines, and every answer key is compared
/// against the fixture's.
///
/// The two hop cases hold the second presence's kill list to the pin's rows
/// plus one entry, because Ferroan's `known_by` loop runs below both arms of
/// `moved_away` and has no counterpart in the pin; the loop's own comment says
/// so, and the literal test above asserts the list it leaves.
///
/// Expectation source: `fixtures/attachments/exit.txt`, recorded from Pin10
/// `7dbaf74dd6` by `cargo xtask attachments-oracle generate`.
#[test]
fn the_exit_outcomes_match_the_exit_oracle() {
    use super::attachments::unescape_oracle_line;

    let table = include_str!("../../../../../fixtures/attachments/exit.txt");
    let mut cases: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in table.lines() {
        if let Some(id) = line.strip_prefix("case ") {
            cases.push((id.to_owned(), Vec::new()));
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else {
            continue;
        };
        if EXIT_HEADER_KEYS.contains(&head) {
            continue;
        }
        // `wearer`, `other`, `before` and `after` are half a key: the line is
        // `<side> <field> <value…>`, so the key is its first two words. Reading
        // `wearer kills 1` as the key `wearer` would put a count where a field
        // name belongs and hide the whole kill list from the coverage assertion
        // below.
        let (key, value) = match matches!(head, "wearer" | "other" | "before" | "after") {
            true => match rest.split_once(' ') {
                Some((field, tail)) => (format!("{head} {field}"), tail.to_owned()),
                None => (line.to_owned(), String::new()),
            },
            false => (head.to_owned(), rest.to_owned()),
        };
        let (_, lines) = cases.last_mut().expect("a case line before the first case");
        lines.push((key, unescape_oracle_line(&value)));
    }

    assert_eq!(
        cases.len(),
        EXIT_CASES.len(),
        "the fixture's case count moved"
    );
    for required in EXIT_CASES {
        assert!(
            cases.iter().any(|(id, _)| id == required),
            "the fixture lost {required}"
        );
    }

    // Coverage both ways: every key the fixture carries is compared or named as
    // skipped, and every key compared is one the fixture still carries.
    let mut carried: Vec<&str> = Vec::new();
    for (_, lines) in &cases {
        for (key, _) in lines {
            if !carried.contains(&key.as_str()) {
                carried.push(key.as_str());
            }
            assert!(
                EXIT_COMPARED.contains(&key.as_str()) || exit_skipped(key),
                "the fixture carries {key:?} and this replay neither compares nor skips it"
            );
        }
    }
    for key in EXIT_COMPARED {
        assert!(
            carried.contains(&key),
            "this replay compares {key:?} and the fixture no longer carries it"
        );
    }

    let mut mismatches: Vec<String> = Vec::new();
    for (id, lines) in &cases {
        let get = |key: &str| {
            lines
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        let rows = |key: &str| -> Vec<String> {
            lines
                .iter()
                .filter(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .collect()
        };

        let wear = get("wear").expect("a wear line");
        let call = get("call").expect("a call line");
        let point: u8 = get("point")
            .expect("a point line")
            .parse()
            .expect("the worn point");
        let mut group = fixture_group();
        if wear == "temp" {
            // 844–846 and 930–931: a group no wear reached carries no item id,
            // which is the fixture's `before from-item-id zero`.
            group.from_item_id = Uuid::nil();
        }
        let (mut scene, agent, feed, mut save_rx) = save_scene_at(group, point);
        if wear == "temp" {
            // The pin's temp wear writes no appearance record: 753 skips
            // `UpdateUserInventoryWithAttachment` when the wear is not added to
            // the inventory, so `ShowAttachInUserInventory` (1391–1423) never
            // runs and 1414's `SetAttachment` never writes. Ferroan's wear
            // refuses the nil item at the same door, and both end on an empty
            // record — which is what makes 938's `DetachAttachment` answer false
            // and the save queue stay absent. `save_scene_at` seeds the worn
            // one, so the temp case lifts it back out before the call.
            let lifted = scene
                .presences
                .get_mut(&agent)
                .expect("the presence")
                .appearance_attachments
                .detach_attachment(worn_item());
            assert!(
                lifted.is_some(),
                "the seeded appearance record is the worn one"
            );
        }
        let witness = witness();
        let witness_feed = seat_viewer(&mut scene, witness);
        if get("hide") == Some("true") {
            // 7592's gate and 7601's parcel test, on both presences, as
            // `a_near_hop_names_no_attachment_root_on_the_kill` sets them.
            let ward = scene
                .parcels
                .as_ref()
                .expect("the parcel map")
                .parcels()
                .first()
                .expect("the covered parcel")
                .id;
            for seated in [&agent, &witness] {
                let avatar = scene.presences.get_mut(seated).expect("the presence");
                avatar.parcel = Some(ward);
                avatar.parcel_hide = true;
            }
        }
        let leaver_local = scene
            .viewers
            .get(&agent)
            .expect("the leaver's viewer")
            .local_id;
        let witness_local = scene
            .viewers
            .get(&witness)
            .expect("the witness's viewer")
            .local_id;
        // The root's local id, which `save_scene_at` seats the group at.
        const ROOT_LOCAL: u32 = 1;
        drain(&feed);
        drain(&witness_feed);

        match call {
            "logout-derez" => {
                // The pin's rig calls `DeRezAttachments` (546) itself, which is
                // what `Scene.RemoveClient` raises at 4083, and runs nothing of
                // `RemoveClient` around it: the kill of the leaver's own local
                // id at 4085–4091 goes out through `ForEachClient` while the
                // presence is still in the graph, so the rig would record one
                // more kill than the derez owes and on both clients. This side
                // calls the same method for the same reason, and
                // `a_logout_derez_saves_the_worn_group_and_clears_the_list`
                // above covers the wider path `Request::Remove` takes.
                scene.derez_attachments(agent);
            }
            "detach-inventory" => detach_post(&mut scene, agent, ROOT_LOCAL),
            "moved-away-far" => scene.moved_away(
                agent,
                &MovedAway {
                    near: false,
                    known_by: Vec::new(),
                },
            ),
            "moved-away-near" => scene.moved_away(
                agent,
                &MovedAway {
                    near: true,
                    known_by: Vec::new(),
                },
            ),
            other => panic!("case {id} calls {other:?}, which this replay does not know"),
        }

        // The frame's half of the write set: one exit posts one job per worn
        // group, and a group with no item id posts none (930–931). The worker's
        // own three calls are the counts the fixture carries, and this side has
        // no inventory service to make them.
        let mut posted = 0;
        while save_rx.try_recv().is_ok() {
            posted += 1;
        }

        let (wearer_immediate, wearer_delayed) = kills_of(&feed);
        let (other_immediate, other_delayed) = kills_of(&witness_feed);
        let role = |ids: &[u32]| -> Vec<String> {
            ids.iter()
                .map(|local| exit_role(*local, ROOT_LOCAL, leaver_local, witness_local).to_owned())
                .collect()
        };
        let numbered = |roles: &[String]| -> Vec<String> {
            roles
                .iter()
                .enumerate()
                .map(|(index, name)| format!("{} {name}", index + 1))
                .collect()
        };
        let delayed_rows = |ids: &[u32]| -> Vec<String> {
            ids.iter()
                .enumerate()
                .map(|(index, local)| {
                    format!(
                        "{} Kill {}",
                        index + 1,
                        exit_role(*local, ROOT_LOCAL, leaver_local, witness_local)
                    )
                })
                .collect()
        };
        // The pin's rig holds its `ScenePresence` by field, so it reads the
        // presence-side keys after a call that dropped the presence too.
        // Ferroan's `Request::Remove` drops it, and there is no object left to
        // read; the three keys that live on it are not compared on a logout.
        let records = scene.presences.get(&agent).map_or_else(Vec::new, |avatar| {
            avatar.appearance_attachments.get_attachments()
        });
        let appearance_rows: Vec<String> = records
            .iter()
            .map(|record| {
                format!(
                    "{} {} {}",
                    record.point,
                    if !record.item.is_nil() && record.item == worn_item() {
                        "from-item"
                    } else {
                        "other"
                    },
                    if record.asset.is_nil() {
                        "asset-zero"
                    } else {
                        "asset-set"
                    }
                )
            })
            .collect();

        let out: Vec<(&str, Vec<String>)> = vec![
            (
                "after is-attachment",
                vec![scene.objects.is_attachment(ROOT_LOCAL).to_string()],
            ),
            (
                "after group-gone",
                vec![scene.objects.view(ROOT_LOCAL).is_none().to_string()],
            ),
            (
                "after attachment-count",
                vec![scene.attachments_count(agent).to_string()],
            ),
            ("after appearance", vec![records.len().to_string()]),
            ("after appearance-entry", appearance_rows),
            ("wearer kills", vec![wearer_immediate.len().to_string()]),
            ("wearer kill-entry", numbered(&role(&wearer_immediate))),
            (
                "wearer entity-updates",
                vec![wearer_delayed.len().to_string()],
            ),
            ("wearer entity-update-entry", delayed_rows(&wearer_delayed)),
            ("other kills", vec![other_immediate.len().to_string()]),
            ("other kill-entry", numbered(&role(&other_immediate))),
            (
                "other entity-updates",
                vec![other_delayed.len().to_string()],
            ),
            ("other entity-update-entry", delayed_rows(&other_delayed)),
            ("get-item", vec![posted.to_string()]),
            ("asset-store", vec![posted.to_string()]),
            ("update-item", vec![posted.to_string()]),
        ];

        // The two hop cases' second list, held to the pin's rows plus the
        // frame's own `known_by` loop, which sends the leaver's id to every
        // other root viewer the loop does not skip.
        let hop = matches!(call, "moved-away-far" | "moved-away-near");
        let other_kill_rows = rows("other kill-entry");
        let pinned: Vec<String> = other_kill_rows
            .iter()
            .filter_map(|row| {
                row.split_once(' ')
                    .map(|(_, role_name)| role_name.to_owned())
            })
            .collect();
        let actual: Vec<String> = role(&other_immediate);
        if hop {
            let mut note = |text: String| mismatches.push(format!("case {id}: {text}"));
            if actual.len() != pinned.len() + 1 {
                note(format!(
                    "the pin's list plus the frame's `known_by` loop — the frame sent {}, the pin's list is {} long",
                    actual.len(),
                    pinned.len()
                ));
            } else if actual[..pinned.len()] != pinned[..] {
                note(format!(
                    "the pin's list, in the pin's order — the frame sent {actual:?}, the pin's {pinned:?}"
                ));
            } else if actual[pinned.len()] != "wearer" {
                note(format!(
                    "the loop's own entry is the leaver — the frame sent {:?}",
                    actual[pinned.len()]
                ));
            }
        }

        for key in EXIT_COMPARED {
            if hop && matches!(key, "other kills" | "other kill-entry") {
                continue;
            }
            let expected = rows(key);
            if expected.is_empty() {
                continue;
            }
            let actual_rows = out
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, values)| values.clone())
                .unwrap_or_default();
            // The pin deletes a worn group on three of the six exits without
            // retiring its attachment flags: 945's `DeleteSceneObject` on the
            // temp branch returns at 948 before `UpdateDetachedObject`'s
            // 1261–1263 can run, and `DeleteAttachmentsFromScene` (576–592)
            // deletes silently on both hop arms, so 3034's `if (!silent)`
            // skips the whole block. `after is-deleted` and `after group-gone`
            // are true on all six cases, and the second is compared below, so
            // the group is out of the scene in every one and the leftover flag
            // is read by nothing. Ferroan retires its attachment registry with
            // the group and carries no group-side flag of its own to leave set
            // (Q571a), so it reads false where the pin reads true. That is
            // asserted here rather than skipped, the way
            // `the_attach_outcomes_match_the_attach_oracle` asserts the
            // fixture's 39 against Ferroan's refusal of the thirty-ninth.
            if key == "after is-attachment" && expected.len() == 1 && expected[0] == "true" {
                if actual_rows.len() != 1 || actual_rows[0] != "false" {
                    mismatches.push(format!(
                        "case {id}: after is-attachment — the pin leaves its flag on a deleted \
                         group and the frame's registry is retired with it, so the frame must \
                         read false and read {actual_rows:?}"
                    ));
                }
                continue;
            }
            if actual_rows != expected {
                mismatches.push(format!(
                    "case {id}: {key} — the frame's answer {actual_rows:?} is not the pin's {expected:?}"
                ));
            }
        }
    }

    assert!(
        mismatches.is_empty(),
        "the frame's answer is not the pin's on {} of them:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
