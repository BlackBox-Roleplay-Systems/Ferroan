// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571d (P2.13d) — the ground detach's frame half: the drop point the
//! no-position form computes, the writes the positioned form makes, the five
//! refusals, the two viewer replies, the inventory delete job, the appearance
//! record and its save deadline, the script permission clear and the update
//! offers — plus the save queue's two close outcomes and the stop report.
//!
//! The pin's bodies are
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` — `DetachSingleAttachmentToGround` (818–824 and
//! 826–903), `ClearScriptedCamera` (911–914) and `Client_OnObjectDrop`
//! (1537–1546) — over `AvatarAppearance.cs`'s attachment model (566–773) and
//! `AvatarFactoryModule.cs`'s save queue (129–146, 387–404, 884–912). Every
//! verdict below is compared against `fixtures/attachments/detach.txt`, which
//! `tools/attachments-oracle` records by running the pin's own modules over
//! the same setup its `AttachmentCameraTests.cs` (60) builds; the row's
//! divergences are in
//! [docs/found/Q571d.md](../../../../../docs/found/Q571d.md).
//!
//! The posts run through the frame's own inbound apply, which is what the
//! circuit's packet-114 arm reaches through `SceneCall::ObjectDrop` and
//! `TerrainFrame::object_drop`; the door only pushes, as Q571b's marks do.

use super::*;
use crate::frame::scene_detach::IDENTITY_ROTATION;
use crate::terse::{ViewerFeed, ViewerUpdate};

/// The module's resolved section, the shipped default the install test reads.
fn module_config(enabled: bool) -> crate::attachments::AttachmentsModuleConfig {
    crate::attachments::AttachmentsModuleConfig {
        enabled,
        wear_replaces_all: true,
    }
}

/// Install a resolved section through the frame's own door and answer its
/// active state, as Q571b's report scene does.
fn install_config(scene: &mut Scene, config: crate::attachments::AttachmentsModuleConfig) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config,
            inventory_access: true,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// The script item's granter, and the wearer the fixture's land would belong
/// to were the scene not seated on the wearer's own parcel.
fn owner() -> Uuid {
    Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0001)
}

/// The fixture root's starting rotation, a 90° yaw and deliberately not the
/// identity: the pin's `UpdateGroupRotationR` at 875–878 runs only when the
/// rotation it is handed is not the identity, so the grounded form — which
/// hands `Quaternion.Identity` — leaves the group wearing this, and a gate
/// that always wrote would be caught by the read below rather than hidden
/// behind a root that was already identity.
/// The point the fixture wears, `AttachmentPoint.Chest` (1) — the pin's own
/// harness point, so the replay below compares it rather than skipping it.
const DETACH_WORN_POINT: u8 = 1;

const FIXTURE_ROTATION: [f32; 4] = [
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
];

/// The worn item's id, the group's `FromItemID` and the inventory row the
/// delete job carries.
fn worn_item() -> Uuid {
    Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0002)
}

/// The script item's id, whose permission mask the 898 clear writes.
fn script_item() -> Uuid {
    Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0003)
}

/// One LSL task item with the two permission bits the detach removes.
fn lsl_item(item_id: Uuid, mask: i32, granter: Uuid) -> crate::InventoryItem {
    let mut item = crate::xml::blank_item(0);
    item.item_id = item_id;
    item.inv_type = crate::region_start::INV_TYPE_LSL;
    item.perms_mask = mask;
    item.perms_granter = granter;
    item.running = true;
    item
}

/// The fixture's group: a two-prim box attachment whose root carries the worn
/// item's id, the temporary-on-rez flag and one running script item. The
/// pcode is a box, not a tree, so `ClearPartAttachmentData`'s skip (480–484)
/// does not fire and every part's state byte is zeroed.
fn fixture_group() -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5555);
    root.name = "Box".to_owned();
    root.rotation = FIXTURE_ROTATION;
    root.flags = crate::prim_flags::TEMPORARY_ON_REZ;
    root.shape.pcode = 9;
    root.shape.scale = [1.0, 1.0, 1.0];
    root.items.push(lsl_item(script_item(), 4 | 2048, owner()));
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x2222_2222_3333_4444_8555_6666_6666_6666);
    child.name = String::new();
    child.flags = crate::prim_flags::TEMPORARY_ON_REZ;
    child.shape.pcode = 9;
    child.shape.scale = [1.0, 1.0, 1.0];
    crate::ObjectGroup {
        from_item_id: worn_item(),
        rez_parameter: None,
        parts: vec![root, child],
    }
}

/// A cull setting with the viewer cache off, as the report scene's is (Q571b):
/// the offers below are read as full and terse updates and not as probes.
fn detach_interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// The drop scene: the fixture's group admitted over land the test owner
/// holds, the viewer seated at a known pose, the attachments module installed
/// and the group worn at point 4 with the appearance record the login replay
/// would have left. The three channels the detach writes are handed out so a
/// case can read them.
fn detach_scene() -> (
    Scene,
    Uuid,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
    tokio::sync::mpsc::Receiver<ItemDelete>,
) {
    let mut scene = object_scene(vec![fixture_group()], detach_interest());
    // The wearer owns the land under their own pose, which is what makes the
    // 854 `CanRezObject` gate answer true for the positive cases below; the
    // refusal case replaces this map with a stranger's.
    let agent = Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0004);
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(agent, 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    let (delete_tx, delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    let feed = seat_detach_viewer(&mut scene, agent);
    let installed = install_detach_module(&mut scene);
    assert!(installed, "the module is active past the gate");
    // 863's read is the point the root carries, so the wear writes it. The
    // point is the pin's own harness point — `AttachmentCameraTests.cs`
    // 66 wears at `AttachmentPoint.Chest`, which is 1 — so the fixture
    // replay below compares `worn-point`, `last-attach-point` and the
    // appearance entry's point instead of skipping them as a Ferroan
    // choice the pin never made.
    scene
        .add_attachment(agent, 1, DETACH_WORN_POINT)
        .expect("the group seated");
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .appearance_attachments
        .set_attachment(
            DETACH_WORN_POINT as i32,
            worn_item(),
            Uuid::from_u128(0x9999_9999_9999_4333_8444_5555_5555_5555),
        );
    (scene, agent, feed, save_rx, delete_rx)
}

/// Seat one viewer presence and return its feed, the Q571b report scene's
/// seat with the look the save worker reads.
fn seat_detach_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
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
            first_name: "Dee".to_owned(),
            last_name: "Drop".to_owned(),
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

/// Install the attachments module through the frame's own door and answer its
/// active state, as Q571b's report scene does.
fn install_detach_module(scene: &mut Scene) -> bool {
    install_config(scene, module_config(true))
}

/// The packet-114 post, the way the circuit's arm reaches it.
fn drop_post(scene: &mut Scene, agent: Uuid, local_id: u32) {
    apply(Inbound::ObjectDrop { agent, local_id }, scene);
}

/// The viewer feed's avatar packets, in queue order.
fn avatar_packets(feed: &ViewerFeed) -> Vec<AvatarPacket> {
    feed.take_avatar_packets(usize::MAX)
}

/// The root's live part, as every state read below takes it.
fn root_part(scene: &Scene) -> Arc<crate::ObjectPart> {
    scene
        .objects
        .view(1)
        .map(|view| view.part)
        .expect("the admitted root")
}

/// The kinds of update the feed holds, full and terse as the pin's two
/// schedules make them.
fn update_kinds(feed: &ViewerFeed) -> Vec<&'static str> {
    let mut out = Vec::new();
    while let Some(update) = feed.take_update() {
        out.push(match update {
            ViewerUpdate::Full { .. } => "full",
            ViewerUpdate::Probe { .. } => "probe",
            ViewerUpdate::Kill { .. } => "kill",
            ViewerUpdate::Terse(_) | ViewerUpdate::PrimTerse { .. } => "terse",
        });
    }
    out
}

/// The no-position form (818–824): the group leaves the wearer, lands 2.5 m
/// along their rotation from their position with an identity rotation, loses
/// its attachment data and its item, answers the two viewer replies, posts the
/// inventory delete and arms the row write — and its script item loses the two
/// permission bits (898).
#[test]
fn a_ground_drop_rezzes_the_worn_group_and_answers_the_viewer() {
    let (mut scene, agent, feed, mut save_rx, mut delete_rx) = detach_scene();
    // The wear's own offers leave the feed first, so the kinds below are the
    // detach's alone.
    feed.begin_update_pass();
    let _ = update_kinds(&feed);

    drop_post(&mut scene, agent, 1);

    // 882's `so.ApplyPhysics()` is the pin's one live route that passes
    // `applyDynamics` true, so the real packet-114 drop leaves the mark carrying
    // that reason and not the flag update's `false`. The frame's sync reads it to
    // give a root the wear took its body away from the stored pair back, which
    // `frame.rs`'s `a_dropped_attachment_body_receives_the_stored_pair` witnesses
    // against a real worker (Q464).
    assert_eq!(
        scene.objects.take_physics_dirty(),
        vec![(1, crate::stored_scene::PhysicsDirty::ApplyPhysics)]
    );

    // 874: the drop point is the offset turned by the wearer's rotation added
    // to their position. The pose is identity, so the expectation is the
    // literal and not a second transcription of the same multiplication.
    let root = root_part(&scene);
    assert_eq!(root.group_position, [66.5, 64.0, 25.0]);
    // 875–878: the grounded form hands an identity rotation and the gate
    // skips the write, so the group keeps the rotation it wore; the temporary
    // flag is clear.
    assert_eq!(root.rotation, FIXTURE_ROTATION);
    assert_eq!(root.flags & crate::prim_flags::TEMPORARY_ON_REZ, 0);
    // 863: the point the root wore is the last-attach-point it saved.
    assert_eq!(root.shape.last_attach_point, DETACH_WORN_POINT);
    // 869: every part's state byte is zero, the child included.
    assert_eq!(root.shape.state, 0);
    let child = scene
        .objects
        .view(2)
        .map(|view| view.part)
        .expect("the admitted child");
    assert_eq!(child.shape.state, 0);
    // 866: the item id left the group. The admitted row is immutable, so the
    // clear lands on the overlay `group_meta` reads ahead of it and this case
    // reads the field the pin clears — not the registry the lift raises beside
    // it, which is 865's and would stay green with the item id left on.
    assert_eq!(scene.objects.group_meta(1).0, Uuid::nil());
    // 865: `sp.RemoveAttachment(so)` lifts the group's attachment mark and the
    // presence's list, and both are read.
    assert!(!scene.objects.is_attachment(1));
    assert_eq!(scene.attachments_count(agent), 0);
    // 859: the appearance record lifted, and 861's save deadline armed.
    let worn = scene
        .presences
        .get(&agent)
        .expect("the presence")
        .appearance_attachments
        .get_attachments();
    assert!(worn.is_empty());
    let armed = scene
        .appearance
        .get(&agent)
        .is_some_and(|timing| timing.save.is_some());
    assert!(armed, "the row write is pending");
    // 891: the delete job carries the wearer and the worn item.
    let job = delete_rx.try_recv().expect("the delete job");
    assert_eq!(job.agent, agent);
    assert_eq!(job.items, vec![worn_item()]);
    // 892 and 899: the two replies, in the pin's order.
    let packets = avatar_packets(&feed);
    let removed = packets.iter().find_map(|packet| match packet {
        AvatarPacket::RemoveInventoryItem(message) => Some(message),
        _ => None,
    });
    let camera = packets.iter().find_map(|packet| match packet {
        AvatarPacket::ClearFollowCamProperties(message) => Some(message),
        _ => None,
    });
    let removed = removed.expect("the remove-inventory reply");
    assert_eq!(removed.agent_data.agent_id, agent);
    assert_eq!(removed.inventory_data.len(), 1);
    assert_eq!(removed.inventory_data[0].item_id, worn_item());
    let camera = camera.expect("the clear-follow-cam reply");
    assert_eq!(camera.object_data.object_id, root.uuid);
    // 898: the script item lost both bits, and its granter with the mask.
    let root = root_part(&scene);
    let item = root
        .items
        .iter()
        .find(|item| item.item_id == script_item())
        .expect("the script item");
    assert_eq!(item.perms_mask & (4 | 2048), 0);
    assert_eq!(item.perms_granter, Uuid::nil());
    // 901–903: the root's full update and the child's terse one, each naming
    // the part it is for. Two `contains` over the kinds alone survive a swap
    // that offers the root terse and the child full, which is the one thing
    // these two schedules claim and the oracle records no scheduled updates for
    // the replay to compare against, so the part each offer names is the whole
    // of the witness. The terse block leads with the part's local id
    // (`prim_block`'s first four bytes).
    let mut full = Vec::new();
    let mut terse = Vec::new();
    while let Some(update) = feed.take_update() {
        match update {
            ViewerUpdate::Full { part, .. } => full.push(part.local_id),
            ViewerUpdate::PrimTerse { block, .. } => terse.push(u32::from_le_bytes(
                block[0..4]
                    .try_into()
                    .expect("the block's leading local id"),
            )),
            ViewerUpdate::Probe { local_id, .. } => {
                panic!("901–903 raise no probe, but one was offered for {local_id}")
            }
            ViewerUpdate::Kill { local_id } => {
                panic!("901–903 raise no kill, but one was offered for {local_id}")
            }
            ViewerUpdate::Terse(_) => {
                panic!("901–903 offer a part's terse block, not an avatar's")
            }
        }
    }
    assert_eq!(full, [1], "902's full update is the root's alone");
    assert_eq!(terse, [2], "903's terse update is the child's alone");
    // 861's deadline: the row write reaches the channel at five seconds.
    scene.appearance_due(Instant::now() + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
    let save = save_rx.try_recv().expect("the row write");
    assert_eq!(save.agent, agent);
}

/// 820–822's turn, witnessed. The test above seats the wearer at an identity
/// rotation, where the turn is the identity and `[66.5, 64.0, 25.0]` is the same
/// with or without it, and the fixture replay compares `after position` for the
/// two positioned forms only — the recording carries neither the wearer's
/// position nor their rotation, so `ground-no-position`'s landing point cannot
/// be derived from it. This one seats the same wearer at a **half turn**, which
/// is the rotation whose effect on the offset needs no convention to read: 180°
/// sends `(2.5, 0, 0)` to `(-2.5, 0, 0)` whether the turn is taken clockwise or
/// anticlockwise, and `q` and `-q` are one rotation, so neither the sign of the
/// angle nor the sign of the quaternion is a choice this test makes. The
/// landing point is the wearer's `[64.0, 64.0, 25.0]` less 2.5 m along x, and an
/// implementation that stops turning the offset answers `[66.5, 64.0, 25.0]`.
///
/// The convention inside the turn is not this row's: `vec_mul_quat` is the
/// transcription of OpenMetaverse's `operator*(Vector3, Quaternion)` and this
/// test reads its output at one point rather than re-deriving it. What the
/// fixture would add — the pin's own wearer seated at a known rotation, so the
/// landing point is compared against the pin and not against a literal — is
/// recorded in `docs/found/Q571d.md` as a separate item, because it regenerates
/// the recording.
#[test]
fn the_ground_drop_turns_the_offset_by_the_wearer_rotation() {
    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    // `[x, y, z, w]`, the order `vec_mul_quat` reads.
    scene
        .presences
        .get_mut(&agent)
        .expect("the presence")
        .pose
        .rotation = [0.0, 0.0, 1.0, 0.0];
    drop_post(&mut scene, agent, 1);
    let root = root_part(&scene);
    assert_eq!(
        root.group_position,
        [61.5, 64.0, 25.0],
        "820–822 turns the 2.5 m offset by the wearer's rotation before adding their position"
    );
}

/// The positioned form (826–903) writes the rotation only when it is not
/// identity (875–878), and the no-position form's is.
#[test]
fn the_positioned_form_writes_the_rotation_and_the_grounded_form_does_not() {
    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    let turn = crate::look_at::normalize_quat([
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ]);
    scene.detach_single_attachment_to_ground_at(
        agent,
        1,
        [200.0, 200.0, 30.0],
        turn,
        Instant::now(),
    );
    let root = root_part(&scene);
    assert_eq!(root.group_position, [200.0, 200.0, 30.0]);
    assert_eq!(root.rotation, turn);

    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    scene.detach_single_attachment_to_ground_at(
        agent,
        1,
        [200.0, 200.0, 30.0],
        IDENTITY_ROTATION,
        Instant::now(),
    );
    let root = root_part(&scene);
    assert_eq!(root.group_position, [200.0, 200.0, 30.0]);
    assert_eq!(
        root.rotation, FIXTURE_ROTATION,
        "identity leaves the rotation the group wore alone"
    );
}

/// The five refusals (828, 835, 839, 845, 854): each leaves the group worn,
/// the record in place and nothing on any channel or the feed.
#[test]
fn the_refusals_leave_the_wear_alone() {
    // 828: the module disabled. The door answers the module's active state, so
    // the disabled install answers false.
    let (mut scene, agent, feed, mut save_rx, mut delete_rx) = detach_scene();
    assert!(!install_config(&mut scene, module_config(false)));
    drop_post(&mut scene, agent, 1);
    assert_worn(&scene, agent);
    assert!(avatar_packets(&feed).is_empty());
    assert!(delete_rx.try_recv().is_err());
    assert!(save_rx.try_recv().is_err());

    // 835: a local id the scene holds no group for.
    let (mut scene, agent, feed, mut save_rx, mut delete_rx) = detach_scene();
    drop_post(&mut scene, agent, 77);
    assert_worn(&scene, agent);
    assert!(avatar_packets(&feed).is_empty());
    assert!(delete_rx.try_recv().is_err());
    assert!(save_rx.try_recv().is_err());

    // 839: the group is worn by another presence, so this one's `AttachedAvatar`
    // is not the caller's.
    let (mut scene, agent, feed, mut save_rx, mut delete_rx) = detach_scene();
    let other = Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0005);
    scene.presences.insert(
        other,
        Avatar::new(other, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
    // The 854–855 gate would refuse `other` on land `agent` owns — a mutation
    // that disables the 839 gate then changes nothing and this leg reads as
    // covered when it is not — so the caller owns the parcel under its own
    // pose and 839 is the only refusal left standing.
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(other, 0)));
    drop_post(&mut scene, other, 1);
    assert_worn(&scene, agent);
    assert!(avatar_packets(&feed).is_empty());
    assert!(delete_rx.try_recv().is_err());
    assert!(save_rx.try_recv().is_err());

    // 845: a temp attachment, whose item id is zero — "As per Linden spec,
    // drop is disabled for temp attachs".
    let mut temp = crate::xml::blank_part();
    temp.uuid = Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5555);
    temp.shape.pcode = 9;
    let mut scene = object_scene(
        vec![crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![temp],
        }],
        detach_interest(),
    );
    let parcels = crate::parcels::test_parcel_cover(agent, 0);
    scene.parcels = Some(Arc::new(parcels));
    let (save_tx, mut save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    let (delete_tx, mut delete_rx) = item_delete_channel();
    scene.delete_tx = Some(delete_tx);
    let feed = seat_detach_viewer(&mut scene, agent);
    install_detach_module(&mut scene);
    scene
        .add_attachment(agent, 1, DETACH_WORN_POINT)
        .expect("the group seated");
    drop_post(&mut scene, agent, 1);
    assert_eq!(
        scene.attachments_count(agent),
        1,
        "the temp attachment stays"
    );
    assert!(scene.objects.is_attachment(1));
    assert!(avatar_packets(&feed).is_empty());
    assert!(delete_rx.try_recv().is_err());
    assert!(save_rx.try_recv().is_err());

    // 854: the rez gate refuses — the land under the wearer belongs to another
    // owner, which carries no create flag, so `CanRezObject` answers false.
    let (mut scene, agent, feed, mut save_rx, mut delete_rx) = detach_scene();
    let stranger = Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0009);
    let refused = crate::parcels::ParcelMap::test_east_west(stranger, 0);
    scene.parcels = Some(Arc::new(refused));
    drop_post(&mut scene, agent, 1);
    assert_worn(&scene, agent);
    assert!(avatar_packets(&feed).is_empty());
    assert!(delete_rx.try_recv().is_err());
    assert!(save_rx.try_recv().is_err());
}

/// The wear is intact: the group is still marked, the presence still holds it,
/// the appearance record still carries the item and the group's own item id —
/// which 842 reads and 866 is the only write that clears — is still on the row.
fn assert_worn(scene: &Scene, agent: Uuid) {
    assert!(scene.objects.is_attachment(1), "the group is still worn");
    assert_eq!(scene.attachments_count(agent), 1, "the list still holds it");
    assert_eq!(
        scene.objects.group_meta(1).0,
        worn_item(),
        "a refusal leaves the item id the 866 clear is the only writer of"
    );
    let worn = scene
        .presences
        .get(&agent)
        .expect("the presence")
        .appearance_attachments
        .get_attachments();
    assert_eq!(worn.len(), 1, "the record still carries the item");
    assert_eq!(worn[0].item, worn_item());
}

/// `FlushAppearanceSaveOnClose`'s two outcomes (129–146): a pending entry with
/// the presence here is written now, and one with the presence already gone is
/// removed and reported as a logged loss.
#[test]
fn the_close_flush_writes_the_row_and_reports_the_loss() {
    let (mut scene, agent, _feed, mut save_rx, _delete_rx) = detach_scene();
    let now = Instant::now();
    scene.detach_single_attachment_to_ground_at(
        agent,
        1,
        [66.5, 64.0, 25.0],
        IDENTITY_ROTATION,
        now,
    );
    assert!(
        scene
            .appearance
            .get(&agent)
            .is_some_and(|timing| timing.save.is_some()),
        "the detach armed the row write"
    );
    // The flushed outcome: the close raises the flush while the presence is
    // still here, which is what `Request::Remove` does (frame.rs), so the job
    // reaches the channel at once.
    scene.flush_appearance_save(agent);
    let job = save_rx.try_recv().expect("the flushed row write");
    assert_eq!(job.agent, agent);
    assert!(
        !scene
            .appearance
            .get(&agent)
            .is_some_and(|timing| timing.save.is_some()),
        "the entry left"
    );

    // The reported loss: a pending entry whose presence is already gone. The
    // frame's remove path raises the flush before it takes the presence, so
    // this is the second close for the same agent, and the entry leaves with
    // the report and nothing is written.
    let (mut scene, agent, _feed, mut save_rx, _delete_rx) = detach_scene();
    scene.appearance.insert(
        agent,
        AppearanceTiming {
            send: None,
            save: Some(Instant::now() + APPEARANCE_SAVE_DELAY),
        },
    );
    scene.presences.remove(&agent);
    let lines = capture_detach_logs(|| scene.flush_appearance_save(agent));
    assert!(save_rx.try_recv().is_err(), "nothing is written");
    assert!(
        !scene.appearance.contains_key(&agent),
        "the entry is not kept"
    );
    assert!(
        lines.contains("could not be flushed on close - no presence. The change is lost."),
        "the pin's own line, with the agent's id: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the line names the agent"
    );
}

/// A row write still pending when the region stops is dropped and reported,
/// never kept (Q571d's reaping).
#[test]
fn a_pending_save_at_the_stop_is_reported_and_dropped() {
    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    scene.appearance.insert(
        agent,
        AppearanceTiming {
            send: None,
            save: Some(Instant::now() + APPEARANCE_SAVE_DELAY),
        },
    );
    let lines = capture_detach_logs(|| scene.report_pending_saves());
    assert!(scene.appearance.is_empty(), "the entry is not kept");
    assert!(
        lines.contains("the region stopped. The change is lost."),
        "the drop is reported: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the line names the agent"
    );
}

/// The reap is the frame loop's last statement, after both of its exits
/// (`frame/run.rs` 402–408), and the test above reads the door directly — so
/// deleting the call in `run` left every test in the workspace green. This one
/// drives the loop the way the region's thread does, a request channel whose
/// sender is gone so the first `recv_timeout` answers `Disconnected` and the
/// loop breaks without answering a request, and captures the same line.
///
/// The scene moves into the thread, so what comes back is the report and not
/// the emptied map: the map is the door's own assertion above, and the two
/// together are the row's "removed or reported, never kept". The thread starts
/// the two engines the frame owns (Jolt at 175–182 and the script engine at
/// 207), which is what this crate's own worker and inertia tests already do,
/// and `ready_rx` stays alive to the end of the closure because `run` returns
/// before the reap when that send fails (275–277).
#[test]
fn the_frame_loop_reports_a_pending_save_when_it_stops() {
    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    scene.appearance.insert(
        agent,
        AppearanceTiming {
            send: None,
            save: Some(Instant::now() + APPEARANCE_SAVE_DELAY),
        },
    );
    // The physics config this crate's worker tests start Jolt from.
    let config = Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
        .expect("the config parses");
    let (request_tx, request_rx) = std::sync::mpsc::channel();
    let (inbound_tx, inbound_rx) = std::sync::mpsc::channel();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (bridge_tx, _bridge_rx) = std::sync::mpsc::channel();
    drop(request_tx);
    drop(inbound_tx);
    let lines = capture_detach_logs(|| {
        crate::frame::run::run(
            None,
            scene,
            request_rx,
            inbound_rx,
            Arc::new(AtomicBool::new(false)),
            ready_tx,
            FramePhysics {
                config,
                stock_heartbeat: None,
            },
            Arc::new(OsslGate::new(&Config::default()).expect("an empty config reads a gate")),
            EngineThrottles::defaults(),
            bridge_tx,
        );
        drop(ready_rx);
    });
    assert!(
        lines.contains("the region stopped. The change is lost."),
        "the loop reaped the pending write on its way out: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the line names the agent: {lines}"
    );
}

/// The fixture's `save-queue-fires-with-no-presence` case: the deadline
/// `QueueAppearanceSave` arms (402–404) arrives after the presence is gone, so
/// `SaveAppearance` resolves no presence and reports its own line (897–899).
/// Ferroan answers the same leg at [`Scene::queue_save`]'s presence check, and
/// the row makes the drop a reported one. The entry is already gone by then —
/// [`Scene::appearance_due`]'s retain takes it when neither half is pending —
/// so nothing is kept for a second close to find.
#[test]
fn the_save_queue_firing_with_no_presence_reports_the_loss() {
    let (mut scene, agent, _feed, mut save_rx, _delete_rx) = detach_scene();
    scene.appearance.insert(
        agent,
        AppearanceTiming {
            send: None,
            save: Some(Instant::now() + APPEARANCE_SAVE_DELAY),
        },
    );
    scene.presences.remove(&agent);
    let lines = capture_detach_logs(|| {
        scene.appearance_due(Instant::now() + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
    });
    assert!(save_rx.try_recv().is_err(), "nothing is written");
    assert!(
        !scene.appearance.contains_key(&agent),
        "the entry is not kept"
    );
    assert!(
        lines.contains("no presence when the save fired. The change is lost."),
        "the pin's own line, with the agent's id: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the line names the agent"
    );
}

/// The fixture's twelve case ids, in the order the oracle writes them.
const DETACH_CASES: [&str; 12] = [
    "ground-no-position",
    "ground-positioned-identity",
    "ground-positioned-turn",
    "refusal-disabled",
    "refusal-disabled-worn",
    "refusal-unknown-group",
    "refusal-mismatch",
    "refusal-temp",
    "refusal-cannot-rez",
    "save-queue-flushed",
    "save-queue-lost",
    "save-queue-fires-with-no-presence",
];

/// The header lines the fixture carries before and between the cases, which
/// name sources and harness decisions rather than any case's answer.
const DETACH_HEADER_KEYS: [&str; 7] = [
    "pin",
    "openmetaverse",
    "env",
    "source",
    "harness",
    "sender",
    "case",
];

/// The keys this replay compares. Every one of them must be carried by the
/// fixture, so a key the oracle drops reddens here rather than turning the
/// comparison vacuous. The converse holds too: a key this side cannot observe
/// belongs in [`DETACH_INPUTS`], not here, because a comparison whose answer
/// is read back out of the fixture agrees with it under every mutation.
const DETACH_COMPARED: [&str; 18] = [
    "write",
    "after position",
    "after rotation",
    "after is-attachment",
    "after from-item-id",
    "after attachment-count",
    "after appearance",
    "after appearance-entry",
    "after perms-mask",
    "after perms-granter",
    "after save-queue",
    "rezzed",
    "sends",
    "send",
    "deletes",
    "delete",
    "warning-witness",
    "save-deadline-seconds",
];

/// The keys the fixture carries and this replay does not read, each with the
/// reason it cannot be read. The list is the row's divergences in one place;
/// a key the oracle adds that neither list names reddens the coverage
/// assertion below instead of being skipped silently.
const DETACH_SKIPPED: [(&str, &str); 4] = [
    (
        "after attached-avatar",
        "Ferroan's group side carries no wearer (Q571a), so the field the pin compares at 839 and clears at 868 does not exist here",
    ),
    (
        "after group-changed",
        "the change mark has no read on the frame's test surface; the door's write is covered in `stored_scene.rs`",
    ),
    (
        "after shape-state",
        "the pin names each part by its own uuid and Ferroan's parts carry different ones, so the comparison would be of the fixture's ids rather than of the state byte 489 writes",
    ),
    (
        "after last-attach-point",
        "Ferroan's wear writes no LastAttachPoint, so a refusal's unchanged value is 0 where the pin's is the worn point; the 863 write the detach makes is read by `a_ground_drop_rezzes_the_worn_group_and_answers_the_viewer`, and the gap is in docs/found/Q571d.md",
    ),
];

/// The keys that name the scenario rather than answer from it: the wear, the
/// module's state, the caller and the ground the caller stands on, and the
/// three labels the oracle reads off the call — which queue method ran,
/// whether the presence was already gone when it ran, and which path lifted
/// the entry. This side drives the scene from `call` and `presence-gone`, and
/// the labels restate what it does measure: the method that ran is the
/// dispatch below, the lifted entry is `after save-queue`, and the gone
/// presence is the setup the scene was built from. Comparing them would set
/// the fixture against itself, so they are named here instead — the coverage
/// assertion below reddens on a key the fixture carries that neither list
/// accounts for.
const DETACH_INPUTS: [&str; 15] = [
    "wear",
    "enabled",
    "attached",
    "call",
    "actor",
    "group",
    "prim-count",
    "worn-point",
    "asked-local-id",
    "drop-position",
    "drop-rotation",
    "rez-handler",
    "invokes",
    "presence-gone",
    "entry-removed-by",
];

/// Whether the fixture carries `key` and this replay has no answer for it.
fn detach_skipped(key: &str) -> bool {
    key.starts_with("before ")
        || DETACH_INPUTS.contains(&key)
        || DETACH_SKIPPED.iter().any(|(name, _)| *name == key)
}

/// The twelve cases `tools/attachments-oracle` records over a real pinned
/// scene, replayed through the frame's own door.
///
/// The tests above read literals this file transcribed from the pin, so a
/// transcription and the implementation can agree with each other and both be
/// wrong. This one reads the pin's own recording: the scenario comes from the
/// fixture's `wear`, `enabled`, `call`, `drop-position`, `drop-rotation`,
/// `actor` and `rez-handler` lines rather than from literals here, and every
/// answer key is compared against the fixture's. The two save-queue warning
/// witnesses are compared against the templates the fixture carries in its
/// header, which the oracle reads out of its embedded `AvatarFactoryModule.cs`
/// rather than typing, so Ferroan's wording is checked against the pin's.
///
/// The positioned form has no packet yet — 113 and 397 are the second part of
/// the row — so those two cases call the method the no-position form's tail
/// reaches, and the no-position case goes through the frame's own
/// `Inbound::ObjectDrop` door the way the circuit's packet-114 arm does.
#[test]
fn the_detach_outcomes_match_the_detach_oracle() {
    use super::attachments::unescape_oracle_line;

    let table = include_str!("../../../../../fixtures/attachments/detach.txt");
    let mut cases: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut warnings: Vec<(String, String)> = Vec::new();
    for line in table.lines() {
        if let Some(rest) = line.strip_prefix("warning ") {
            let (name, template) = rest.split_once(' ').expect("a warning line");
            warnings.push((name.to_owned(), unescape_oracle_line(template)));
            continue;
        }
        if let Some(id) = line.strip_prefix("case ") {
            cases.push((id.to_owned(), Vec::new()));
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else {
            continue;
        };
        if DETACH_HEADER_KEYS.contains(&head) {
            continue;
        }
        // `before` and `after` are half a key: the line is `<side> <field>
        // <value…>`, so the key is the first two words and every other line's
        // key is its first. Reading `before position 128 128 25.96` as the key
        // `before` would put a field name where a side belongs and hide the
        // whole pre-state from the coverage assertion below.
        let (key, value) = match (matches!(head, "before" | "after"), rest.split_once(' ')) {
            (true, Some((field, tail))) => (format!("{head} {field}"), tail.to_owned()),
            (true, None) => (line.to_owned(), String::new()),
            (false, _) => (head.to_owned(), rest.to_owned()),
        };
        let (_, lines) = cases.last_mut().expect("a case line before the first case");
        lines.push((key, unescape_oracle_line(&value)));
    }

    assert_eq!(
        cases.len(),
        DETACH_CASES.len(),
        "the fixture's case count moved"
    );
    for required in DETACH_CASES {
        assert!(
            cases.iter().any(|(id, _)| id == required),
            "the fixture lost {required}"
        );
    }

    // Coverage both ways: every key the fixture carries is compared or named
    // as skipped, and every key compared is one the fixture still carries.
    let mut carried: Vec<&str> = Vec::new();
    for (_, lines) in &cases {
        for (key, _) in lines {
            if !carried.contains(&key.as_str()) {
                carried.push(key.as_str());
            }
            assert!(
                DETACH_COMPARED.contains(&key.as_str()) || detach_skipped(key),
                "the fixture carries {key:?} and this replay neither compares nor skips it"
            );
        }
    }
    for key in DETACH_COMPARED {
        assert!(
            carried.contains(&key),
            "this replay compares {key:?} and the fixture no longer carries it"
        );
    }
    assert_eq!(warnings.len(), 2, "the fixture lost a warning template");

    let wearer = Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0004);
    let stranger = Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0009);
    let asset = Uuid::from_u128(0x9999_9999_9999_4333_8444_5555_5555_5555);

    for (id, lines) in &cases {
        let get = |key: &str| {
            lines
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        let worn = get("wear").unwrap_or("worn");
        let actor = get("actor")
            .and_then(|text| Uuid::parse_str(text).ok())
            .unwrap_or(wearer);
        let call = get("call").unwrap_or("detach-ground");
        let presence_gone = get("presence-gone") == Some("true");

        let mut group = fixture_group();
        if worn == "temp" || worn == "unworn" {
            // The group's item id is the wear's own: the pin's
            // `AddSceneObjectAsNewAttachmentInInv` (1189–1208) creates the
            // inventory item and writes `FromItemID`, so a temp attachment
            // carries none — 844–846, "drop is disabled for temp attachs" —
            // and so does a group no wear reached. `refusal-disabled` is the
            // unworn one: its module is off from Initialise (64–76), so
            // `AddRegion` (78–93) never registers it and the wear itself is
            // refused at 597–598, which is the fixture's `wear unworn` and its
            // `before from-item-id zero`. The scenario comes from the fixture's
            // input key and not from its answer key, so this setup is not a
            // second reading of the `after from-item-id` line below.
            group.from_item_id = Uuid::nil();
        }
        let mut scene = object_scene(vec![group], detach_interest());
        // `rez-handler false` is the 854 refusal, where a stranger owns the
        // land; every other case gives the caller the ground under its own
        // pose, which is what keeps a refusal at an earlier gate from being
        // masked by this one.
        let land = if get("rez-handler") == Some("false") {
            stranger
        } else {
            actor
        };
        scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(land, 0)));
        let (save_tx, mut save_rx) = appearance_channel();
        scene.save_tx = Some(save_tx);
        let (delete_tx, mut delete_rx) = item_delete_channel();
        scene.delete_tx = Some(delete_tx);
        let feed = seat_detach_viewer(&mut scene, wearer);
        // The wear's own offers leave the feed first, so the replies below are
        // the detach's alone.
        feed.begin_update_pass();
        let _ = avatar_packets(&feed);
        install_config(&mut scene, module_config(get("enabled") != Some("false")));
        if worn != "unworn" {
            scene
                .add_attachment(wearer, 1, DETACH_WORN_POINT)
                .expect("the group seated");
            if worn == "worn" {
                // The fixture's temp case carries no record (its `appearance`
                // reads 0 before the call), which is what a wear with no
                // inventory item leaves behind.
                scene
                    .presences
                    .get_mut(&wearer)
                    .expect("the presence")
                    .appearance_attachments
                    .set_attachment(DETACH_WORN_POINT as i32, worn_item(), asset);
            }
        }
        // The 839 case's caller is a presence of its own; every other case's
        // caller is the wearer the seat above installed.
        if actor != wearer {
            scene.presences.insert(
                actor,
                Avatar::new(actor, pose_at([64.0, 64.0, 25.0]), false, serials()),
            );
        }

        let now = Instant::now();
        // Where this side's group stands before the call, which is what the
        // cases that move nothing are held to.
        let before = root_part(&scene);
        let (before_position, before_rotation) = (before.group_position, before.rotation);
        // 875–878 hands the write only a rotation that is not the identity, so
        // the absolute value agrees across two scenes exactly when the case
        // turns the group and not when it leaves it alone.
        let writes_rotation = get("drop-rotation")
            .is_some_and(|text| detach_floats(text) != IDENTITY_ROTATION.to_vec())
            && get("call") == Some("detach-positioned");
        let local_id = if get("asked-local-id") == Some("miss") {
            1000
        } else {
            1
        };
        match call {
            "detach-ground" => drop_post(&mut scene, actor, local_id),
            "detach-positioned" => {
                let position = detach_vec3(get("drop-position").expect("a drop position"));
                let rotation = detach_vec4(get("drop-rotation").expect("a drop rotation"));
                scene.detach_single_attachment_to_ground_at(
                    actor, local_id, position, rotation, now,
                );
            }
            "flush-close" | "lost-close" | "save-appearance" => {
                scene.appearance.insert(
                    wearer,
                    AppearanceTiming {
                        send: None,
                        save: Some(now + APPEARANCE_SAVE_DELAY),
                    },
                );
                if presence_gone {
                    scene.presences.remove(&wearer);
                }
            }
            other => panic!("case {id} calls {other:?}, which this replay does not know"),
        }
        let captured = capture_detach_logs(|| match call {
            "flush-close" | "lost-close" => scene.flush_appearance_save(wearer),
            "save-appearance" => {
                scene.appearance_due(now + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
            }
            _ => {}
        });

        // The fixture's own answers, with a key the fixture repeats joined the
        // way this replay joins it. A key the fixture does not carry in this
        // case is not compared, which is what lets the three queue cases carry
        // no group state and the nine group cases carry no queue keys.
        let mut expected: Vec<(&str, String)> = Vec::new();
        for key in DETACH_COMPARED {
            if detach_uncompared(call, key, writes_rotation).is_some() {
                continue;
            }
            let rows: Vec<String> = lines
                .iter()
                .filter(|(carried, _)| carried == key)
                .map(|(_, value)| detach_expected(key, value))
                .collect();
            if rows.is_empty() {
                continue;
            }
            expected.push((key, rows.join(",")));
        }

        let root = root_part(&scene);
        let records = scene
            .presences
            .get(&wearer)
            .map_or_else(Vec::new, |avatar| {
                avatar.appearance_attachments.get_attachments()
            });
        let packets = avatar_packets(&feed);
        let mut out: Vec<(&str, String)> = Vec::new();
        out.push(("after position", detach_band(&root.group_position)));
        out.push(("after rotation", detach_band(&root.rotation)));
        out.push((
            "after is-attachment",
            scene.objects.is_attachment(1).to_string(),
        ));
        out.push((
            "after last-attach-point",
            root.shape.last_attach_point.to_string(),
        ));
        out.push((
            "after from-item-id",
            if scene.objects.group_meta(1).0.is_nil() {
                "zero"
            } else {
                "set"
            }
            .to_owned(),
        ));
        out.push((
            "after attachment-count",
            scene.attachments_count(wearer).to_string(),
        ));
        out.push(("after appearance", records.len().to_string()));
        out.push((
            "after appearance-entry",
            records
                .iter()
                .map(|record| {
                    let item = if record.item == scene.objects.group_meta(1).0 {
                        "from-item"
                    } else {
                        "other"
                    };
                    let baked = if record.asset.is_nil() {
                        "asset-zero"
                    } else {
                        "asset-set"
                    };
                    format!("{} {item} {baked}", record.point)
                })
                .collect::<Vec<_>>()
                .join(","),
        ));
        let script = root.items.iter().find(|item| item.item_id == script_item());
        out.push((
            "after perms-mask",
            script.map_or(0, |item| item.perms_mask).to_string(),
        ));
        out.push((
            "after perms-granter",
            if script.is_some_and(|item| item.perms_granter.is_nil()) {
                "zero"
            } else {
                "other"
            }
            .to_owned(),
        ));
        out.push((
            "after save-queue",
            if scene
                .appearance
                .get(&wearer)
                .is_some_and(|timing| timing.save.is_some())
            {
                "present"
            } else {
                "absent"
            }
            .to_owned(),
        ));
        // 884's `Rezzed` stamp, as the oracle's own split reads it: the pin
        // answers `stamped` when `RootPart.Rezzed` is above a fixed tick, and
        // Ferroan's stamp is the presence of an entry in the ticks map, which
        // `rezzed_for_test` reads and zero means the group carries none. The
        // stamp is the caller's and not `detach_to_ground`'s, so the read is
        // here, on the frame's side of the door.
        let stamped = scene.objects.rezzed_for_test(1) > 0;
        out.push((
            "rezzed",
            if stamped { "stamped" } else { "not-stamped" }.to_owned(),
        ));
        out.push(("sends", packets.len().to_string()));
        out.push((
            "send",
            packets
                .iter()
                .enumerate()
                .map(|(index, packet)| {
                    // The oracle's `SendRole` reads the id each send actually
                    // carries and compares it, so the role is a fact about the
                    // packet and not about its variant: `zero` is the tail's
                    // `UUID.Zero`, `from-item` is the wear's own item, `group`
                    // is the object's own uuid and `other` is a value this
                    // recording cannot name. A role hard-coded from the variant
                    // would compare equal to the fixture even for a send
                    // carrying the nil or another object's id — and the id is
                    // what the 892 and 913 replies exist to witness, the wear's
                    // item being a random one no fixture can name. The `delete`
                    // key below already derives its own boolean by comparison.
                    let (kind, role) = match packet {
                        AvatarPacket::RemoveInventoryItem(message) => (
                            "remove-inventory-item",
                            match message.inventory_data.first().map(|row| row.item_id) {
                                None => "other",
                                Some(id) if id.is_nil() => "zero",
                                Some(id) if id == worn_item() => "from-item",
                                Some(_) => "other",
                            },
                        ),
                        AvatarPacket::ClearFollowCamProperties(message) => (
                            "clear-follow-cams",
                            if message.object_data.object_id == root.uuid {
                                "group"
                            } else {
                                "other"
                            },
                        ),
                        _ => ("other", "other"),
                    };
                    format!("{} {kind} {role}", index + 1)
                })
                .collect::<Vec<_>>()
                .join(","),
        ));
        let deletes: Vec<ItemDelete> = std::iter::from_fn(|| delete_rx.try_recv().ok()).collect();
        out.push(("deletes", deletes.len().to_string()));
        for job in &deletes {
            assert_eq!(
                job.agent, wearer,
                "case {id}: the 891 delete names the wearer, not the caller"
            );
        }
        out.push((
            "delete",
            deletes
                .iter()
                .enumerate()
                .map(|(index, job)| {
                    let from_item = job.items.len() == 1 && job.items[0] == worn_item();
                    format!(
                        "{} items {} items-are-from-item {from_item}",
                        index + 1,
                        job.items.len()
                    )
                })
                .collect::<Vec<_>>()
                .join(","),
        ));
        out.push((
            "save-deadline-seconds",
            scene
                .appearance
                .get(&wearer)
                .and_then(|timing| timing.save)
                .map_or_else(String::new, |due| {
                    due.saturating_duration_since(now).as_secs().to_string()
                }),
        ));
        out.push((
            "warning-witness",
            detach_witness(&captured, &warnings, wearer),
        ));

        // 818–824: the no-position form turns the 2.5 m offset by the wearer's
        // rotation and adds their absolute position. Neither is recorded, so
        // the landing point is not comparable across two scenes — but the
        // offset's own length and the height a horizontal rotation leaves
        // alone are, and they are what the form actually computes.
        if id == "ground-no-position" {
            let before = detach_floats(get("before position").expect("a before position"));
            let after = detach_floats(get("after position").expect("an after position"));
            let delta: Vec<f32> = (0..3).map(|axis| after[axis] - before[axis]).collect();
            let length = delta.iter().map(|value| value * value).sum::<f32>().sqrt();
            assert!(
                (length - 2.5).abs() < 1e-3,
                "case {id}: the 818 offset is 2.5 m and the landing delta is {delta:?}"
            );
            assert!(
                delta[2].abs() < 1e-3,
                "case {id}: a horizontal wearer rotation leaves the height alone, the delta is {delta:?}"
            );
            // Ferroan's own landing is not re-derived here: it is the wearer's
            // pose turned by the offset added to the pose, and
            // `a_ground_drop_rezzes_the_worn_group_and_answers_the_viewer`
            // reads that as a literal rather than as a second transcription of
            // the same multiplication. What the recording adds is the pin's
            // half of the arithmetic — the offset's length and the height a
            // horizontal rotation leaves alone — which no test in this file
            // could produce on its own.
        }
        // Every case that is not a ground detach leaves the group where it
        // stood, which is the refusal's whole claim and the queue cases' too.
        if !matches!(call, "detach-ground" | "detach-positioned") {
            let landed = root_part(&scene);
            assert_eq!(
                landed.group_position, before_position,
                "case {id}: the group moved and nothing in the call rezzes it"
            );
            assert_eq!(
                landed.rotation, before_rotation,
                "case {id}: the group turned and nothing in the call writes a rotation"
            );
        }
        // Whether the path reached the avatar service. The pin's key measures
        // that (`AvatarFactoryModule.cs` 923) rather than whether the invoked
        // method returned, which is why its two loss legs read `not-attempted`
        // by measurement: both return normally on their own loss legs (136–142
        // and 891–901), so a return-based key could not tell them apart.
        // Ferroan's seam is the save channel, so a job that reached it during
        // the call is the same fact.
        let wrote = save_rx.try_recv().is_ok();
        out.push((
            "write",
            if wrote { "completed" } else { "not-attempted" }.to_owned(),
        ));

        for (key, want) in &expected {
            let got = out
                .iter()
                .find(|(got_key, _)| got_key == key)
                .map(|(_, got_value)| got_value.as_str());
            assert_eq!(
                got,
                Some(want.as_str()),
                "case {id}: {key} disagrees with the oracle"
            );
        }
    }
}

/// The pin's own warning templates, with the agent's id in place of
/// `{AgentId}`, against the lines Ferroan wrote.
fn detach_witness(captured: &str, warnings: &[(String, String)], agent: Uuid) -> String {
    for (name, template) in warnings {
        let wanted = template.replace("{AgentId}", &agent.to_string());
        if captured.contains(wanted.trim_start_matches("[AVFACTORY]: ").trim()) {
            return name.clone();
        }
    }
    "none".to_owned()
}

/// One of the fixture's space-separated floats as a band, so a Ferroan answer
/// and the pin's agree to within the rounding both sides carry rather than to
/// the last bit (Q571b's position row reads the same way).
fn detach_band(values: &[f32]) -> String {
    values
        .iter()
        .map(|value| format!("{value:.3}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn detach_vec3(text: &str) -> [f32; 3] {
    let mut parts = text.split(' ').map(|part| part.parse().expect("a float"));
    [
        parts.next().expect("x"),
        parts.next().expect("y"),
        parts.next().expect("z"),
    ]
}

fn detach_vec4(text: &str) -> [f32; 4] {
    let mut parts = text.split(' ').map(|part| part.parse().expect("a float"));
    [
        parts.next().expect("x"),
        parts.next().expect("y"),
        parts.next().expect("z"),
        parts.next().expect("w"),
    ]
}

/// Whether a key cannot be compared in this case, and why. The fixture carries
/// every key below in some case — the coverage assertion says so — but two
/// scenes that stand the wearer in different places cannot agree on an absolute
/// landing point, and a key this row never writes cannot agree on its
/// unchanged value either.
fn detach_uncompared(call: &str, key: &str, writes_rotation: bool) -> Option<&'static str> {
    match key {
        "after rotation" if !writes_rotation => Some(
            "875–878 writes the rotation only when it is handed one that is not the identity, so the group keeps the rotation it wore — and this side and the pin wear different ones",
        ),
        "after position" | "after rotation" if call != "detach-positioned" => Some(
            "the landing point is the wearer's pose turned by the offset, and the fixture records neither their position nor their rotation",
        ),
        _ => None,
    }
}

/// The fixture's own answer for one key, normalised to the shape this replay
/// produces so the two compare as strings. The two float keys go through the
/// same band as [`detach_band`], and the granter the fixture spells as a uuid
/// becomes the role this side can answer.
fn detach_expected(key: &str, value: &str) -> String {
    match key {
        "after position" | "after rotation" => detach_band(&detach_floats(value)),
        "after perms-granter" => {
            if Uuid::parse_str(value).is_ok_and(|id| id.is_nil()) {
                "zero".to_owned()
            } else {
                "other".to_owned()
            }
        }
        "delete" => {
            // Drop the `agent <uuid>` pair: the pin's agent carries its own id
            // and the wearer assertion above covers the one this side can read.
            let tokens: Vec<&str> = value.split(' ').collect();
            let mut kept: Vec<String> = Vec::new();
            let mut index = 0;
            while index < tokens.len() {
                if tokens[index] == "agent" {
                    index += 2;
                    continue;
                }
                kept.push(tokens[index].to_owned());
                index += 1;
            }
            kept.join(" ")
        }
        _ => value.to_owned(),
    }
}

/// The floats the fixture wrote, space separated and invariant.
fn detach_floats(text: &str) -> Vec<f32> {
    text.split(' ')
        .map(|part| part.parse().expect("a float the oracle wrote"))
        .collect()
}

/// The three ways the inventory delete at 891 can be dropped, and the report
/// each leaves. Every other detach fixture hands the scene a live `delete_tx`
/// and an unread receiver, so without these three the `None` arm and both
/// `try_send` arms are never taken — and an unreachable branch reads as
/// coverage it is not. The detach still completes in all three: a drop is
/// reported, never a refusal.
///
/// The three report in two shapes and this reads each in its own. The full
/// queue *is* the bound, so it reports through `ferroan-diag` under
/// `region.item-delete-jobs`, and the counter is the witness that survives the
/// 60-second rate limit suppressing a second line for the same id. The
/// no-worker and closed arms are not that bound and no queue depth was measured
/// for them, so they keep their own `tracing::warn!` carrying the item and the
/// reason — the shape `region.appearance-saves` and `region.take-jobs` record
/// for the same two arms of their queues.
#[test]
fn the_inventory_delete_reports_every_way_it_can_be_dropped() {
    // No worker: the region has no inventory service URI, the shape
    // `queue_save`'s closed channel takes for the row write.
    let (mut scene, agent, _feed, _save_rx, delete_rx) = detach_scene();
    drop(delete_rx);
    scene.delete_tx = None;
    let lines = capture_detach_logs(|| drop_post(&mut scene, agent, 1));
    assert!(
        lines.contains("the item-delete queue has no worker"),
        "the report names the cause: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the line names the agent"
    );
    assert!(
        lines.contains(&worn_item().to_string()),
        "the line names the item"
    );
    assert!(
        !scene.objects.is_attachment(1),
        "the detach completed anyway"
    );

    // A closed queue: the worker went away between the send and the channel.
    let (mut scene, agent, _feed, _save_rx, delete_rx) = detach_scene();
    drop(delete_rx);
    let lines = capture_detach_logs(|| drop_post(&mut scene, agent, 1));
    assert!(
        lines.contains("the item-delete queue is closed"),
        "the report names the cause: {lines}"
    );
    assert!(
        lines.contains(&worn_item().to_string()),
        "the line names the item"
    );

    // A full queue: the receiver reads none of the bound's worth of jobs, so
    // the detach's own send is the one over the bound. Filled through the
    // scene's own sender rather than through `post_item_delete`, which stays
    // private to the module that calls it — widening it for a test would put
    // the bound's own write on the crate's surface.
    let (mut scene, agent, _feed, _save_rx, _delete_rx) = detach_scene();
    let sender = scene.delete_tx.clone().expect("the delete channel");
    for _ in 0..crate::item_delete::ITEM_DELETE_JOBS {
        sender
            .try_send(crate::item_delete::ItemDelete {
                agent,
                items: vec![worn_item()],
            })
            .expect("the queue has room at the bound");
    }
    let before = item_delete_drop_hits();
    let lines = capture_detach_logs(|| drop_post(&mut scene, agent, 1));
    assert_eq!(
        item_delete_drop_hits(),
        before + 1,
        "the bound's own drop reports exactly once through ferroan-diag: {lines}"
    );
    assert!(
        lines.contains(&format!(
            "limit region.item-delete-jobs hard drop configured={} observed={}",
            crate::item_delete::ITEM_DELETE_JOBS,
            crate::item_delete::ITEM_DELETE_JOBS + 1
        )),
        "the readout names the id, the kind, the action, the bound and the job \
         past it: {lines}"
    );
    assert!(
        lines.contains("route=item-delete-jobs"),
        "the readout names its route: {lines}"
    );
    assert!(
        lines.contains(&agent.to_string()),
        "the readout names the agent whose delete was lost: {lines}"
    );
    assert!(
        !scene.objects.is_attachment(1),
        "the detach completed anyway"
    );
}

/// This limit's drop counter out of `ferroan_diag::metrics()`. The counter
/// increments on every hit, including the ones the 60-second rate limit
/// suppresses the line for, so it is the witness that does not depend on this
/// test being the first to report the id in the process.
fn item_delete_drop_hits() -> u64 {
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| {
            line.strip_prefix(
                "ferroan_limit_hits_total{limit=\"region.item-delete-jobs\",action=\"drop\"} ",
            )
            .and_then(|count| count.trim().parse().ok())
        })
        .unwrap_or(0)
}

/// Runs `body` under a subscriber collecting every line, the capture
/// `environment_module.rs`'s phase tests use.
fn capture_detach_logs(body: impl FnOnce()) -> String {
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
