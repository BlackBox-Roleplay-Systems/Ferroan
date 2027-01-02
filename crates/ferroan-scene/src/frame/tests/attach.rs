// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q571c (P2.13c) — the attach path's frame half: the point-resolution chain,
//! the refusals and the one alert a refusal sends, wear against add, the bound
//! of 38 with its in-lock re-test, the private-HUD kill, the appearance write
//! and its save queue, and the root's writes.
//!
//! The pin's bodies are
//! `Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! at Pin10 `7dbaf74dd6` — `Client_OnObjectAttach` (1454–1503), `AttachObject`
//! (594–601), `AttachObjectInternal` (613–746), `AttachToAgent` (1122–1181),
//! `UpdateUserInventoryWithAttachment` (748–756) and `ShowAttachInUserInventory`
//! (1391–1423) — over `PermissionsModule.CanTakeObject` (1964–2003),
//! `SceneObjectGroup.HasPrivateAttachmentPoint` (467–473) and
//! `Constants.MaxAgentAttachments` (33). Every verdict below is compared
//! against `fixtures/attachments/attach.txt`, which `tools/attachments-oracle`
//! records by running the pin's own handler over the setup its
//! `AttachmentCameraTests.cs` (60) builds; the row's divergences are in
//! [docs/found/Q571c.md](../../../../../docs/found/Q571c.md).
//!
//! The posts run through the frame's own inbound apply, which is what the
//! circuit's packet-112 arm reaches through `SceneCall::ObjectAttach` and
//! `TerrainFrame::object_attach`; the door only pushes, as Q571d's drop does.
//!
//! Two pieces of this file are Q571e's (P2.13e) and not this row's: the seat's
//! failure cleanup at 1368–1374, which
//! `a_refused_seat_lifts_the_group_and_leaves_the_scene` reaches by calling
//! `lift_failed_attachment` on the `Scene` directly and not by driving a
//! refusal through a frame, and the stored `_ap_` rows an arrival drains into
//! the presence it builds, which the foot of the file carries. Only the
//! stored-row tests are driven through the frame's own [`answer`], the dispatch
//! the frame thread runs: they read the presence's model through a record's
//! three fields, and the read door a running [`TerrainFrame`] now answers for
//! those rows, `stored_attachment_rows`, carries two of them; a `Scene` is
//! what this file's other tests build. The cleanup is also
//! witnessed on the shipped path, by
//! `an_attachment_rez_seats_its_group_and_nothing_else`'s neighbour
//! `a_refused_seat_lifts_the_rezzed_group_and_answers_nothing_consumed` in
//! `crates/ferroan-scene/src/frame.rs`.

use super::*;
use crate::terse::{ViewerFeed, ViewerUpdate};

/// The module's resolved section, the two reads `Initialise` (64–76) makes.
fn attach_config(
    enabled: bool,
    wear_replaces_all: bool,
) -> crate::attachments::AttachmentsModuleConfig {
    crate::attachments::AttachmentsModuleConfig {
        enabled,
        wear_replaces_all,
    }
}

/// Install a resolved section through the frame's own door and answer its
/// active state, as Q571b's report scene and Q571d's drop scene do.
fn install_attach_module(
    scene: &mut Scene,
    config: crate::attachments::AttachmentsModuleConfig,
) -> bool {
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

/// The group's owner, which is also the wearer the scene seats:
/// `CanTakeObject` (1964–2003) answers true for the owner at 1977–1978 and for a
/// god at 1980–1981, and the owner is the arm every positive case here rides.
/// `a_stranger_is_refused_at_the_gate_and_the_owner_is_told_nothing` carries the
/// gate's false arm, which the already-worn case cannot reach because the pin's
/// 1973–1975 arm is read ahead of it; the ownership, god, friend and group arms
/// of the method itself are Q212's take tests and this row does not repeat them.
/// `pub(super)` because Q478's `attach_gates` seats the same wearer.
pub(super) fn wearer() -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_0004)
}

fn other_agent(tail: u128) -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_0000 | tail)
}

/// The item id a worn group carries. Non-zero, because 720 lifts only a group
/// that came out of an inventory and a temp attachment's is zero.
/// `pub(super)` because Q478's `attach_gates` admits the same groups.
pub(super) fn worn_item() -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_00a1)
}

/// One admitted group: a two-prim box the wearer owns. `from_item` is the
/// inventory item id 720's guard tests and 751 reads. `pub(super)` because
/// Q478's `attach_gates` admits the same group and hangs its script row off the
/// root.
pub(super) fn attach_group(uuid_tail: u128, from_item: Uuid) -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(uuid_tail);
    root.name = "Box".to_owned();
    root.owner_id = wearer();
    // 1180's bit, set at admission so the plain wear's clear is witnessed and
    // not merely asserted of a root that never carried it.
    root.flags = crate::prim_flags::TEMPORARY_ON_REZ;
    // A seat to take, so 619–626's count can be above zero: the sitter the
    // refusal case seats needs somewhere to sit, and `sitting_roots` resolves
    // the seated part back to this root.
    root.sit_target_position = [0.0, 0.0, 1.0];
    root.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
    root.sit_target_active = true;
    root.sit_active_range = 0.0;
    root.shape.pcode = 9;
    root.shape.scale = [1.0, 1.0, 1.0];
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(uuid_tail + 1);
    child.name = String::new();
    child.shape.pcode = 9;
    child.shape.scale = [1.0, 1.0, 1.0];
    crate::ObjectGroup {
        from_item_id: from_item,
        rez_parameter: None,
        parts: vec![root, child],
    }
}

/// The same admitted group with its child taken off, so the one-prim case below
/// differs from the two-prim one only in the part count and not in the shape it
/// was admitted with.
fn single_prim_group(uuid_tail: u128, from_item: Uuid) -> crate::ObjectGroup {
    let mut group = attach_group(uuid_tail, from_item);
    group.parts.truncate(1);
    group
}

/// A cull setting with the viewer cache off, as the detach scene's is: the
/// offers below are read as full and terse updates and not as probes.
fn attach_interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// One seated viewer with an open circuit and default rights, the shape
/// `can_take` reads.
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
            first_name: "Dee".to_owned(),
            last_name: "Wear".to_owned(),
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

/// The attach scene: the wearer seated on land they hold, the module installed
/// and every group admitted. The save channel is handed out so a case can read
/// the queue the appearance write arms. `pub(super)` because Q478's
/// `attach_gates` opens on the same scene.
pub(super) fn attach_scene(
    groups: Vec<crate::ObjectGroup>,
) -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
) {
    let mut scene = object_scene(groups, attach_interest());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    let feed = seat_viewer(&mut scene, wearer());
    assert!(
        install_attach_module(&mut scene, attach_config(true, true)),
        "the module is active past the gate"
    );
    (scene, feed, save_rx)
}

/// The default scene: one group with a worn item id.
fn one_group_scene() -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
) {
    attach_scene(vec![attach_group(
        0x1111_1111_2222_4333_8444_5555_5555_5551,
        worn_item(),
    )])
}

/// The packet-112 post, the way the circuit's arm reaches it: the local id, the
/// packet's point with its append bit still on, and the circuit's agent.
/// `pub(super)` because Q478's `attach_gates` wears through the same door.
pub(super) fn attach_post(scene: &mut Scene, agent: Uuid, local_id: u32, point: u8) {
    apply(
        Inbound::ObjectAttach {
            agent,
            local_id,
            point,
        },
        scene,
    );
}

/// A group's root local id, resolved through the scene rather than assumed:
/// the allocation counter is the scene's own and a case that guessed it would
/// be reading the allocator and not the attach path. `pub(super)` because
/// Q478's `attach_gates` resolves the same roots.
pub(super) fn root_of_uuid(scene: &Scene, uuid: Uuid) -> u32 {
    scene
        .objects
        .root_of_uuid(uuid)
        .unwrap_or_else(|| panic!("the group {uuid} is not admitted"))
}

/// The root's live part, as every state read below takes it.
fn root_part(scene: &Scene, local_id: u32) -> Arc<crate::ObjectPart> {
    scene
        .objects
        .view(local_id)
        .map(|view| view.part)
        .unwrap_or_else(|| panic!("local id {local_id}"))
}

/// The avatar packets one viewer's feed holds, in queue order.
fn packets_of(feed: &ViewerFeed) -> Vec<AvatarPacket> {
    feed.take_avatar_packets(usize::MAX)
}

/// Drain one feed so a case reads only what its own call wrote.
fn drain(feed: &ViewerFeed) {
    let _ = feed.take_avatar_packets(usize::MAX);
}

/// The alert texts one feed holds, in order.
fn alerts_of(feed: &ViewerFeed) -> Vec<String> {
    packets_of(feed)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::AgentAlert(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The kills one feed holds, as the local ids they carry.
fn kills_of(feed: &ViewerFeed) -> Vec<u32> {
    packets_of(feed)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Kill(ids) => Some(ids),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The object updates one feed holds, as the local ids each names and the kind
/// of update it is. `SendScheduledUpdates` (`SceneObjectPart.cs` 3639) sends the
/// word a part carries, so the kind is what the viewer is sent. The terse block
/// leads with the part's local id (`prim_block`'s first four bytes), which is
/// what names the part it is for: two `contains` over the kinds alone would
/// survive a schedule that offered the root terse and a child full.
fn offers_of(feed: &ViewerFeed) -> (Vec<u32>, Vec<u32>) {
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
                panic!("the viewer cache is off, but a probe was offered for {local_id}")
            }
            ViewerUpdate::Kill { local_id } => {
                panic!("a kill rides the avatar queue, not this one, but {local_id} was offered")
            }
            ViewerUpdate::Terse(_) => {
                panic!("the schedule offers a part's terse block, not an avatar's")
            }
        }
    }
    (full, terse)
}

/// The wire fields of one scheduled full update, as the viewer is sent them:
/// the parent word, the state byte, the `NameValue` and the position
/// `CreatePrimUpdateBlock` writes (`LLClientView.cs` 7677–7731). The local id
/// leads, read the way `offers_of` reads it.
struct WireBlock {
    parent_id: u32,
    state: u8,
    name_value: Vec<u8>,
    position: [f32; 3],
}

/// Every full update one feed holds, in queue order, with the block its part
/// leaves as. The viewer cache is off in this scene, so an offer is a full
/// update and nothing else.
fn wire_blocks_of(feed: &ViewerFeed, agent: Uuid) -> Vec<(u32, WireBlock)> {
    let mut out = Vec::new();
    while let Some(update) = feed.take_update() {
        let ViewerUpdate::Full { part, update, .. } = update else {
            panic!("the viewer cache is off, so a terse or probe offer arrived");
        };
        let Ok(update) = &*update else {
            panic!("the full block for {} was refused", part.local_id);
        };
        let block = update.block_for(agent);
        out.push((
            part.local_id,
            WireBlock {
                parent_id: block.parent_id,
                state: block.state,
                name_value: block.name_value,
                position: first_vector(&block.object_data),
            },
        ));
    }
    out
}

/// The leading vector of a block's `ObjectData`, `zc.AddVector3`.
fn first_vector(object_data: &[u8]) -> [f32; 3] {
    let mut out = [0f32; 3];
    for (slot, bytes) in out.iter_mut().zip(object_data.as_chunks::<4>().0) {
        *slot = f32::from_le_bytes(*bytes);
    }
    out
}

/// The count of `region.attachments` refusals reported with the `refuse`
/// action, which is the bound's readout.
fn attachment_hits() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"region.attachments\",action=\"refuse\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The count of `region.attachment-point` refusals reported with the `refuse`
/// action, which is 671–675's readout. The case below reads the delta, so every
/// other case that drives this id takes [`bound_guard`]: without it a refusal
/// lands inside the measuring window and the delta reads high. Q478's
/// `attach_gates::the_attach_point_above_the_bound_is_refused_after_the_mask`
/// asks 200, which is 72 at 632's mask and above `LastValid`, and reads no delta;
/// `attach_replay::the_granted_section_matches_the_phlox_recording` replays the
/// script oracle's `attach` recording, whose battery attaches at `BAD`, one past
/// `LastValid`, and reads none either. Q571c's attachments-oracle replay drives
/// `region.attachments` and not this one: its cases ask points 0, 1 and 2, and
/// 129 in one reduces to 1 under both 1485–1486's append bit and 632's mask.
fn attachment_point_hits() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"region.attachment-point\",action=\"refuse\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The guard every test that drives a bound refusal takes, for either id: the
/// cases that read [`attachment_hits`] or [`attachment_point_hits`]'s delta are
/// exact only while nothing else causes a refusal of the id they read.
///
/// The counter is process-wide and `ferroan-scene`'s lib test binary runs
/// `#[test]` fns in parallel, so a test that only *causes* a refusal disturbs a
/// test that measures one: the bound's own test and the oracle replay — which
/// drives a refusal at 38 and the temp shape at 39 — can interleave with
/// `a_refused_attach_writes_neither_the_copy_nor_the_appearance_row` and read
/// the delta as two where one happened. That is not a theory here: the third
/// test landed without the guard and `the_bound_admits_the_38th_and_refuses_the_39th`
/// went red on one run of the suite and green on the next. The guard
/// serialises all of them, including Q478's `attach_gates` and `attach_replay`
/// cases, which take it from outside this file; nothing else drives either
/// id's report, and no other test module in the binary seats thirty-eight
/// attachments.
static BOUND_GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `pub(super)` because Q478's `attach_gates` and `attach_replay` cases drive the
/// point bound from outside this file and have to take the same guard.
pub(super) fn bound_guard() -> std::sync::MutexGuard<'static, ()> {
    BOUND_GUARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// --- the point-resolution chain (Q571c) --------------------------------------

/// The pure chain the frame calls, read off `AttachmentsModule.cs` 632–675:
/// every branch of the four steps and the `LastValid` bound.
#[test]
fn the_point_chain_resolves_the_way_the_pins_does() {
    let zero = [0.0f32; 3];
    let attached = [1.0f32, 2.0, 3.0];
    let absolute = [9.0f32, 8.0, 7.0];

    // 637–640: a different point zeroes the offset, so the object appears on
    // the point and not at the position it wore before.
    assert_eq!(
        crate::attachments::resolve_point(2, 1, 0, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: 2,
            pos: zero
        }),
    );
    // 644–647: the asked point equal to the saved last point restores the
    // stored position instead of zeroing it.
    assert_eq!(
        crate::attachments::resolve_point(1, 4, 1, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: 1,
            pos: attached
        }),
    );
    // 650–654 then 657–661: asking 0 falls back to the stored point, and when
    // that is also zero to the saved last point with its position.
    // 650–654 keeps the absolute position: 637's zeroing needs an asked point
    // that is neither Default nor the stored one, and an asked point of 0 is
    // Default, so the offset the chain carries out is 628's own.
    assert_eq!(
        crate::attachments::resolve_point(0, 3, 0, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: 3,
            pos: absolute
        }),
    );
    assert_eq!(
        crate::attachments::resolve_point(0, 0, 5, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: 5,
            pos: attached
        }),
    );
    // 664–669: with nothing stored and nothing saved the left hand takes it,
    // at a zero offset.
    assert_eq!(
        crate::attachments::resolve_point(0, 0, 0, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: crate::attachments::LEFT_HAND_POINT,
            pos: zero,
        }),
    );
    // 632: the mask is the caller's at 1486 and the chain's at 632, so the
    // append bit never reaches a step.
    assert_eq!(
        crate::attachments::resolve_point(0x80 | 2, 0, 0, attached, absolute),
        Ok(crate::attachments::ResolvedPoint {
            point: 2,
            pos: zero
        }),
    );
    // 671–675: the bound refuses what the four steps left above `LastValid`,
    // which is what makes the refusal reachable at all — the mask leaves 0 to
    // 127 and the stored byte reaches 255.
    assert_eq!(
        crate::attachments::resolve_point(0, 56, 0, attached, absolute),
        Err(56)
    );
    assert_eq!(
        crate::attachments::resolve_point(0, 0, 200, attached, absolute),
        Err(200)
    );
    assert_eq!(
        crate::attachments::resolve_point(127, 0, 0, attached, absolute),
        Err(127)
    );
    assert!(crate::attachments::resolve_point(55, 0, 0, attached, absolute).is_ok());
}

/// 671–675's refusal through the production path, which the chain above only
/// reaches as a pure function: a packet whose `AttachmentPoint` survives 632's
/// mask above `LastValid`, so the four fallback steps leave a point the bound
/// refuses. The pin answers it with its `LogWarning` at 673 and a false, and
/// 1489–1497 then sends nothing; Ferroan keeps that line and reports
/// `region.attachment-point` as well, because the bound is on the packet's own
/// byte and a refusal of outside input owes a readout whether or not the
/// reference leaves one.
///
/// Both halves are asserted. The counter proves the report happened; the ring
/// line proves what it carried — the configured 55 and the point 671 rejected —
/// which a hit on the wrong id, with the packet's byte instead of the resolved
/// one, or without the configured value at all would not. The last attach shows
/// the refusal wrote neither half: the same group wears at an admitted point
/// afterwards.
#[test]
fn a_point_above_last_valid_is_refused_and_reports() {
    // Q478's `attach_gates` and the replay's `granted` section both cause a
    // refusal of this same id, so the delta below is exact only under the guard.
    let _guard = bound_guard();
    let (mut scene, _feed, asked) = scene_with_worn(0);
    let rejected = crate::attachments::LAST_VALID_POINT + 1;
    let before = attachment_point_hits();
    attach_post(&mut scene, wearer(), asked, rejected);

    assert_eq!(
        scene.attachments_count(wearer()),
        0,
        "the refused point seats nothing"
    );
    assert_eq!(
        attachment_point_hits(),
        before + 1,
        "the refusal reports the id once"
    );
    assert!(
        ferroan_diag::render().contains(&format!(
            "limit region.attachment-point hard refuse configured={} observed={rejected} route=attachments",
            crate::attachments::LAST_VALID_POINT
        )),
        "the report carries the bound and the resolved point 671 rejected"
    );

    attach_post(&mut scene, wearer(), asked, 1);
    assert_eq!(
        scene.attachments_count(wearer()),
        1,
        "the refusal left the group able to wear"
    );
}

/// `HasPrivateAttachmentPoint` (467–473): the inclusive HUD range, and the two
/// points either side of it that are not private.
#[test]
fn the_private_hud_range_is_the_pins_inclusive_one() {
    assert!(crate::attachments::is_private_attachment_point(31));
    assert!(crate::attachments::is_private_attachment_point(38));
    assert!(!crate::attachments::is_private_attachment_point(30));
    assert!(!crate::attachments::is_private_attachment_point(39));
    assert!(!crate::attachments::is_private_attachment_point(1));
}

// --- the wear itself (Q571c) -------------------------------------------------

/// The plain wear: a packet at Chest seats the group the wearer owns, writes
/// the registry and the list, gives the root the wearer's local id as its
/// parent and clears the temporary-on-rez bit 1180 asks for.
#[test]
fn a_packet_at_chest_wears_the_groups_own_root() {
    let (mut scene, feed, _save) = one_group_scene();
    let root_uuid = Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551);
    let local = root_of_uuid(&scene, root_uuid);
    assert_ne!(
        root_part(&scene, local).flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "the group carries 1180's bit before the call"
    );
    drain(&feed);

    attach_post(&mut scene, wearer(), local, 1);

    assert!(scene.presences[&wearer()].attachments.holds(local));
    assert!(scene.objects.is_attachment(local), "the group-side mark");
    assert_eq!(
        scene.objects.attachment_point(local),
        1,
        "the root wears Chest"
    );
    let part = root_part(&scene, local);
    assert_eq!(
        part.parent_id,
        scene.viewers[&wearer()].local_id,
        "1144 gives the root the wearer's local id"
    );
    assert_eq!(
        part.flags & crate::prim_flags::TEMPORARY_ON_REZ,
        0,
        "1180 clears the bit"
    );
    assert_eq!(scene.attachments_count(wearer()), 1);
}

/// The refusals that send nothing, and the one that sends the pin's alert.
/// 1489–1497 does nothing when `AttachObject` answers false, so only 1479–1483's
/// take refusal leaves a packet.
#[test]
fn the_refusals_send_nothing_but_the_take_alert() {
    // The module's gate (1456–1457).
    let (mut scene, feed, _save) = one_group_scene();
    install_attach_module(&mut scene, attach_config(false, true));
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    drain(&feed);
    attach_post(&mut scene, wearer(), local, 1);
    assert!(!scene.presences[&wearer()].attachments.holds(local));
    assert!(
        alerts_of(&feed).is_empty(),
        "the disabled gate sends nothing"
    );

    // An id the scene holds no part for (1473–1475), which logs nothing.
    let (mut scene, feed, _save) = one_group_scene();
    drain(&feed);
    attach_post(&mut scene, wearer(), 1000, 1);
    assert_eq!(scene.attachments_count(wearer()), 0, "nothing is worn");
    assert!(alerts_of(&feed).is_empty(), "a missing part sends nothing");

    // A group already worn is not takeable in the Enforce mode this scene runs
    // (1973–1975), so the refusal lands before 684's duplicate test and sends
    // the one alert 1481 names. The other two modes are the next case's.
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    drain(&feed);
    attach_post(&mut scene, wearer(), local, 1);
    assert!(alerts_of(&feed).is_empty(), "the first wear sends no alert");
    attach_post(&mut scene, wearer(), local, 1);
    assert_eq!(
        alerts_of(&feed),
        vec!["You don't have sufficient permissions to attach this object"],
        "the second wear is refused with the pin's alert"
    );
    assert_eq!(scene.attachments_count(wearer()), 1, "still one worn");
}

/// 1479's gate answers through the installed permission module, so the alert it
/// sends answers with it (Q876). `PermissionsModule.CanTakeObject` returns
/// `m_bypassPermissionsValue` at 1967, ahead of the `sog.IsAttachment` refusal
/// at 1974, and `Scene.Permissions.CanTakeObject` with no handler registered
/// answers true (`Scene.Permissions.cs` 339). A region running either therefore
/// takes the group with no alert from 1481, and what stops the second wear is
/// `AttachObject`'s duplicate refusal at 683–691, which logs nothing. Enforce
/// keeps the alert, because there 1974 answers false ahead of the owner arm at
/// 1977. The wearer is the owner in all three, so the case is not about
/// ownership: it is about which module answers, and the alert is the only thing
/// that differs.
#[test]
fn the_take_alert_follows_the_installed_permission_module() {
    for (mode, alerts) in [
        (PermissionMode::Enforce, 1usize),
        (PermissionMode::Bypass, 0usize),
        (PermissionMode::NoModule, 0usize),
    ] {
        let (mut scene, feed, _save) = one_group_scene();
        let local = root_of_uuid(
            &scene,
            Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
        );
        scene.permission_mode = mode;
        drain(&feed);
        attach_post(&mut scene, wearer(), local, 1);
        assert_eq!(
            scene.attachments_count(wearer()),
            1,
            "the first wear seats, {mode:?}"
        );
        assert!(
            alerts_of(&feed).is_empty(),
            "no alert on the first wear, {mode:?}"
        );
        let armed = scene
            .appearance
            .get(&wearer())
            .and_then(|timing| timing.save);

        attach_post(&mut scene, wearer(), local, 1);

        assert_eq!(
            alerts_of(&feed).len(),
            alerts,
            "{mode:?}: 1967's bypass answer and the facade's true skip the alert, \
             and only Enforce reaches 1974's refusal of a worn group"
        );
        assert_eq!(
            scene.attachments_count(wearer()),
            1,
            "the duplicate refusal at 683–691 holds in every mode, {mode:?}"
        );
        assert_eq!(
            scene
                .appearance
                .get(&wearer())
                .and_then(|timing| timing.save),
            armed,
            "a refused second wear arms no save, {mode:?}"
        );
    }
}

/// 1479–1483's gate answering false, which the already-worn case above cannot
/// reach: that one is refused inside `CanTakeObject` at 1973–1975, ahead of the
/// owner arm at 1977, and what answers false here is the requester. Both refusals
/// are read in one place since Q876 removed `client_on_object_attach`'s own
/// `IsAttachment` pre-check — 1479 asks the installed module, whose bypass answer
/// at 1967 precedes 1974 — so the gate below is the only reader of the flag.
/// The pin's `CanTakeObject`
/// (1964–2003) gives the owner 1977–1978 and a god 1980–1981 unconditionally, and
/// past those the first test the stranger meets is the transfer test at
/// 1983–1984, which `ActionPermissions::allows` mirrors: the fixture group is a
/// `blank_part`, whose `owner_mask` and `base_mask` are both zero, so
/// `LinksetPermissions::from_parts` (`client_flags.rs`) forces `Transfer`
/// and then strips it against `base_mask & PERM_ALL_EFFECTIVE`, leaving
/// `effective_owner` 0 and no transfer right to pass. 1984 returns, so the
/// friend arm at 1986–1987 and the group arm at 1989–2001 are never reached,
/// whether or not the stranger holds a grant or a membership. The method's own arms
/// are Q212's take tests and this row does not repeat them; what only this case
/// witnesses is the handler's half — that it reaches the gate at all, that a
/// false answer leaves the group unworn and tells the owner nothing, and that
/// the alert it does send is the one 1481 names.
#[test]
fn a_stranger_is_refused_at_the_gate_and_the_owner_is_told_nothing() {
    let (mut scene, owner_feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    let stranger = other_agent(0x52);
    let stranger_feed = seat_viewer(&mut scene, stranger);
    // The refusal is only a witness if the group is unworn before the call and
    // the requester is a viewer the gate can read, so both are asserted here and
    // not assumed from the refusal.
    assert!(
        !scene.objects.is_attachment(local),
        "the group starts unworn, so 1974 does not answer first"
    );
    assert!(
        scene.presences.contains_key(&stranger),
        "the stranger is seated, so 1465–1470 does not answer first"
    );
    drain(&owner_feed);
    drain(&stranger_feed);

    attach_post(&mut scene, stranger, local, 1);

    assert!(
        !scene.objects.is_attachment(local),
        "the group stays where it is"
    );
    assert_eq!(
        scene.attachments_count(stranger),
        0,
        "the requester wears nothing"
    );
    assert_eq!(
        scene.attachments_count(wearer()),
        0,
        "and neither does the owner, who never asked"
    );
    assert_eq!(
        alerts_of(&stranger_feed),
        vec!["You don't have sufficient permissions to attach this object"],
        "the gate answered false and 1481's alert is the one it sent"
    );
    assert!(
        alerts_of(&owner_feed).is_empty(),
        "the refusal goes to the requester and not to the owner"
    );
}

/// A group an avatar sits on is not attachable (619–626): the count is above
/// zero, the request is refused and the group stays where it is.
#[test]
fn a_sat_group_is_refused() {
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    let sitter = other_agent(9);
    seat_viewer(&mut scene, sitter);
    // The sitter takes a seat on the group's own root, which is what
    // `GetSittingAvatarsCount` (6777–6781) counts and `sitting_roots`
    // resolves to the group.
    let root_uuid = Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551);
    scene.sit_request(sitter, root_uuid, [0.0, 0.0, 0.0]);
    drain(&feed);
    // The refusal is only a witness if the count it reads is above zero, so
    // the seat is asserted before the call and not assumed from the refusal.
    assert!(
        scene.sitting_roots().contains(&local),
        "the sitter is on the group, which is what 6777–6781 counts"
    );

    attach_post(&mut scene, wearer(), local, 1);

    assert!(
        !scene.presences[&wearer()].attachments.holds(local),
        "a sat group is refused at 619–626"
    );
    assert_eq!(scene.attachments_count(wearer()), 0);
}

/// `AttachmentsModule.cs` 1368–1374's failure cleanup, which the rez path
/// reaches when the seat answers false (`Scene::lift_failed_attachment`): the
/// group leaves the wearer's list and the scene, and neither step logs — the
/// `LogWarning` at 1315 and 1319 is for the `RezObject` that answered null at
/// 1311, not for a seat that refused. (Q571e)
///
/// The cleanup is called on a group the seat has already taken rather than
/// reached through a refusal, because every refusal the seat can make reports a
/// bound and `region.attachment-point`'s ring line is held once a minute by
/// `ferroan_diag::RATE_INTERVAL` on a key that does not name the agent: a second
/// driver of that id in this binary would suppress the line
/// `a_point_above_last_valid_is_refused_and_reports` reads, which is that
/// bound's witness. 683–691's duplicate logs nothing but is unreachable from a
/// rez, because the plan's `reset_ids` gives every rezzed part a random uuid
/// (`SceneObjectGroup.ResetIDs` 3971–3983). What the call finds is therefore the
/// state 1368 itself finds: seated, worn, and about to be lifted.
#[test]
fn a_refused_seat_lifts_the_group_and_leaves_the_scene() {
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );

    attach_post(&mut scene, wearer(), local, 1);
    drain(&feed);
    assert_eq!(
        scene.attachments_count(wearer()),
        1,
        "the seat took the group, which is what 1371 lifts"
    );
    assert!(scene.objects.view(local).is_some());

    scene.lift_failed_attachment(wearer(), local);

    assert!(
        !scene.presences[&wearer()].attachments.holds(local),
        "1371's `RemoveAttachment` takes it off the wearer's list"
    );
    assert_eq!(scene.attachments_count(wearer()), 0);
    assert!(
        scene.objects.view(local).is_none(),
        "1372's delete takes the group out of the scene"
    );
}

// --- wear against add (Q571c) ------------------------------------------------

/// Two groups already worn at Chest, through the production seat, so the
/// fixture does not depend on the attach path's own ordering.
fn second_item() -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_00a2)
}

fn two_worn_at_chest(
    wear_replaces_all: bool,
    second_from_item: Uuid,
) -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
    u32,
    u32,
    u32,
) {
    let first = 0x1111_1111_2222_4333_8444_5555_5555_5551;
    let second = 0x1111_1111_2222_4333_8444_5555_5555_5553;
    let third = 0x1111_1111_2222_4333_8444_5555_5555_5555;
    let (mut scene, feed, save) = attach_scene(vec![
        attach_group(first, worn_item()),
        attach_group(second, second_from_item),
        attach_group(third, worn_item()),
    ]);
    if !wear_replaces_all {
        install_attach_module(&mut scene, attach_config(true, false));
    }
    let a = root_of_uuid(&scene, Uuid::from_u128(first));
    let b = root_of_uuid(&scene, Uuid::from_u128(second));
    assert!(scene.add_attachment(wearer(), a, 1).is_some());
    assert!(scene.add_attachment(wearer(), b, 1).is_some());
    let c = root_of_uuid(&scene, Uuid::from_u128(third));
    (scene, feed, save, a, b, c)
}

/// The append bit (1485–1486) splits off and `doRemCheck` (679) goes false, so
/// the groups already at the point stay and all three are worn.
#[test]
fn the_append_bit_keeps_the_groups_already_at_the_point() {
    let (mut scene, _feed, _save, a, b, c) = two_worn_at_chest(true, second_item());
    attach_post(&mut scene, wearer(), c, 1 | 0x80);
    assert_eq!(scene.attachments_count(wearer()), 3, "all three are worn");
    assert_eq!(scene.objects.attachment_point(a), 1);
    assert_eq!(scene.objects.attachment_point(b), 1);
    assert_eq!(scene.objects.attachment_point(c), 1);
}

/// 692–700 with `WearReplacesAll` on: every group at the point leaves, and the
/// new one is the only one left.
#[test]
fn wear_replaces_all_lifts_every_group_at_the_point() {
    let (mut scene, _feed, _save, a, b, c) = two_worn_at_chest(true, second_item());
    attach_post(&mut scene, wearer(), c, 1);
    assert_eq!(scene.attachments_count(wearer()), 1, "the two left");
    assert_eq!(scene.objects.attachment_point(c), 1);
    assert!(!scene.objects.is_attachment(a), "the first left");
    assert!(!scene.objects.is_attachment(b), "the second left");
}

/// 697–698 with the option off: the check stops at the first match, so the
/// first group at the point leaves and the second stays worn. Which one is
/// first is the seat order — 681's `attachments_of` reads
/// [`AttachmentList::snapshot`], which clones the list the seat appended to, so
/// the group seated first is the one 697 stops on — and both groups carry an
/// item id, so 720's guard lifts the one it stops on.
///
/// The two ends are named rather than joined by a disjunction. The count above
/// already rules out lifting neither or both, but a disjunction also holds when
/// the check stops at the wrong end and lifts the second group instead, which is
/// the one wrong implementation this test exists to catch.
#[test]
fn wear_without_replaces_all_lifts_only_the_first() {
    let (mut scene, _feed, _save, a, b, c) = two_worn_at_chest(false, second_item());
    attach_post(&mut scene, wearer(), c, 1);
    assert_eq!(scene.attachments_count(wearer()), 2, "one left, one stays");
    assert!(
        !scene.presences[&wearer()].attachments.holds(a),
        "697–698 stopped at the first match, so the first left the list"
    );
    assert!(
        scene.presences[&wearer()].attachments.holds(b),
        "the second stayed worn"
    );
    assert!(
        !scene.objects.is_attachment(a),
        "and it left the registry mark, which is what makes the bound and every reader agree"
    );
    assert!(
        scene.objects.is_attachment(b),
        "the second still carries the mark"
    );
}

/// 720's guard: a wear-replaced group whose item id is zero is a temp
/// attachment, and the pin lifts nothing — so the count grows past the bound
/// rather than the slot freeing. Ferroan mirrors the guard and not the outcome.
#[test]
fn a_temp_group_at_the_point_is_not_lifted() {
    let (mut scene, _feed, _save, a, b, c) = two_worn_at_chest(true, Uuid::nil());
    // `a` carries an item id and `_b` does not, so of the two at the point
    // only `a` is lifted and `b` stays worn.
    attach_post(&mut scene, wearer(), c, 1);
    assert!(
        !scene.objects.is_attachment(a),
        "the group with an item id left"
    );
    assert!(
        scene.presences[&wearer()].attachments.holds(b),
        "the temp group stayed, as 720's guard leaves it"
    );
    assert_eq!(scene.attachments_count(wearer()), 2);
}

/// [`attach_group`]'s box with the owner masks the take tests give their own
/// box (`frame.rs`'s `part` helper, 73120–73129): a `blank_part` carries none,
/// and 1198–1202's copy leg narrows the group's `NextOwnerMask` off these
/// (`crate::take::copy_next_owner_mask`, which is the pin's 538–544). They used
/// to decide admission as well: the copy ran through `derez_objects`'
/// `can_take`, whose `CanTakeCopyObject` arm needs `PERM_COPY` in the effective
/// owner mask, so a group the packet could not copy answered the same "no job"
/// as one that needed no copy. Q571g closed that — the pin tests nothing on the
/// attachment copy, so the leg asks with [`crate::take::DerezGate::None`] and a
/// `blank_part` group copies too — but both arms below still use this shape and
/// differ in nothing but the item id, and the snapshot above still reads the
/// masks. They are set here and not in [`attach_group`] because twenty-odd cases
/// read that fixture's plain part. `pub(super)` because Q512's
/// `attach_copy_handoff` wears and drops the same shape through the same two
/// doors, and a case that rebuilt the masks would be reading its own copy of
/// them and not this fixture's.
pub(super) fn copyable_group(uuid_tail: u128, from_item: Uuid) -> crate::ObjectGroup {
    use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_MOVE, PERM_TRANSFER};
    let mut group = attach_group(uuid_tail, from_item);
    for part in &mut group.parts {
        part.last_owner_id = wearer();
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.everyone_mask = 0;
    }
    group
}

/// 725–726's two legs, read off what each one writes rather than off a slot
/// count. A group the packet carries no item id for is a temp attachment, and
/// 1198–1202's `CopyToInventory(DeRezAction.TakeCopy, …)` sends the job and no
/// appearance row; one that carries an item id needs no copy and goes to 1414's
/// appearance write instead, so no job is posted and the row lands.
///
/// Both legs run before 728's seat, so the group is not yet an attachment when
/// `derez_objects` reads `facts.attachment` and admits it. Each arm reads the
/// other leg's write too, so neither half of the comparison rests on an absence
/// alone: the job's own action, taker, destination and admitted root witness the
/// temp arm, and the appearance row witnesses the worn one. The refusal case at
/// the bound measures the slot not moving and says why; this is the admitted
/// case, where it must move.
#[test]
fn the_copy_leg_posts_a_take_copy_job_only_for_a_group_with_no_item_id() {
    for (from_item, expects_job) in [(Uuid::nil(), true), (worn_item(), false)] {
        let label = if from_item.is_nil() {
            "temp, no item id"
        } else {
            "carrying an item id"
        };
        let uuid = 0x1111_1111_2222_4333_8444_5555_5555_5551;
        let (mut scene, feed, _save) = attach_scene(vec![copyable_group(uuid, from_item)]);
        let local = root_of_uuid(&scene, Uuid::from_u128(uuid));
        drain(&feed);

        attach_post(&mut scene, wearer(), local, 1);
        assert!(
            scene.objects.is_attachment(local),
            "the attach was admitted, {label}"
        );

        let posted = scene
            ._take_hold
            .as_mut()
            .expect("the hold channel")
            .try_recv()
            .ok();
        match posted {
            Some(job) => {
                assert!(expects_job, "a take job was posted, {label}");
                assert_eq!(
                    job.action,
                    crate::take::DerezAction::TakeCopy,
                    "1198–1202's action is the take-copy, {label}"
                );
                assert_eq!(job.agent, wearer(), "the taker is the wearer, {label}");
                assert_eq!(
                    job.destination,
                    Uuid::nil(),
                    "the packet's own zero; the worker overrides it, {label}"
                );
                assert_eq!(job.groups.len(), 1, "one admitted root, {label}");
                assert_eq!(
                    job.groups[0].parts[0].uuid,
                    Uuid::from_u128(uuid),
                    "the admitted root is the group the packet asked for, {label}"
                );
            }
            None => assert!(
                !expects_job,
                "no take job was posted, {label}: 1414's appearance leg took it instead"
            ),
        }

        let record = scene.presences[&wearer()]
            .appearance_attachments
            .get_attachment_for_item(from_item);
        assert_eq!(
            record.is_some(),
            !expects_job,
            "1414's appearance row is the item-id leg's alone, {label}"
        );
        if let Some(record) = record {
            assert_eq!(record.point, 1, "the point the chain resolved, {label}");
        }
    }
}

// --- the bound (Q571c) -------------------------------------------------------

/// A scene with `count` groups already worn at Chest, seated through the
/// production door so the fixture does not depend on the attach path.
fn scene_with_worn(count: usize) -> (Scene, Arc<ViewerFeed>, u32) {
    let mut groups = Vec::with_capacity(count + 1);
    let mut uuids = Vec::with_capacity(count + 1);
    for index in 0..count {
        let uuid = 0x2111_1111_2222_4333_8444_5555_5555_0000 + u128::from(index as u32) * 4;
        uuids.push(uuid);
        groups.push(attach_group(uuid, Uuid::nil()));
    }
    let asked = 0x2111_1111_2222_4333_8444_5555_ffff_0000;
    uuids.push(asked);
    groups.push(attach_group(asked, worn_item()));
    let (scene, feed, _save) = attach_scene(groups);
    for (index, uuid) in uuids.iter().enumerate().take(count) {
        let local = root_of_uuid(&scene, Uuid::from_u128(*uuid));
        assert!(
            scene.add_attachment(wearer(), local, 2).is_some(),
            "the pre-worn group {index} seated at point 2"
        );
    }
    assert_eq!(scene.attachments_count(wearer()), count);
    let asked_local = root_of_uuid(&scene, Uuid::from_u128(asked));
    (scene, feed, asked_local)
}

/// The bound's shape at the counts the row names, through the production path:
/// 37 worn at another point leaves room for the 38th, and the 39th is refused
/// with the readout and lands nothing.
#[test]
fn the_bound_admits_the_38th_and_refuses_the_39th() {
    // Both deltas below are read off a process-wide counter, and the oracle
    // replay drives refusals of its own; the guard is what makes them exact.
    let _guard = bound_guard();
    let (mut scene, _feed, asked) = scene_with_worn(37);
    let before = attachment_hits();
    attach_post(&mut scene, wearer(), asked, 1);
    assert_eq!(
        scene.attachments_count(wearer()),
        38,
        "37 plus the admitted"
    );
    assert_eq!(
        attachment_hits(),
        before,
        "the admitted one reports nothing"
    );

    let (mut scene, _feed, asked) = scene_with_worn(38);
    let before = attachment_hits();
    attach_post(&mut scene, wearer(), asked, 1);
    assert_eq!(scene.attachments_count(wearer()), 38, "the 39th is refused");
    assert_eq!(attachment_hits(), before + 1, "the refusal reports the id");
}

/// The bound's in-lock re-test, which is the row's decided point: two attaches
/// racing for the last place, both reading a count below the bound at 703, and
/// the bound holding anyway because the append re-reads the list inside the
/// lock. The pin's pre-lock snapshot can admit both; Ferroan refuses the second
/// and reports `region.attachments`.
#[test]
fn two_attaches_racing_for_the_last_place_leave_the_bound_holding() {
    let list = Arc::new(AttachmentList::default());
    for index in 0..37 {
        list.add(PresenceAttachment {
            root_local_id: index + 1,
            uuid: Uuid::from_u128(u128::from(index) + 1),
            point: 1,
        });
    }
    assert_eq!(list.count(), 37);

    // Both racers take the pin's pre-lock snapshot at 37, which is under the
    // bound, and both then reach the append. One wins the lock; the other
    // re-reads 38 inside it and is refused.
    let first = Arc::clone(&list);
    let second = Arc::clone(&list);
    let (admitted_a, admitted_b) = std::thread::scope(|scope| {
        let a = scope.spawn(move || first.add_within(seat(1000), MAX).is_ok());
        let b = scope.spawn(move || second.add_within(seat(1001), MAX).is_ok());
        (
            a.join().expect("the first racer"),
            b.join().expect("the second racer"),
        )
    });
    assert_ne!(admitted_a, admitted_b, "exactly one racer is admitted");
    assert_eq!(list.count(), 38, "the bound holds at 38");

    // A third arrival is refused on the re-read alone, with the count the lock
    // found and not one it inferred.
    assert_eq!(list.add_within(seat(1002), MAX), Err(38));
}

/// Thirty-eight temp groups worn at Chest and a thirty-ninth asked at the same
/// point with `WearReplacesAll` on — the shape [TB408](../../../../../docs/tranquillity-bugs/tb408-a-temp-attachment-at-the-point-is-counted-but-not-lifted.md)
/// records and `attach-bound-temp-at-point-exceeds-38` captures at the pin,
/// where the mirror reads 38 − 38 = 0 because the wear-replace set collected
/// all of them, 720's guard lifts none because a temp group carries no item id,
/// and the pin's 1152 then makes the list 39. Ferroan refuses at the seat.
///
/// The refusal has to leave the wearer's inventory and the appearance record
/// alone as well, and 725–726 runs *before* the seat: it runs `derez_objects`
/// with a TakeCopy action for a group with no item id, and writes an appearance
/// row and arms the save for one with, and neither can be taken back once the
/// seat has refused. Both legs are read here, because a refusal that wrote the
/// root and then refused was the defect `edd1e29928` closed and this is its
/// other half.
///
/// Measured before the fix, one leg per run on this same scene: the item-id leg
/// failed at "no appearance row was written, with an item id" and the temp leg
/// at "no save is armed behind a refusal, temp", each after the count and the
/// worn mark had already answered correctly. The feed reading below was never
/// reached on either leg before the fix, so it is asserted of the fixed path
/// and not quoted from a failure. The take slot is not asserted at all: the
/// temp leg's slot count was measured not to move across the refused attach,
/// which makes that reading a witness of nothing rather than of the job, and
/// Q212's take tests carry the job itself.
#[test]
fn a_refused_attach_writes_neither_the_copy_nor_the_appearance_row() {
    // This test causes two refusals of the id the bound's own test measures, so
    // it takes the guard even though it reads no delta.
    let _guard = bound_guard();
    for asked_from_item in [Uuid::nil(), worn_item()] {
        let (mut scene, feed, _save, asked) = scene_at_the_bound(asked_from_item);
        let label = if asked_from_item.is_nil() {
            "temp"
        } else {
            "with an item id"
        };
        drain(&feed);
        attach_post(&mut scene, wearer(), asked, 1);

        assert_eq!(
            scene.attachments_count(wearer()),
            38,
            "the thirty-ninth is refused, {label}"
        );
        assert!(
            !scene.objects.is_attachment(asked),
            "and it is not marked worn, {label}"
        );
        assert!(
            scene.presences[&wearer()]
                .appearance_attachments
                .get_attachment_for_item(asked_from_item)
                .is_none(),
            "no appearance row was written, {label}"
        );
        assert!(
            !scene
                .appearance
                .get(&wearer())
                .is_some_and(|timing| timing.save.is_some()),
            "no save is armed behind a refusal, {label}"
        );
        assert!(
            packets_of(&feed).is_empty(),
            "and nothing left the feed, {label}"
        );
    }
}

/// Thirty-eight temp groups at Chest and one more group to ask for, the last
/// carrying `asked_from_item` so the test can reach both of 725's legs: the
/// take-copy one at a nil item id and the appearance one at a set one.
fn scene_at_the_bound(
    asked_from_item: Uuid,
) -> (
    Scene,
    Arc<ViewerFeed>,
    tokio::sync::mpsc::Receiver<AppearanceSave>,
    u32,
) {
    let mut groups = Vec::with_capacity(39);
    let mut uuids = Vec::with_capacity(39);
    for index in 0..38 {
        let uuid = 0x3333_3333_4444_5555_6666_7777_7777_0000 + u128::from(index as u32) * 4;
        uuids.push(uuid);
        // Temp: no item id, which is what 720's guard and TB408 turn on.
        groups.push(attach_group(uuid, Uuid::nil()));
    }
    let asked = 0x3333_3333_4444_5555_6666_7777_ffff_0000;
    uuids.push(asked);
    groups.push(attach_group(asked, asked_from_item));
    let (scene, feed, save) = attach_scene(groups);
    for (index, uuid) in uuids.iter().enumerate().take(38) {
        let local = root_of_uuid(&scene, Uuid::from_u128(*uuid));
        assert!(
            scene.add_attachment(wearer(), local, 1).is_some(),
            "the pre-worn temp group {index} seated at Chest"
        );
    }
    assert_eq!(scene.attachments_count(wearer()), 38);
    let asked_local = root_of_uuid(&scene, Uuid::from_u128(asked));
    (scene, feed, save, asked_local)
}

const MAX: usize = crate::attachments::MAX_AGENT_ATTACHMENTS;

fn seat(root: u32) -> PresenceAttachment {
    PresenceAttachment {
        root_local_id: root,
        uuid: Uuid::from_u128(u128::from(root)),
        point: 1,
    }
}

// --- what the other viewers see, and what is saved (Q571c) -------------------

/// 1156–1169: a private HUD leaves the awareness of every other client, and
/// the wearer is not among them. A body point is not private, so no kill goes
/// out at all.
#[test]
fn a_private_hud_is_killed_for_every_client_but_the_wearer() {
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    let watcher = other_agent(5);
    let watcher_feed = seat_viewer(&mut scene, watcher);
    drain(&feed);
    drain(&watcher_feed);

    attach_post(&mut scene, wearer(), local, 31);

    assert_eq!(
        kills_of(&watcher_feed),
        vec![local],
        "the other client is told"
    );
    assert!(kills_of(&feed).is_empty(), "the wearer is not");

    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    let watcher_feed = seat_viewer(&mut scene, other_agent(6));
    drain(&feed);
    drain(&watcher_feed);
    attach_post(&mut scene, wearer(), local, 1);
    assert!(
        kills_of(&watcher_feed).is_empty(),
        "Chest is not a HUD point"
    );
}

/// 1138–1142's per-part `RemoveFromPhysics`: a worn group has no `PhysActor` to
/// simulate, and `StoredScene::physics_prims`'s attachment refusal is where the
/// frame's next sync pass finds that out — it answers no prims for the root, so
/// the pass over the dirty mark `attach_to_agent` leaves removes the bodies the
/// group had instead of keeping a HUD simulated.
///
/// Read three times, because a refusal that answered empty for every root would
/// pass the middle reading alone: the fixture group's bodies first, the worn
/// group's emptiness second, and the ground detach's bodies back third, which is
/// the `ApplyPhysics` (882) half of the same fact and the one that says the
/// refusal is about the registry entry and not about the group.
#[test]
fn a_worn_group_answers_no_prims_and_a_drop_puts_them_back() {
    let (mut scene, _feed, _save) = one_group_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));
    let before = scene.objects.physics_prims(local);
    assert!(
        !before.is_empty(),
        "the fixture group has bodies to remove, or the reading below proves nothing"
    );

    attach_post(&mut scene, wearer(), local, 1);
    assert!(scene.objects.is_attachment(local), "the group is worn");
    assert!(
        scene.objects.physics_prims(local).is_empty(),
        "and a worn group answers no prims for the sync pass"
    );

    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );
    assert!(
        !scene.objects.is_attachment(local),
        "the ground detach lifted the registry entry"
    );
    assert_eq!(
        scene.objects.physics_prims(local).len(),
        before.len(),
        "and the drop put the bodies back"
    );
}

/// 1414 and 1415–1421: the appearance record carries the point the chain
/// resolved and the group's item id, and the save queue is armed behind the
/// `changed` answer. The asset is nil, because the scene holds no inventory
/// rows to read `AssetID` from (1409).
#[test]
fn the_wear_writes_the_appearance_record_and_arms_the_save() {
    let (mut scene, _feed, save_rx) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    attach_post(&mut scene, wearer(), local, 1);
    let record = scene.presences[&wearer()]
        .appearance_attachments
        .get_attachment_for_item(worn_item())
        .expect("the appearance record carries the worn item");
    assert_eq!(record.point, 1, "the point the chain resolved");
    assert_eq!(record.item, worn_item());
    assert!(record.asset.is_nil(), "the scene holds no inventory rows");
    let _ = save_rx;
    assert!(
        scene
            .appearance
            .get(&wearer())
            .is_some_and(|timing| timing.save.is_some()),
        "the save queue is armed behind the changed answer"
    );
}

/// 1175's schedule, witnessed on both audiences: a group the wearer now wears is
/// offered a **full** update on its root and on every child, and nothing terse.
/// 1149 set `IsAttachment` before 1175 ran, and `SceneObjectPart.ScheduleUpdate`
/// (3471–3505) ORs `FullUpdate` into the word of every part whose group is an
/// attachment, so the pin's terse branch is not reached here and a child of a
/// worn group is sent in full. The ground detach's 902–903 schedules the root in
/// full and the group terse, and `frame/tests/detach.rs` witnesses that one;
/// taking the attach's schedule for the detach's is the wrong implementation this
/// test exists to catch, and so is reversing the two kinds.
///
/// The oracle records no scheduled updates for either shape to compare against,
/// so the part each offer names is the whole of the witness. Both audiences are
/// read because `offer_edit` walks every open viewer, and a schedule that reached
/// only the wearer would still pass a one-feed reading.
#[test]
fn an_attach_offers_a_full_update_for_the_root_and_every_child() {
    let (mut scene, feed, _save) = one_group_scene();
    let root = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));
    let (_, parts) = scene
        .objects
        .group_parts(root)
        .expect("the admitted group's parts");
    let child = parts
        .iter()
        .map(|part| part.local_id)
        .find(|id| *id != root)
        .expect("the group's child");
    let watcher_feed = seat_viewer(&mut scene, other_agent(7));

    // The seat's own offers leave first, so what is read below is the attach's.
    feed.begin_update_pass();
    let _ = offers_of(&feed);
    watcher_feed.begin_update_pass();
    let _ = offers_of(&watcher_feed);

    attach_post(&mut scene, wearer(), root, 1);
    assert!(scene.objects.is_attachment(root), "the group is worn");

    for (who, audience) in [("the wearer", &feed), ("the second client", &watcher_feed)] {
        let (full, terse) = offers_of(audience);
        assert_eq!(
            full,
            vec![root, child],
            "1175 offers {who} both parts, root first as the pin schedules it"
        );
        assert!(
            terse.is_empty(),
            "{who} is offered no terse update: an attachment's child goes in full"
        );
    }
}

/// The same schedule on a one-prim group: the root is the whole group, so the
/// offer is the root's alone and the child walk has nothing to carry. What it
/// cannot witness is a duplicate root offer — the pin schedules `RootPart` and
/// then every part that is not it (`SceneObjectGroup.cs` 4107–4114), so the
/// filter excludes the root, and were it not, the update word would swallow the
/// repeat: `ViewerFeed::offer_full` enqueues into a bitmask
/// and answers false for a part already scheduled. A repeated offer is
/// therefore not observable on the wire in either shape, and the mutation that
/// reverses the filter reddens the two-prim test below by losing the child, not
/// by gaining a second root.
#[test]
fn a_single_prim_attach_offers_its_root_alone() {
    let tail = 0x1111_1111_2222_4333_8444_5555_5555_5557u128;
    let (mut scene, feed, _save) = attach_scene(vec![single_prim_group(tail, worn_item())]);
    let root = root_of_uuid(&scene, Uuid::from_u128(tail));
    let (_, parts) = scene
        .objects
        .group_parts(root)
        .expect("the admitted group's parts");
    assert_eq!(
        parts.len(),
        1,
        "the group is one prim, or this proves nothing"
    );

    feed.begin_update_pass();
    let _ = offers_of(&feed);

    attach_post(&mut scene, wearer(), root, 1);

    let (full, terse) = offers_of(&feed);
    assert_eq!(full, vec![root], "the root is the whole group");
    assert!(terse.is_empty(), "and there is no child to offer");
}

/// The default group seated at the point it already carries, at a position the
/// wear can write. 637–640 zeroes the offset when the asked point differs from
/// the stored one, so a group worn at a point it has never worn is worn at the
/// origin, and a position leg on it witnesses nothing. `Shape.State` is the
/// group's stored point (`SceneObjectGroup.cs` 450–457) and the group position
/// is what 628 reads as `group.AbsolutePosition`.
fn seated_group() -> crate::ObjectGroup {
    let mut group = attach_group(ATTACH_TEST_TAIL, worn_item());
    group.parts[0].shape.state = 1;
    group.parts[0].group_position = [128.0, 128.0, 26.0];
    group
}

/// The default group's two local ids and its two live parts, resolved through
/// the scene rather than assumed, as `an_attach_offers_a_full_update_for_the_root_and_every_child`
/// resolves them.
fn worn_pair(scene: &Scene) -> (u32, u32, Arc<crate::ObjectPart>, Arc<crate::ObjectPart>) {
    let root = root_of_uuid(scene, Uuid::from_u128(ATTACH_TEST_TAIL));
    let (_, parts) = scene
        .objects
        .group_parts(root)
        .expect("the admitted group's parts");
    let child = parts
        .iter()
        .map(|part| part.local_id)
        .find(|id| *id != root)
        .expect("the group's child");
    (root, child, root_part(scene, root), root_part(scene, child))
}

/// The scheduled full update a worn group leaves with. The root's parent word
/// is the wearer's local id, its state byte is Chest's point nibble-swapped and
/// it carries the `AttachItemID` name-value naming the group's item id; the
/// child takes the same state byte, the root's local id as its parent and no
/// name-value (`LLClientView.cs` 7682–7687, 7690–7691, 7715, 7731).
///
/// `attach_root_writes` writes the wear offset to `AttachedPos` and
/// `GroupPosition` together, as `AttachmentsModule.cs` 1147–1148 does, so the
/// root's position below witnesses the root arm of `RelativePosition` against
/// the member arm and not the two root fields' difference. The unit leg in
/// `prim_update` carries that difference, in the state `UpdateGroupPosition`
/// leaves (`SceneObjectGroup.cs` 5861–5863).
#[test]
fn a_worn_root_leaves_its_block_with_the_wearer_as_its_parent() {
    let (mut scene, feed, _save) = attach_scene(vec![seated_group()]);
    let (root, child, _, _) = worn_pair(&scene);
    // The seat's own offers leave first, so what is read below is the wear's.
    feed.begin_update_pass();
    let _ = offers_of(&feed);

    attach_post(&mut scene, wearer(), root, 1);

    let (_, _, worn_root, worn_child) = worn_pair(&scene);
    let blocks = wire_blocks_of(&feed, wearer());
    assert_eq!(blocks.len(), 2, "root first, as the pin schedules it");
    assert_eq!(blocks[0].0, root);
    assert_eq!(blocks[1].0, child);
    let wearer_local = scene.viewers[&wearer()].local_id;
    assert_eq!(
        blocks[0].1.parent_id, wearer_local,
        "1144 gives the root the wearer's local id, and 7731 sends that word"
    );
    assert_eq!(blocks[0].1.state, 0x10, "Chest is point 1, nibble-swapped");
    assert_eq!(
        blocks[0].1.name_value,
        format!("AttachItemID STRING RW SV {}\0", worn_item()).as_bytes(),
        "7682–7687 names FromItemID on a worn root"
    );
    assert_eq!(blocks[0].1.position, worn_root.attached_pos);
    assert_ne!(
        blocks[0].1.position, worn_child.offset,
        "the two arms of RelativePosition answer differently for this group, \
         or the position leg witnesses nothing"
    );
    assert_eq!(blocks[1].1.parent_id, root, "a child sends the root's id");
    assert_eq!(
        blocks[1].1.state, 0x10,
        "7690–7691 swaps the point for every part of the group"
    );
    assert!(
        blocks[1].1.name_value.is_empty(),
        "7682 names the root alone, and a null name-value writes two zero bytes"
    );
    assert_eq!(blocks[1].1.position, worn_child.offset);
}

/// The terse block a worn root sends when one is scheduled: byte 4 is the point
/// nibble-swapped and the position is `AttachedPos` (`LLClientView.cs`
/// 7169–7186, `SceneObjectPart.cs` 973–980). The root's `ParentID` is the
/// wearer's local id by then, so a block whose position followed that word —
/// sending the link offset for any part whose parent is not zero — left the
/// viewer with this prim at the group's own origin while the root was worn.
#[test]
fn a_worn_root_terse_block_sits_at_its_attached_pos() {
    let (mut scene, feed, _save) = attach_scene(vec![seated_group()]);
    let (root, _, _, _) = worn_pair(&scene);
    feed.begin_update_pass();
    let _ = offers_of(&feed);

    attach_post(&mut scene, wearer(), root, 1);
    // The wear's full offers leave first, so the queue is empty and the terse
    // offer below is the only thing in it.
    let _ = offers_of(&feed);
    let worn_root = root_part(&scene, root);
    assert_ne!(
        worn_root.offset, worn_root.attached_pos,
        "the two positions differ, or a block that sent the offset passes"
    );
    assert_eq!(
        worn_root.parent_id,
        scene.viewers[&wearer()].local_id,
        "the parent word this leg turns on is the wearer's"
    );

    feed.offer_terse(1, root);
    let Some(ViewerUpdate::PrimTerse { block, .. }) = feed.take_update() else {
        panic!("the worn root's terse block");
    };
    assert_eq!(block[4], 0x10, "byte 4 is still the point");
    assert_eq!(
        first_vector(&block[6..18]),
        worn_root.attached_pos,
        "a worn root writes AttachedPos, not its link offset"
    );
}

// --- the oracle's own recording (Q571c) --------------------------------------

/// The header lines the fixture carries before and between the cases, which name
/// sources and harness decisions rather than any case's answer.
const ATTACH_HEADER_KEYS: [&str; 7] = [
    "pin",
    "openmetaverse",
    "env",
    "source",
    "harness",
    "sender",
    "case",
];

/// The sixteen cases `tools/attachments-oracle` records over a real pinned
/// scene, in the fixture's own order.
const ATTACH_CASES: [&str; 16] = [
    "attach-chest",
    "attach-zero-left-hand",
    "attach-zero-restores-last-point",
    "attach-different-point-zeroes-offset",
    "attach-same-point-restores-offset",
    "attach-append-two-at-one-point",
    "attach-wear-replaces-all-on",
    "attach-wear-replaces-all-off",
    "attach-refusal-disabled",
    "attach-actor-other-wears-the-group",
    "attach-refusal-duplicate-worn-group",
    "attach-refusal-missing-object",
    "attach-bound-37-admits-38",
    "attach-bound-38-refuses-39",
    "attach-bound-wear-replace-frees-a-slot",
    "attach-bound-temp-at-point-exceeds-38",
];

/// The keys this replay compares. Every one of them must be carried by the
/// fixture, so a key the oracle drops reddens here rather than turning the
/// comparison vacuous. The converse holds too: a key this side cannot observe
/// belongs in [`ATTACH_SKIPPED`] or [`ATTACH_INPUTS`], not here, because a
/// comparison whose answer is read back out of the fixture agrees with it under
/// every mutation.
const ATTACH_COMPARED: [&str; 5] = [
    "after is-attachment",
    "after shape-state",
    "after attached-pos",
    "after attachment-count",
    "after save-queue",
];

/// The keys the fixture carries and this replay does not read, each with the
/// reason it cannot be read. The list is the row's divergences in one place; a
/// key the oracle adds that neither list names reddens the coverage assertion
/// below instead of being skipped silently.
const ATTACH_SKIPPED: [(&str, &str); 11] = [
    (
        "after last-attach-point",
        "the pin's value is 528's write inside `InventoryAccessModule.CopyBundleToInventory`, reached only on the leg whose `FromItemID` is nil and whose inventory copy runs; Ferroan's copy is Q212's take job and `TakeJob` carries no reply channel, so this side writes neither the item id nor the point there — docs/found/Q571c.md",
    ),
    (
        "after parent-id",
        "1144 writes the wearer's own local id, which the fixture records by role because the scene's allocation counter is seeded from `Random.Shared`; the role is `own` on both sides for a seated wearer, and this side's number is the viewer link's local id rather than the pin's, so `a_packet_at_chest_wears_the_groups_own_root` reads the root it gave instead",
    ),
    (
        "after group-position",
        "the fixture reads `128 128 25.960001` in every case that attaches, including the ones whose offset 637–640 zeroed and whose `after attached-pos` reads `0 0 0`, because `SceneObjectPart.GroupPosition`'s getter answers the wearer's absolute position for a worn group (`SceneObjectPart.cs` 888–893: `ParentGroup.IsAttachment` → `TryGetScenePresence(ParentGroup.AttachedAvatar)` → `sp.AbsolutePosition`) and not `m_groupPosition`, which is the field 1148's setter writes; this side stores the write and its field answers the write, and `docs/found/Q571c.md` records the divergence",
    ),
    (
        "after from-item-id",
        "1205 writes the copy's new item id and this side's copy answers the region and not the frame, so every case whose group starts with no item id ends `zero` here and `set` at the pin; the leg that carries one needs no copy and both agree",
    ),
    (
        "after appearance",
        "the record is written from the copy's item id at 1414, which the take job cannot return; `the_wear_writes_the_appearance_record_and_arms_the_save` reads the record this side does write and asserts its nil asset",
    ),
    (
        "after appearance-entry",
        "the same as `after appearance`, and the pin's `asset-set` is the `GetItem` lookup at 1409–1411, for which the scene holds no inventory rows and the frame thread does not block on the service",
    ),
    (
        "alerts",
        "the fixture records zero in all sixteen cases, because the harness installs no permissions module and `ScenePermissions.CanTakeObject` (323–340) answers true with no handler subscribed, so 1479–1483's refusal and its alert never run; this side sends the alert and `the_refusals_send_nothing_but_the_take_alert` is the witness",
    ),
    (
        "alert",
        "the text of `alerts`, which is zero in every case for the reason above",
    ),
    (
        "kills",
        "1164's kill goes out through `Scene.ForEachClient`, which is `m_clientManager.ForEach` (`Scene.cs` 5957–5960), and the harness's manager holds the client registered at the emulated login while the rig wraps its proxy onto `presence.ControllingClient` afterwards, so a private-HUD case recorded zero and was dropped from the fixture; `a_private_hud_is_killed_for_every_client_but_the_wearer` is the witness",
    ),
    (
        "kill",
        "one line per `kills`, by ordinal and not by local id for the same reason `parent-id` is; the counts are zero in every case for the reason above",
    ),
    (
        "deletes",
        "the fixture counts the inventory deletes the lift's tail makes at 891 through a proxy over the inventory service; this side's 1130 `DeleteFromStorage` is the scene's own storage-delete queue and `flush_storage_deletes`, a different channel over a different fact",
    ),
];

/// The keys that name the scenario rather than answer from it: the wear the rig
/// made, the door, the module's section, the caller, the ground the caller stood
/// on, the point asked, the pre-worn groups and their shape, the option 697
/// reads, and the two labels the oracle reads off the call — which id was asked
/// for and the group's own uuid and prim count, neither of which is a value this
/// side reproduces. The scenario comes from these lines and the answers are
/// compared below, so a key that names the setup is not compared against itself.
const ATTACH_INPUTS: [&str; 12] = [
    "wear",
    "call",
    "enabled",
    "actor",
    "pre",
    "asked-point",
    "append",
    "pre-worn",
    "wear-replaces-all",
    "asked-local-id",
    "group",
    "prim-count",
];

/// The cases this replay does not drive, each with the reason. A case named here
/// is still checked against the fixture's case list and its keys against the
/// coverage assertion; it is the driving and the comparing that are skipped.
const ATTACH_UNDRIVEN: [(&str, &str); 1] = [(
    "attach-actor-other-wears-the-group",
    "the fixture's stranger wears the wearer's group, because the harness installs no permissions module and 1479 always succeeds; a Ferroan stranger is refused by `can_take` and told, which is the behaviour the source gives and the fixture cannot record, so driving it would compare a refusal against an admission and prove nothing about either",
)];

/// Whether the fixture carries `key` and this replay has no answer for it.
fn attach_skipped(key: &str) -> bool {
    key.starts_with("before ")
        || ATTACH_INPUTS.contains(&key)
        || ATTACH_SKIPPED.iter().any(|(name, _)| *name == key)
}

/// The `pre-worn N at P temp|from-inventory` line, split the way the oracle
/// wrote it.
fn attach_pre_worn(value: &str) -> (usize, u8, bool) {
    let mut fields = value.split_whitespace();
    let count: usize = fields
        .next()
        .expect("a pre-worn count")
        .parse()
        .expect("a count");
    let at = fields.next().expect("the point's label");
    assert_eq!(at, "at", "the pre-worn line's shape moved");
    let point: u8 = fields
        .next()
        .expect("a pre-worn point")
        .parse()
        .expect("a point");
    let from_inventory = fields.next();
    assert!(
        matches!(from_inventory, Some("temp") | Some("from-inventory")),
        "the pre-worn line's shape moved"
    );
    (count, point, from_inventory == Some("from-inventory"))
}

/// The fixture's floats, parsed the way it wrote them: space separated,
/// invariant, round-trippable.
fn attach_floats(text: &str) -> Vec<f32> {
    text.split(' ')
        .map(|part| part.parse().expect("a float the oracle wrote"))
        .collect()
}

/// A vector of floats in the shape this side compares in: three decimal places,
/// space separated, because the fixture's own three are `0 0 0` everywhere and
/// a comparison in round-trip digits would read the last bit of a write this
/// path does not make.
fn attach_band(values: &[f32]) -> String {
    values
        .iter()
        .map(|value| format!("{value:.3}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The group under test's uuid tail, the same one `one_group_scene` admits, and
/// the base the pre-worn groups count up from as `scene_with_worn` does.
const ATTACH_TEST_TAIL: u128 = 0x1111_1111_2222_4333_8444_5555_5555_5551;
const ATTACH_PRE_TAIL: u128 = 0x2111_1111_2222_4333_8444_5555_5555_0000;

/// The sixteen cases `tools/attachments-oracle` records over the pin's own
/// scene, replayed through the frame's own door.
///
/// The tests above read literals transcribed from the pin, so a transcription
/// and the implementation can agree with each other and both be wrong. This one
/// reads the pin's own recording: the scenario comes from the fixture's `wear`,
/// `pre`, `enabled`, `actor`, `asked-point`, `asked-local-id`, `pre-worn` and
/// `wear-replaces-all` lines rather than from literals here, and every answer
/// key in [`ATTACH_COMPARED`] is compared against the fixture's. The eleven keys
/// it cannot answer are named in [`ATTACH_SKIPPED`] with the reason, and the one
/// case it does not drive is named in [`ATTACH_UNDRIVEN`]; the coverage
/// assertion below reddens on a key the fixture carries that neither list
/// accounts for, so a growing fixture cannot slip past a shrinking comparison.
#[test]
fn the_attach_outcomes_match_the_attach_oracle() {
    // Two of the sixteen cases drive a bound refusal and the last of them reads
    // [`attachment_hits`]'s delta, which is a process-wide counter; the guard is
    // what keeps the bound test's own delta exact beside it.
    let _guard = bound_guard();
    let table = include_str!("../../../../../fixtures/attachments/attach.txt");
    let mut cases: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in table.lines() {
        if let Some(id) = line.strip_prefix("case ") {
            cases.push((id.to_owned(), Vec::new()));
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else {
            continue;
        };
        if ATTACH_HEADER_KEYS.contains(&head) {
            continue;
        }
        // `before` and `after` are half a key: the line is `<side> <field>
        // <value…>`, so the key is the first two words and every other line's
        // key is its first.
        let (key, value) = match (matches!(head, "before" | "after"), rest.split_once(' ')) {
            (true, Some((field, tail))) => (format!("{head} {field}"), tail.to_owned()),
            (true, None) => (line.to_owned(), String::new()),
            (false, _) => (head.to_owned(), rest.to_owned()),
        };
        let (_, lines) = cases.last_mut().expect("a case line before the first case");
        lines.push((key, value));
    }

    assert_eq!(
        cases.len(),
        ATTACH_CASES.len(),
        "the fixture's case count moved"
    );
    for required in ATTACH_CASES {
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
                ATTACH_COMPARED.contains(&key.as_str()) || attach_skipped(key),
                "the fixture carries {key:?} and this replay neither compares nor skips it"
            );
        }
    }
    for key in ATTACH_COMPARED {
        assert!(
            carried.contains(&key),
            "this replay compares {key:?} and the fixture no longer carries it"
        );
    }

    for (id, lines) in &cases {
        let get = |key: &str| {
            lines
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        if ATTACH_UNDRIVEN.iter().any(|(name, _)| name == id) {
            continue;
        }

        let wear = get("wear").unwrap_or("unworn");
        let pre = get("pre").unwrap_or("none");
        let enabled = get("enabled") != Some("false");
        let wear_replaces_all = get("wear-replaces-all") != Some("off");
        let miss = get("asked-local-id") == Some("miss");
        let asked: u8 = get("asked-point")
            .and_then(|text| text.parse().ok())
            .expect("an asked point");
        let (pre_worn, pre_point, pre_from_inventory) =
            attach_pre_worn(get("pre-worn").expect("a pre-worn line"));
        assert_eq!(
            get("call"),
            Some("attach"),
            "the fixture's case {id} does not call the door this replay drives"
        );

        let test_uuid = Uuid::from_u128(ATTACH_TEST_TAIL);
        let mut groups = vec![attach_group(
            ATTACH_TEST_TAIL,
            if wear == "worn" {
                worn_item()
            } else {
                Uuid::nil()
            },
        )];
        for index in 0..pre_worn {
            let tail = ATTACH_PRE_TAIL + u128::from(index as u32) * 4;
            // A distinct item id per group, because 720's guard reads each one
            // and the appearance record is keyed by the item.
            let item = if pre_from_inventory {
                Uuid::from_u128(
                    0x571c_0000_0000_4000_8000_0000_0000_b000 + u128::from(index as u32),
                )
            } else {
                Uuid::nil()
            };
            groups.push(attach_group(tail, item));
        }
        let (mut scene, feed, _save) = attach_scene(groups);
        let active = install_attach_module(&mut scene, attach_config(enabled, wear_replaces_all));
        assert_eq!(
            active, enabled,
            "the module's active state follows the section"
        );

        // The pre-worn groups, each seated through Q571a's door and not through
        // this path, so the case's own call is the only thing under test. The
        // bound admits all of them: the counts here stop at 38 and `add_within`
        // refuses at 38, so the thirty-eighth sees 37.
        for index in 0..pre_worn {
            let tail = ATTACH_PRE_TAIL + u128::from(index as u32) * 4;
            let local = root_of_uuid(&scene, Uuid::from_u128(tail));
            assert!(
                scene.add_attachment(wearer(), local, pre_point).is_some(),
                "the pre-worn group {index} seated at point {pre_point}"
            );
        }
        let test_local = root_of_uuid(&scene, test_uuid);
        if wear == "worn" {
            assert!(
                scene.add_attachment(wearer(), test_local, 1).is_some(),
                "the group under test seated at Chest"
            );
            if pre == "detach-ground" {
                // 863's write and the lift, through the frame's own drop door.
                apply(
                    Inbound::ObjectDrop {
                        agent: wearer(),
                        local_id: test_local,
                    },
                    &mut scene,
                );
            }
        }
        assert_eq!(
            scene.attachments_count(wearer()),
            usize::from(wear == "worn" && pre != "detach-ground") + pre_worn,
            "the case's setup left the list where the fixture's `before` says"
        );
        drain(&feed);

        let before = attachment_hits();
        let local_id = if miss { 1000 } else { test_local };
        attach_post(&mut scene, wearer(), local_id, asked);

        // TB408: the fixture records the pin wearing a thirty-ninth, because 703
        // credits the temp group 720 will not lift. This side refuses instead, so
        // the three keys a wear would have written are the divergence and the
        // count the fixture carries is the evidence of it.
        if id == "attach-bound-temp-at-point-exceeds-38" {
            assert_eq!(
                get("after attachment-count"),
                Some((MAX + 1).to_string()).as_deref(),
                "the pin's own recording is the reference exceeding its bound"
            );
            assert_eq!(
                scene.attachments_count(wearer()),
                MAX,
                "Ferroan refused the thirty-ninth"
            );
            assert!(
                !scene.objects.is_attachment(test_local),
                "and the group is not worn"
            );
            assert!(
                attachment_hits() > before,
                "the refusal reported through the limit"
            );
            continue;
        }

        let root = root_part(&scene, test_local);
        let mut out: Vec<(&str, String)> = Vec::new();
        out.push((
            "after is-attachment",
            scene.objects.is_attachment(test_local).to_string(),
        ));
        out.push((
            "after shape-state",
            scene.objects.attachment_point(test_local).to_string(),
        ));
        out.push(("after attached-pos", attach_band(&root.attached_pos)));
        out.push((
            "after attachment-count",
            scene.attachments_count(wearer()).to_string(),
        ));
        out.push((
            "after save-queue",
            if scene
                .appearance
                .get(&wearer())
                .is_some_and(|timing| timing.save.is_some())
            {
                "present"
            } else {
                "absent"
            }
            .to_owned(),
        ));

        for (key, mine) in &out {
            let Some(recorded) = lines
                .iter()
                .find(|(carried, _)| carried == key)
                .map(|(_, value)| value.as_str())
            else {
                // A key the fixture does not carry in this case is not compared.
                // Every case here carries all five, so this arm is a guard
                // against a fixture that drops one and not a branch the round
                // takes; the coverage assertion above is what reddens on that.
                continue;
            };
            // The offset is compared in three decimal places against the
            // fixture's round-trip digits: the last bit of a write this path
            // does not make is not the fact under test, and `0 0 0` read against
            // `0.000 0.000 0.000` would be a divergence that is only a format.
            let recorded = if *key == "after attached-pos" {
                attach_band(&attach_floats(recorded))
            } else {
                recorded.to_owned()
            };
            assert_eq!(
                mine.as_str(),
                recorded.as_str(),
                "case {id}: {key} — the fixture says {recorded}, this side says {mine}"
            );
        }
    }
}

// --- the stored rows an arrival drains (Q571e) -------------------------------

/// An item id a stored `_ap_` row carries. The service's own record also holds
/// an asset id and writes `UUID.Zero` for it (`IAvatarService.cs` 411),
/// which is why [`crate::attachments::StoredAttachment`] repeats no such field
/// and why every record below reads back with a nil asset.
fn stored_row_item(tail: u128) -> Uuid {
    Uuid::from_u128(0x571e_0000_0000_4000_8000_0000_0000_0000 | tail)
}

fn stored_row(point: i32, tail: u128) -> crate::attachments::StoredAttachment {
    crate::attachments::StoredAttachment {
        point,
        item: Some(stored_row_item(tail)),
    }
}

/// The scene the region's call order leaves before it posts: a viewer attached
/// for the wearer and no presence, because `frame.attach`
/// (`crates/ferroan-region/src/circuit_dispatch.rs` 525) registers the viewer
/// and the arrival the circuit raises inside `serve_login` builds the presence.
fn pre_arrival_scene() -> Scene {
    let mut scene = object_scene(vec![], attach_interest());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, _save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    open_stored_viewer(&mut scene, wearer());
    scene
}

/// Post the rows through the door the region reaches,
/// [`TerrainFrame::stored_attachments`], and arrive. Both halves are the
/// frame's own dispatch, so what they leave is the shipped arm's and not a
/// test's: `Request::StoredAttachments` has no answer to read, and the
/// arrival's answer carries a [`Presence`] and not the appearance it built.
fn post_rows(scene: &mut Scene, rows: Vec<crate::attachments::StoredAttachment>) {
    assert!(answer(
        Request::StoredAttachments {
            agent: wearer(),
            rows: Some(rows),
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
}

fn arrive(scene: &mut Scene) {
    let (reply, arrival) = pending();
    assert!(answer(
        Request::Arrive {
            agent: wearer(),
            pose: pose_at([128.0, 128.0, 20.0]),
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
    ));
    let _ = arrival.blocking_wait();
}

/// What a presence wears, as each record's own three fields: the point and the
/// two ids, read without naming the type the model is built from.
fn worn_rows(scene: &Scene, agent: Uuid) -> Vec<(i32, Uuid, Uuid)> {
    scene
        .presences
        .get(&agent)
        .map(|avatar| {
            avatar
                .appearance_attachments
                .get_attachments()
                .iter()
                .map(|record| (record.point, record.item, record.asset))
                .collect()
        })
        .unwrap_or_default()
}

/// The arrival wears the rows the region posted between the attach and it, and
/// the entry leaves with them: the map holds one entry per attached agent that
/// has not arrived, and nothing for an agent already in the scene.
#[test]
fn an_arrival_drains_the_rows_the_region_posted() {
    let mut scene = pre_arrival_scene();
    let rows = vec![stored_row(4, 0x00a1), stored_row(5, 0x00a2)];

    post_rows(&mut scene, rows.clone());

    assert!(
        !scene.presences.contains_key(&wearer()),
        "the attach registered a viewer and no presence, as circuit_dispatch 523 leaves it"
    );
    assert_eq!(
        scene.pending_attachments.get(&wearer()),
        Some(&Some(rows.clone())),
        "the post holds the rows until an arrival drains them"
    );

    arrive(&mut scene);

    assert!(
        !scene.pending_attachments.contains_key(&wearer()),
        "the drain takes the entry"
    );
    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![
            (4, stored_row_item(0x00a1), Uuid::nil()),
            (5, stored_row_item(0x00a2), Uuid::nil()),
        ],
        "the presence the arrival built wears both rows, the asset nil as the service writes it (411)"
    );
}

/// An arrival for an agent nobody posted wears nothing, which is the shape a
/// refused post leaves: `circuit_dispatch.rs` 538 warns and moves on, and the
/// arriving presence keeps the constructor's empty attachment half.
#[test]
fn an_arrival_with_no_posted_rows_wears_nothing() {
    let mut scene = pre_arrival_scene();

    arrive(&mut scene);

    assert!(
        scene.presences.contains_key(&wearer()),
        "the arrival built the presence"
    );
    assert!(worn_rows(&scene, wearer()).is_empty());
    assert!(scene.pending_attachments.is_empty());
}

/// A departure takes the entry with it and no other: an agent who attaches, is
/// posted and leaves without arriving leaves nothing behind, and a second
/// attached agent's rows are untouched.
#[test]
fn a_departure_takes_the_rows_an_arrival_never_drained() {
    let mut scene = pre_arrival_scene();
    let stranger = other_agent(0x0007);
    let rows = vec![stored_row(4, 0x00a1)];
    post_rows(&mut scene, rows.clone());
    assert!(answer(
        Request::StoredAttachments {
            agent: stranger,
            rows: Some(vec![stored_row(5, 0x00a2)]),
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));

    let (reply, leaving) = pending();
    assert!(answer(
        Request::Remove {
            agent: wearer(),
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
    let _ = leaving.blocking_wait();

    assert!(
        !scene.pending_attachments.contains_key(&wearer()),
        "the departure arm takes the entry beside the presence and the viewer"
    );
    assert_eq!(
        scene.pending_attachments.len(),
        1,
        "and the removal is keyed by the agent, not a clear of the map"
    );
    assert_eq!(
        scene.pending_attachments.get(&stranger),
        Some(&Some(vec![stored_row(5, 0x00a2)])),
        "the second attached agent's rows stand"
    );
}

/// A second post replaces the first, which is what the door's own doc says and
/// what a re-arrival needs: two posts for one agent must not leave the presence
/// wearing four records where the region stored two.
#[test]
fn a_second_post_replaces_the_first() {
    let mut scene = pre_arrival_scene();

    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    post_rows(&mut scene, vec![stored_row(5, 0x00a2)]);

    assert_eq!(
        scene.pending_attachments.get(&wearer()),
        Some(&Some(vec![stored_row(5, 0x00a2)])),
        "the second post replaces the first"
    );

    arrive(&mut scene);

    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![(5, stored_row_item(0x00a2), Uuid::nil())],
        "the presence wears the second post's rows and not the first's"
    );
}

/// The scene above with the save queue's receiver kept, so a case can read the
/// job the arriving presence arms and not only the presence it builds.
fn pre_arrival_scene_with_save() -> (Scene, tokio::sync::mpsc::Receiver<AppearanceSave>) {
    let mut scene = object_scene(vec![], attach_interest());
    scene.parcels = Some(Arc::new(crate::parcels::test_parcel_cover(wearer(), 0)));
    let (save_tx, save_rx) = appearance_channel();
    scene.save_tx = Some(save_tx);
    open_stored_viewer(&mut scene, wearer());
    (scene, save_rx)
}

/// The save the presence arms, driven off 861's deadline and not off a direct
/// call, because the rows are read when the save fires and not when it is
/// queued.
fn armed_save(
    scene: &mut Scene,
    save_rx: &mut tokio::sync::mpsc::Receiver<AppearanceSave>,
) -> AppearanceSave {
    scene.queue_appearance_save(wearer(), Instant::now());
    scene.appearance_due(Instant::now() + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
    save_rx.try_recv().expect("the save the presence arms")
}

/// The save a wearer's own door armed, fired by the frame's deadline and taken
/// off the frame's channel.
///
/// [`armed_save`] above calls `queue_appearance_save` itself, which is right for
/// a case that never went through a door — a posted `StoredAttachments` arms
/// nothing — and wrong for one that did. Q887's review FIX 3 names that explicit
/// call: a case that schedules the save for itself passes even when the wear
/// never scheduled it, so the scheduling half of the chain is untested. This one
/// calls no door and lets the wear's own arming stand
/// (`scene_attachments.rs` 1426 behind the `changed` answer, `scene_detach.rs`
/// 471 and `scene_attachment_save.rs` 526 behind their lifts), so a test using
/// it reddens if the wear stops arming the save. The deadline it fires is the
/// wearer's: `queue_appearance_save` set it to the wear's instant plus
/// `APPEARANCE_SAVE_DELAY`, which is already past by the time a case reaches
/// here, and `appearance_due` fires every save whose deadline has gone by.
fn armed_by_wear_save(
    scene: &mut Scene,
    save_rx: &mut tokio::sync::mpsc::Receiver<AppearanceSave>,
) -> AppearanceSave {
    scene.appearance_due(Instant::now() + APPEARANCE_SAVE_DELAY + Duration::from_secs(1));
    save_rx
        .try_recv()
        .expect("the save the wearer's own door armed")
}

/// A post of `None` says no read answered — a login `getavatar` that failed
/// (Q571g's third FIX), or a grid that configures no avatar service (Q899
/// FIX 1) — and the presence then wears only what it knows. This rig's viewer
/// link carries the look `open_stored_viewer` builds, whose outfit is the
/// default, so what it knows is nothing and the arrival's seed (Q899 FIX 1)
/// lays nothing over the constructor's empty half. The arrival marks the
/// presence, and the save it arms carries `None` and not an empty list: the
/// service's write deletes every stored row the written appearance does not
/// carry (`AvatarService.cs` 112 at Pin10 `7dbaf74dd6`), so an empty list here
/// would take a resident's saved attachments off at the first save after one
/// transient service failure at the login.
#[test]
fn an_arrival_with_no_rows_to_read_arms_a_save_that_carries_none() {
    let (mut scene, mut save_rx) = pre_arrival_scene_with_save();

    assert!(answer(
        Request::StoredAttachments {
            agent: wearer(),
            rows: None,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));

    arrive(&mut scene);

    assert!(worn_rows(&scene, wearer()).is_empty());
    assert!(
        scene.presences[&wearer()].attachments_unread,
        "the presence remembers that its rows were never read"
    );
    assert_eq!(
        armed_save(&mut scene, &mut save_rx).attachments,
        None,
        "the job carries no list, which is not the same as an empty one"
    );
}

/// The other two answers, side by side, because the distinction is the whole of
/// the fix: a read that answered with no rows is a read, and its save writes an
/// empty set over the stored ones exactly as the pin's does.
#[test]
fn an_arrival_that_read_empty_rows_arms_a_save_that_carries_an_empty_set() {
    let (mut scene, mut save_rx) = pre_arrival_scene_with_save();

    post_rows(&mut scene, Vec::new());

    arrive(&mut scene);

    assert!(worn_rows(&scene, wearer()).is_empty());
    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "a read that answered nothing was still a read"
    );
    assert_eq!(
        armed_save(&mut scene, &mut save_rx).attachments,
        Some(Vec::new()),
        "the stored rows go with the list this presence read"
    );
}

/// A re-arrival clears the mark: the second login reads the rows and wears them,
/// and its save must carry them rather than keep a stored set the resident has
/// since changed.
#[test]
fn a_re_arrival_that_reads_the_rows_clears_the_unread_mark() {
    let (mut scene, mut save_rx) = pre_arrival_scene_with_save();

    assert!(answer(
        Request::StoredAttachments {
            agent: wearer(),
            rows: None,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    arrive(&mut scene);
    assert!(scene.presences[&wearer()].attachments_unread);

    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);

    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "the second arrival read the rows"
    );
    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![(4, stored_row_item(0x00a1), Uuid::nil())]
    );
    assert_eq!(
        armed_save(&mut scene, &mut save_rx).attachments,
        Some(vec![WornAttachment {
            point: 4,
            item: stored_row_item(0x00a1)
        }]),
        "and the save carries what it read"
    );
}

// --- Q887 (P2.13g1): the changes an unread presence makes --------------------

/// The scene Q887's three arcs read: one attachable group, the module installed
/// and the save channel kept — and a login whose `getavatar` failed, so the
/// presence arrives marked unread and wears nothing because it knows nothing
/// (Q571g's third FIX above).
fn unread_wearer_scene() -> (Scene, tokio::sync::mpsc::Receiver<AppearanceSave>) {
    unread_scene(vec![attach_group(ATTACH_TEST_TAIL, worn_item())])
}

/// The same scene over an arbitrary set of admitted groups, which the bound's
/// own case needs: 64 wear-and-drop cycles cannot reuse one group, because a
/// ground drop clears the group's `FromItemID` at 866 and re-wearing it would
/// take the copy path at 1327 and derez the resident's own object.
fn unread_scene(
    groups: Vec<crate::ObjectGroup>,
) -> (Scene, tokio::sync::mpsc::Receiver<AppearanceSave>) {
    let (mut scene, _feed, save_rx) = attach_scene(groups);
    assert!(
        answer(
            Request::StoredAttachments {
                agent: wearer(),
                rows: None,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the failed read reaches the frame's own door"
    );
    arrive(&mut scene);
    assert!(
        scene.presences[&wearer()].attachments_unread,
        "the arrival marked the presence, or the case below reads the wrong leg"
    );
    (scene, save_rx)
}

/// The first arc on the frame's side: a wear made after the failed login read
/// is a change of its own on the job, beside the `None`, and it carries the
/// point the chain resolved and the group's item id in the form
/// [`AttachmentChange::worn`] was given — the raw point with the append bit
/// still on, which is what `ShowAttachInUserInventory` (1414) hands
/// `SetAttachment` and what the worker's merge strips.
///
/// Driven through the packet-112 post and the save queue's own deadline, not
/// through `note_attachment_change`: the record has to arrive by the wearer's
/// own wear for the worker's merge to have anything to read.
#[test]
fn a_wear_after_a_failed_login_read_reaches_the_job_as_an_explicit_change() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    attach_post(&mut scene, wearer(), local, 1);

    let job = armed_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.attachments, None,
        "the presence still knows nothing, so the job carries no list"
    );
    assert_eq!(
        job.changes,
        vec![crate::AttachmentChange::worn(1, worn_item())],
        "and the wear rides beside it as the one change the wearer made"
    );
}

/// The second arc, and the one the row is named for. A take-off after the
/// failed read is a change of its own too, and the point it carries is the one
/// the lifted record sat at — the map key `DetachAttachment` (724–745) already
/// found — so the worker can lift the item out of the rows it reads back and
/// the item does not come back at the next login.
///
/// The wear comes first because the take-off has something to lift: an item the
/// presence never wore answers `None` and records nothing, as 859's `changed`
/// answer reads it.
#[test]
fn a_take_off_after_a_failed_login_read_reaches_the_job_as_an_explicit_change() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    attach_post(&mut scene, wearer(), local, 1);
    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );

    let job = armed_save(&mut scene, &mut save_rx);
    assert_eq!(job.attachments, None, "the job still carries no list");
    assert_eq!(
        job.changes,
        vec![
            crate::AttachmentChange::worn(1, worn_item()),
            crate::AttachmentChange::taken_off(1, worn_item()),
        ],
        "both halves of the wearer's session ride, in the order they were made"
    );
}

/// The inventory form's own take-off door: a take-off the wearer asks for
/// through packet 113 (`Client_OnObjectDetach` 1505–1516) records the change at
/// the arm beside `AttachmentsModule.cs` 970–972 and **not** at the ground
/// detach's 858–861. The two sites are separate lines of production code and a
/// case that drives only one of them leaves the other deletable with the suite
/// green, so this one drives this arm's own request.
///
/// The wear rides with its append bit still on, because `ShowAttachInUserInventory`
/// (1414) hands `SetAttachment` the raw point and the record strips it (678–679).
/// The two changes the job therefore carries are `0x80 | 1` for the wear and `1`
/// for the take-off: a take-off carries the map key the lift found and not the
/// point the wearer asked for, which is what `AttachmentChange::point` documents
/// for that direction and what lets the worker lift the item out of the rows it
/// reads back whatever point the wear was given at.
#[test]
fn an_inventory_form_take_off_rides_the_job_with_the_point_the_lift_found() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    attach_post(&mut scene, wearer(), local, 1 | 0x80);
    apply(
        Inbound::ObjectDetach {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );

    let job = armed_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.attachments, None,
        "the presence still knows nothing, so the job carries no list"
    );
    assert_eq!(
        job.changes,
        vec![
            crate::AttachmentChange::worn(0x80 | 1, worn_item()),
            crate::AttachmentChange::taken_off(1, worn_item()),
        ],
        "the inventory form's arm recorded the take-off beside the wear, at the stripped point the lifted record sat at"
    );
}

/// The leg Q571g's preservation belongs to, and the gate that keeps it: a
/// presence whose rows **were** read records no change, because its own model
/// already carries the wear and its save writes the model. Without that gate a
/// read presence would carry a delta as well as its rows, and the two would be
/// two answers to one question.
#[test]
fn a_presence_whose_rows_were_read_records_no_change_beside_its_rows() {
    let (mut scene, _feed, mut save_rx) =
        attach_scene(vec![attach_group(ATTACH_TEST_TAIL, worn_item())]);
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "the arrival read the rows"
    );

    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));
    attach_post(&mut scene, wearer(), local, 1);

    let job = armed_save(&mut scene, &mut save_rx);
    assert!(
        job.changes.is_empty(),
        "a presence that read its rows records nothing"
    );
    assert_eq!(
        job.attachments,
        Some(vec![
            WornAttachment {
                point: 4,
                item: stored_row_item(0x00a1)
            },
            WornAttachment {
                point: 1,
                item: worn_item()
            },
        ]),
        "and the wear reaches the write as a row of the model, in the order the \
         keys were first reached: `GetAttachments()` (568-580) walks the \
         dictionary and not the points, `AppendAttachment` (582-605) adds an \
         absent key at the end, and the arrival's point-4 row was reached before \
         the point-1 wear this test posts (Q899 FIX 7)"
    );
}

/// The record ends where the stretch ends, and the third arrival is what makes
/// that observable. A re-arrival that reads the rows empties it, because from
/// there the presence's own model carries every change and its save writes the
/// model; a *later* failed read then merges nothing, so the wear of the first
/// stretch is not replayed onto the rows the second failure brings back. Without
/// the drain at `Request::Arrive`'s read leg the stale wear rides, and the
/// worker would put back an item the resident took off during a stretch this
/// record never saw — a take-off made while the rows were read records nothing,
/// so the drain is the only thing that can forget it.
#[test]
fn a_rearrival_that_reads_the_rows_ends_the_record_with_them() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    attach_post(&mut scene, wearer(), local, 1);
    assert_eq!(
        armed_save(&mut scene, &mut save_rx).changes,
        vec![crate::AttachmentChange::worn(1, worn_item())],
        "the wear rode while the rows were unknown"
    );

    // The second arrival reads the rows, so the stretch ends here.
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "the second arrival read the rows"
    );
    assert!(
        armed_save(&mut scene, &mut save_rx).changes.is_empty(),
        "and the save beside the rows it read carries no change"
    );

    // The third arrival's read fails again, which is the leg a stale record
    // would ride back in on.
    assert!(
        answer(
            Request::StoredAttachments {
                agent: wearer(),
                rows: None,
            },
            &mut scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the failed read reaches the frame's own door"
    );
    arrive(&mut scene);
    assert!(
        scene.presences[&wearer()].attachments_unread,
        "and marked the presence again"
    );
    let job = armed_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.attachments, None,
        "the third arrival knows nothing again"
    );
    assert!(
        job.changes.is_empty(),
        "so nothing of the first stretch rides beside it"
    );
}

/// The review round's FIX 1: a second arrival that reads the rows the service
/// still holds must not erase a wear whose save has not fired yet.
///
/// Two items at one point, as the review reproduced it. The failed login read
/// left the service's rows alone, so the wearer's stored item A is still at
/// point 5; the wearer replaces it with their own B, and before the save
/// deadline a second arrival reads A back. The reader emits a point's clear row
/// before that point's appends (`crates/ferroan-region/src/avatar.rs` 389–400, over
/// `IAvatarService.ToAvatarAppearance` 406 at Pin10 `7dbaf74dd6`), so the rows
/// below are the pair a real reply carries and not one row.
///
/// The re-arrival case above cannot see this: it fires the first save and then
/// reads a *different* point, 4 against the wear's 1, so the read brings back
/// nothing the wearer changed. This one reads the point back.
#[test]
fn a_second_arrival_that_reads_the_point_back_keeps_the_wear_the_save_has_not_carried() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    // The wearer puts their own item on at the point the service still holds A
    // at, which is the replace the review names.
    attach_post(&mut scene, wearer(), local, 5);
    assert_eq!(
        scene.presences[&wearer()].attachment_changes.snapshot(),
        vec![crate::AttachmentChange::worn(5, worn_item())],
        "the replace rode while the rows were unknown"
    );

    // Before the deadline, a second arrival reads A back: the clear at 5, then
    // A at 5, in the reader's own order.
    post_rows(
        &mut scene,
        vec![
            crate::attachments::StoredAttachment {
                point: 5,
                item: None,
            },
            stored_row(5, 0x00a1),
        ],
    );
    arrive(&mut scene);
    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "the second arrival read the rows"
    );

    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![(5, worn_item(), Uuid::nil())],
        "the wearer's item is what the presence wears, and the stored row the \
         read brought back is not"
    );
    let job = armed_by_wear_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.attachments,
        Some(vec![WornAttachment {
            point: 5,
            item: worn_item()
        }]),
        "so the save carries the wear and not the stored row the read brought \
         back, which is what the erasure looked like from the worker's side"
    );
}

/// The take-off half of the replay, which no case above drives. A wear-then-
/// take-off leaves the item off and the record holds both halves, so a read that
/// follows has to lift the item out of the model the rows it loaded now carry:
/// `AvatarAppearance.DetachAttachment` (`Source/OpenSim.Framework/AvatarAppearance.cs`
/// 724–745 at Pin10 `7dbaf74dd6`) searches by item id and not by point, and the
/// replay goes back in through that same call. Left out, the taken-off item stays
/// in the model and the next save writes it back over the row the resident took
/// off — the divergence this row exists to close, seen from the model's side
/// rather than the service's.
///
/// The wear alone cannot witness it: the case above and the re-arrival case carry
/// only wears, and the region's
/// `a_failed_login_read_saves_a_wear_a_take_off_and_a_look` does replay a
/// take-off but reads the service's rows and the recorded relog and never the
/// presence's model. The model is asserted here because `Scene::queue_save` reads
/// it when the save fires, and the job is the same divergence from the worker's
/// side.
///
/// The session sits at a point of its own and the stored row at another, so the
/// model the read brings back is not empty: an assertion of "neither item" over
/// an empty model would also pass on a replay that did nothing at all.
#[test]
fn a_read_after_a_wear_and_a_take_off_leaves_neither_item_in_the_model() {
    let (mut scene, mut save_rx) = unread_wearer_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(ATTACH_TEST_TAIL));

    // The wearer puts their own item on at point 1 and takes it off again, both
    // while the rows are unknown, so the record holds a wear and a take-off.
    attach_post(&mut scene, wearer(), local, 1);
    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        &mut scene,
    );
    assert_eq!(
        scene.presences[&wearer()].attachment_changes.snapshot(),
        vec![
            crate::AttachmentChange::worn(1, worn_item()),
            crate::AttachmentChange::taken_off(1, worn_item()),
        ],
        "both halves of the session rode while the rows were unknown"
    );

    // Before either save fires, a second arrival reads the rows the service
    // still holds: a stored item at another point, which the replay must leave
    // where the read put it.
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(
        !scene.presences[&wearer()].attachments_unread,
        "the second arrival read the rows"
    );

    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![(4, stored_row_item(0x00a1), Uuid::nil())],
        "the presence wears the stored row the read brought back and neither \
         half of the item the session put on and took off again"
    );
    let job = armed_by_wear_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.attachments,
        Some(vec![WornAttachment {
            point: 4,
            item: stored_row_item(0x00a1)
        }]),
        "so the save that fires next writes the stored row and not the \
         taken-off item back over it"
    );
}

/// Group `index` of a wear-and-drop run, and the run's own uuid spacing: every
/// group [`attach_group`] builds carries a child at `uuid_tail + 1`, so two
/// groups two slots apart share no part.
fn cycle_group_uuid(index: usize) -> Uuid {
    Uuid::from_u128(ATTACH_TEST_TAIL + (index as u128) * 2)
}

/// The inventory item id group `index` of a run carries, which is also the id
/// its record names: a take-off's change is built from the item the lift found
/// and not from the point it sat at.
fn cycle_group_item(index: usize) -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_0000 | (0x200 + index as u128))
}

/// A wear-and-drop run of `count` groups, each with its own inventory item id.
/// A run cannot reuse one group: a ground drop clears the group's `FromItemID`
/// at 866, and re-wearing it would take the copy path at 1327 and derez the
/// resident's own object.
fn cycle_groups(count: usize) -> Vec<crate::ObjectGroup> {
    (0..count)
        .map(|index| attach_group(cycle_group_uuid(index).as_u128(), cycle_group_item(index)))
        .collect()
}

/// One wear-and-drop cycle: two changes and the two doors that arm the save.
///
/// No deadline is fired and nothing is drained here, which is the difference
/// from the reproduction the review's FIX 2 drove. Firing after each pair keeps
/// the stretch short and the queue empty, so the case below never reaches the
/// bound with a save still armed and has to schedule one for itself — the
/// explicit call FIX 3 names. Leaving the stretch whole is what makes
/// [`armed_by_wear_save`] able to fire a save the wearer's own doors armed.
fn wear_and_drop_cycle(scene: &mut Scene, index: usize) {
    let local = root_of_uuid(scene, cycle_group_uuid(index));
    attach_post(scene, wearer(), local, 1);
    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: local,
        },
        scene,
    );
}

/// The review round's FIX 2: 64 wear-and-drop cycles fill the change bound with
/// 128 records and the 65th wear is the 129th change.
///
/// On the shape this module had, the recorder cleared the 128 it held and set a
/// permanent refusal *after* the wear had already changed the presence's
/// appearance, so the outfit the wearer saw and the rows the service held parted
/// company and every later save wrote the old rows back
/// (`crates/ferroan-region/src/appearance_save.rs` 152's preserve branch). The
/// refusal now takes effect before the outfit changes, and the changes the
/// wearer did make still ride.
#[test]
fn the_wear_past_the_change_bound_is_refused_before_it_changes_the_outfit() {
    let (mut scene, mut save_rx) = unread_scene(cycle_groups(65));

    for index in 0..crate::frame::attachment_changes::ATTACHMENT_CHANGES / 2 {
        wear_and_drop_cycle(&mut scene, index);
    }
    assert_eq!(
        scene.presences[&wearer()]
            .attachment_changes
            .snapshot()
            .len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "the stretch holds every change the wearer made"
    );

    let local = root_of_uuid(&scene, cycle_group_uuid(64));
    attach_post(&mut scene, wearer(), local, 1);

    let worn = worn_rows(&scene, wearer());
    assert!(
        worn.is_empty(),
        "the wear past the bound is refused, so the outfit it would have \
         changed is unchanged; the model wears {worn:?}"
    );
    let job = armed_by_wear_save(&mut scene, &mut save_rx);
    assert_eq!(job.attachments, None, "the presence still knows nothing");
    assert_eq!(
        job.changes.len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "and the 128 changes the wearer did make still ride, so the worker \
         writes what the resident asked for and not the rows it read back"
    );
}

/// The review round's FIX 1: a *replacing* wear at the bound, which the case
/// above cannot see because it wears at a free point and so has nothing to
/// lift. The gate stood behind the wear-replaced lift, so a wear of C at the
/// point A already held lifted A — the list entry and the group-side mark —
/// before the gate refused the wear itself. The resident lost A from view and
/// from the attachment list while the appearance model still held A at point 1,
/// and the region would still save it as worn: the two halves of the outfit
/// parted company, which is the divergence this record exists to close.
///
/// The gate now stands in front of the lift, so the refusal leaves A on. The
/// run is 63 wear-and-drop cycles — 126 changes — then the two wears that fill
/// the bound, A at point 1 and B at point 2; the 129th change is the wear of C
/// at point 1, which replaces A.
#[test]
fn a_replacing_wear_past_the_bound_is_refused_before_it_lifts_what_it_replaces() {
    let (mut scene, mut save_rx) = unread_scene(cycle_groups(66));

    for index in 0..63 {
        wear_and_drop_cycle(&mut scene, index);
    }
    // A at point 1 and B at point 2 fill the bound: 126 changes plus the two.
    let a = root_of_uuid(&scene, cycle_group_uuid(63));
    let b = root_of_uuid(&scene, cycle_group_uuid(64));
    attach_post(&mut scene, wearer(), a, 1);
    attach_post(&mut scene, wearer(), b, 2);
    assert_eq!(
        scene.presences[&wearer()]
            .attachment_changes
            .snapshot()
            .len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "the stretch is at the bound, so the replacing wear is the 129th"
    );

    let c = root_of_uuid(&scene, cycle_group_uuid(65));
    attach_post(&mut scene, wearer(), c, 1);

    // The model is what the wear would have changed, and it is unchanged: A is
    // still at point 1 and B at point 2.
    let mut worn = worn_rows(&scene, wearer());
    worn.sort_unstable();
    assert_eq!(
        worn,
        vec![
            (1, cycle_group_item(63), Uuid::nil()),
            (2, cycle_group_item(64), Uuid::nil()),
        ],
        "the refused wear changed nothing the model holds; the model wears {worn:?}"
    );
    // The half the gate's position decides: the lift ran behind it on the shape
    // this module had, so A left the list and the group mark while the wear it
    // made room for was refused.
    assert_eq!(
        scene.attachments_count(wearer()),
        2,
        "the attachment list still holds A and B: the refused wear lifted \
         neither, and the item it would have replaced is still on"
    );
    assert!(
        scene.objects.is_attachment(a) && scene.objects.attachment_point(a) == 1,
        "A is still worn at the point it was worn at"
    );
    assert!(
        scene.objects.is_attachment(b) && scene.objects.attachment_point(b) == 2,
        "and B with it"
    );
    assert!(
        !scene.objects.is_attachment(c),
        "the wear past the bound is refused, so C is not on the wearer"
    );

    let job = armed_by_wear_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.changes.len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "and the 128 changes the wearer did make still ride"
    );
}

/// The bound's refusal at the two take-off doors, which the wear case above does
/// not reach: a wear it cannot carry leaves the group on the ground it arrived
/// on, but a take-off it cannot carry would lift the item *off* the wearer and
/// leave the model saying "off" while the stored row still says "on" — the
/// divergence this record exists to close, met at the resident's next login. So
/// the ground form and the inventory form each leave their group on the wearer,
/// the model still holds both items, and the two refusals record nothing.
///
/// The run is one cycle shorter than half the bound and the last two groups are
/// worn rather than worn and dropped, because a take-off needs something to lift
/// and a whole run of cycles leaves nothing on.
#[test]
fn both_take_off_doors_at_the_bound_leave_the_item_on() {
    let (mut scene, mut save_rx) = unread_scene(cycle_groups(65));
    let cycles = crate::frame::attachment_changes::ATTACHMENT_CHANGES / 2 - 1;

    for index in 0..cycles {
        wear_and_drop_cycle(&mut scene, index);
    }
    assert_eq!(
        scene.presences[&wearer()]
            .attachment_changes
            .snapshot()
            .len(),
        cycles * 2,
        "each cycle is a wear and a drop, and nothing is worn between them"
    );

    // The two wears that fill the bound, at their own points so both are on at
    // once and each door has a group of its own to lift.
    let grounded = root_of_uuid(&scene, cycle_group_uuid(cycles));
    let inventoried = root_of_uuid(&scene, cycle_group_uuid(cycles + 1));
    attach_post(&mut scene, wearer(), grounded, 1);
    attach_post(&mut scene, wearer(), inventoried, 2);

    let mut worn = worn_rows(&scene, wearer());
    worn.sort_unstable();
    assert_eq!(
        worn,
        vec![
            (1, cycle_group_item(cycles), Uuid::nil()),
            (2, cycle_group_item(cycles + 1), Uuid::nil()),
        ],
        "both wears rode, so each door has an item to lift"
    );
    assert_eq!(
        scene.presences[&wearer()]
            .attachment_changes
            .snapshot()
            .len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "the stretch is at the bound"
    );

    apply(
        Inbound::ObjectDrop {
            agent: wearer(),
            local_id: grounded,
        },
        &mut scene,
    );
    apply(
        Inbound::ObjectDetach {
            agent: wearer(),
            local_id: inventoried,
        },
        &mut scene,
    );

    let mut worn_after = worn_rows(&scene, wearer());
    worn_after.sort_unstable();
    assert_eq!(
        worn_after, worn,
        "neither door lifted: the model still holds what the wearer wore"
    );
    assert!(
        scene.objects.is_attachment(grounded) && scene.objects.attachment_point(grounded) == 1,
        "the ground form refused before its lift, so the group is still on the \
         wearer at the point it was worn at"
    );
    assert!(
        scene.objects.is_attachment(inventoried)
            && scene.objects.attachment_point(inventoried) == 2,
        "and so did the inventory form"
    );
    assert_eq!(
        scene.attachments_count(wearer()),
        2,
        "the wearer's own attachment list still holds both groups"
    );

    let job = armed_by_wear_save(&mut scene, &mut save_rx);
    assert_eq!(
        job.changes.len(),
        crate::frame::attachment_changes::ATTACHMENT_CHANGES,
        "and the two refusals recorded nothing, so the job carries the 128 the \
         wearer made and not a take-off that never lifted"
    );
}

// --- the arrival walk and the two client rezzes (Q571e1) ---------------------

/// The four doors the region's arrival walk reaches, each driven through the
/// frame's own [`answer`] — the dispatch the frame thread runs — so what these
/// read is the shipped arm's verdict and not a `Scene` method's.
/// [`TerrainFrame::attachment_walk`],
/// [`TerrainFrame::remove_stored_attachment`],
/// [`TerrainFrame::rez_attachment_from_inv`] and
/// [`TerrainFrame::rez_attachments_from_inv`] are the same four `Request`s
/// behind a `Pending`, and the region's own harness drives those end to end.
fn arrival_walk(scene: &mut Scene, agent: Uuid) -> crate::attachments::AttachmentWalk {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentWalk { agent, reply },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

fn lift_row(scene: &mut Scene, agent: Uuid, point: i32, item: Uuid) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::RemoveStoredAttachment {
            agent,
            point,
            item,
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

fn single_rez(
    scene: &mut Scene,
    agent: Uuid,
    item_id: Uuid,
    point: u8,
) -> Option<crate::inventory_rez::RezObjectRequest> {
    let (reply, done) = pending();
    assert!(answer(
        Request::RezAttachmentFromInv {
            agent,
            item_id,
            point,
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

fn batch_rez(
    scene: &mut Scene,
    agent: Uuid,
    items: &[(Uuid, u8)],
) -> Vec<Option<crate::inventory_rez::RezObjectRequest>> {
    let (reply, done) = pending();
    assert!(answer(
        Request::RezAttachmentsFromInv {
            agent,
            items: items.to_vec(),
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

/// Whether the presence's save queue is armed, read the way
/// `the_wear_writes_the_appearance_record_and_arms_the_save` reads it.
fn save_armed(scene: &Scene, agent: Uuid) -> bool {
    scene
        .appearance
        .get(&agent)
        .is_some_and(|timing| timing.save.is_some())
}

/// 489–493's id list is the appearance's own rows in their order and at their
/// raw points, two of them at one point: the pin's `GetAttachments` is a
/// flattened dictionary walk whose own comment notes the duplicate points
/// (`AvatarAppearance.cs` 568–580), and 534 passes the row's point through
/// unmasked, the mask being `AttachObjectInternal`'s at 632.
#[test]
fn an_arrival_walk_answers_the_rows_the_presence_wears() {
    let mut scene = pre_arrival_scene();
    assert!(
        install_attach_module(&mut scene, attach_config(true, true)),
        "the module is active past the gate"
    );
    let rows = vec![
        stored_row(4, 0x00a1),
        stored_row(4, 0x00a2),
        stored_row(6, 0x00b3),
    ];
    post_rows(&mut scene, rows.clone());
    arrive(&mut scene);

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::Walk { items: rows },
        "the plan carries every row the presence wears, both at point 4 and in \
         the order the arrival drained them"
    );
}

/// 2532's `IsNPC || IsRealLogin(m_teleportFlags)` stands in front of every
/// gate, and its false arm is 2547's else: resume what the presence already
/// wears and send the appearance. Ferroan holds no script event trigger for the
/// frame thread to call, so the arm answers `NotRealLogin` and the region adds
/// no line for it.
#[test]
fn an_arrival_walk_for_a_viewer_that_never_rooted_answers_not_real_login() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    scene
        .viewers
        .get_mut(&wearer())
        .expect("the viewer")
        .link
        .teleport_flags
        .store(0, Ordering::Release);

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::NotRealLogin,
        "a teleport without the login bit is a hop, and 2532 does not walk one"
    );
}

/// The other half of 1694–1697's mask, and the only branch that tells
/// `IsRealLogin` apart from `(flags & ViaLogin) != 0`: a Hypergrid arrival
/// completes its movement carrying `ViaHGLogin` beside `ViaLogin`
/// (`Constants.cs` 128 and 152), so the pin's
/// `(teleportFlags & (ViaLogin | ViaHGLogin)) == ViaLogin` is false for it and
/// 2532 raises no walk. The case above cannot see this term, because neither
/// mask answers false for zero, so without one here the mask could lose
/// `ViaHGLogin` and every test in the crate stay green while a Hypergrid
/// arrival walked.
#[test]
fn an_arrival_walk_for_a_hypergrid_login_answers_not_real_login() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    // `ViaLogin` (1 << 7) and `ViaHGLogin` (1 << 30) together, the pair a
    // Hypergrid arrival's movement completes with.
    scene
        .viewers
        .get_mut(&wearer())
        .expect("the viewer")
        .link
        .teleport_flags
        .store((1 << 7) | (1 << 30), Ordering::Release);

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::NotRealLogin,
        "a Hypergrid arrival carries both bits, 1694–1697's mask leaves the \
         second set and 2532 raises no walk for it"
    );
}

/// 401–402's `if (!Enabled) return;`, which the region's own gate already carries
/// (`InventoryAccessModule` unregistered closes it, 111–121). A region with no
/// module installed answers `Disabled` and the walk fetches nothing.
#[test]
fn an_arrival_walk_with_no_module_answers_disabled() {
    let mut scene = pre_arrival_scene();
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(!scene.attachments.enabled(), "nothing installed the module");

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::Disabled,
        "401 runs ahead of 410–416 and of 451's read"
    );
}

/// 410–416's gate reads the presence's **seated** count and not its appearance,
/// so a viewer the circuit has already dressed is not walked again however many
/// rows the appearance holds. This is the relogin and Hypergrid double
/// completion `ScenePresence.CompleteMovement` cannot reach twice, because
/// `MakeRootAgent` returns false the second time (2374–2381).
#[test]
fn an_arrival_walk_for_an_avatar_that_already_wears_answers_already_rezzed() {
    let (mut scene, _feed, _save) = one_group_scene();
    let local = root_of_uuid(
        &scene,
        Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551),
    );
    attach_post(&mut scene, wearer(), local, 1);
    assert!(
        scene.presences[&wearer()].attachments.count() > 0,
        "the wearer is seated on one group"
    );

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::AlreadyRezzed,
        "410–416 refuses a second walk for an avatar that already wears"
    );
}

/// 2532's `IsNPC` half stands in front of 2547's else as well, and the pin's NPC
/// arm at 453–487 rezzes from assets for a presence that holds no inventory.
/// Ferroan has no NPC module, so the frame answers `Npc` and the region's walk
/// fetches nothing: this arm is why an NPC arrival cannot reach the fetch.
#[test]
fn an_arrival_walk_for_an_npc_presence_answers_npc() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    scene
        .presences
        .get_mut(&wearer())
        .expect("the arrival's presence")
        .presence = crate::npc::PresenceType::Npc;

    assert_eq!(
        arrival_walk(&mut scene, wearer()),
        crate::attachments::AttachmentWalk::Npc,
        "453–487's arm is cited and not ported, and the frame answers it rather \
         than fetching rows an NPC presence holds no inventory to answer"
    );
}

/// 505 and 511's `sp.Appearance.RemoveAttachment(attachPoint, itemID)`
/// (`AvatarAppearance.cs` 747–768), whose two call sites both drop the answer.
/// The lift is at the row's exact point and for its exact item, and the answer
/// says whether a record left — which is how the region tells a row it lifted
/// from one the appearance never held.
#[test]
fn a_lift_takes_the_row_at_its_own_point_and_answers_which_record_left() {
    let mut scene = pre_arrival_scene();
    post_rows(
        &mut scene,
        vec![
            stored_row(4, 0x00a1),
            stored_row(4, 0x00a2),
            stored_row(6, 0x00b3),
        ],
    );
    arrive(&mut scene);

    assert!(
        !lift_row(&mut scene, wearer(), 5, stored_row_item(0x00a1)),
        "a point the row is not at lifts nothing"
    );
    assert!(
        !lift_row(&mut scene, wearer(), 4, stored_row_item(0x00b3)),
        "an item the row does not hold lifts nothing"
    );
    assert!(
        lift_row(&mut scene, wearer(), 4, stored_row_item(0x00a1)),
        "505's lift answers the record that left"
    );
    assert_eq!(
        worn_rows(&scene, wearer()),
        vec![
            (4, stored_row_item(0x00a2), Uuid::nil()),
            (6, stored_row_item(0x00b3), Uuid::nil()),
        ],
        "the lift took one of the two records at point 4 and left the other"
    );
    assert!(lift_row(&mut scene, wearer(), 4, stored_row_item(0x00a2)));
    assert!(lift_row(&mut scene, wearer(), 6, stored_row_item(0x00b3)));
    assert!(
        worn_rows(&scene, wearer()).is_empty(),
        "and the point key leaves with its last item, as 751–766's `TryGetValue` leaves it"
    );
}

/// 796–797's append split before 799's call, and 1303–1305's `RezObject`
/// arguments: no ray, a nil target, the intersection flag set, nothing selected,
/// a nil group and the item the packet carried. Every field is compared and not
/// the request's shape, because a wrong implementation that dropped the append
/// bit or left the point unmasked would still answer a request.
#[test]
fn a_single_rez_masks_the_point_and_reads_the_append_bit() {
    let (mut scene, _feed, _save) = one_group_scene();
    let item = Uuid::from_u128(0x571e_1000_0000_4000_8000_0000_0000_00a1);

    for (raw, expected) in [
        (
            5u8,
            crate::inventory_rez::AttachmentRez {
                point: 5,
                append: false,
            },
        ),
        (
            5u8 | 0x80,
            crate::inventory_rez::AttachmentRez {
                point: 5,
                append: true,
            },
        ),
    ] {
        let request = single_rez(&mut scene, wearer(), item, raw)
            .unwrap_or_else(|| panic!("796–797 ran for the raw point {raw}"));
        assert_eq!(
            request,
            crate::inventory_rez::RezObjectRequest {
                agent: wearer(),
                item_id: item,
                group: Uuid::nil(),
                ray_start: [0.0; 3],
                ray_end: [0.0; 3],
                ray_target: Uuid::nil(),
                ray_end_is_intersection: true,
                rez_selected: false,
                attachment: Some(expected),
            },
            "case {raw:#04x}: the request 1303 builds, with the point masked and the append bit read off it"
        );
    }
}

/// 777–794's already-worn test reads the **appearance** and not the presence's
/// seated list, which is the pin's own reason for it: a viewer's startup attach
/// calls are ignored against the appearance while the objects are already on the
/// presence. The answer is the pin's null, which 9385's caller drops.
#[test]
fn a_single_rez_of_an_item_the_appearance_already_holds_answers_nothing() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);

    assert!(
        single_rez(&mut scene, wearer(), stored_row_item(0x00a1), 5).is_none(),
        "789–793 refuses the item the appearance already holds, and 782–786's \
         already-worn test runs ahead of 796's split"
    );
}

/// 765–766's `if (!Enabled) return null;`, which runs ahead of the debug line,
/// of the already-worn test and of the `RezObject` the internal builds at 1303.
/// The item rezzed is one the appearance does **not** hold, and that is what
/// makes the reading 763's: rezzed the row this test posted instead, 777–794
/// would answer the same `None` a few lines later, and a method that had lost
/// 763's return would still pass it. The arrival seats the wearer as well, so
/// 1435–1440's presence test is passed and 765–766 is what answers.
#[test]
fn a_single_rez_with_no_module_answers_nothing() {
    let mut scene = pre_arrival_scene();
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(!scene.attachments.enabled(), "nothing installed the module");

    assert!(
        single_rez(&mut scene, wearer(), stored_row_item(0x00b2), 5).is_none(),
        "763's return is the first thing the method does, and it refuses an item \
         777–794 would let through to the 1303 RezObject"
    );
}

/// 802–816: one slot per pair in the packet's own order, each the answer of
/// 763–800 inside the `foreach`, and a refused pair the `None` at its own index
/// rather than a shorter answer — which is what lets the region post the rest in
/// order. 815's save queue is raised on the frame thread behind the loop, so the
/// seat the worker answers behind lands inside the deadline.
#[test]
fn a_batch_answers_one_slot_per_item_in_the_packets_order_and_arms_the_save() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    let held = stored_row_item(0x00a1);
    let fresh = stored_row_item(0x00b2);
    post_rows(&mut scene, vec![stored_row(4, 0x00a1)]);
    arrive(&mut scene);
    assert!(
        !save_armed(&scene, wearer()),
        "the arrival arms no save of its own, so the batch's is the one read"
    );

    let answered = batch_rez(&mut scene, wearer(), &[(held, 5), (fresh, 6)]);

    assert_eq!(
        answered.len(),
        2,
        "802–816's `foreach` answers one slot per pair, including the refused one"
    );
    assert!(
        answered[0].is_none(),
        "the pair whose item the appearance already holds is 813's per-item null"
    );
    let request = answered[1].clone().expect("the second pair's own slot");
    assert_eq!(
        request.item_id, fresh,
        "the slots stay in the packet's order"
    );
    assert_eq!(
        request.attachment,
        Some(crate::inventory_rez::AttachmentRez {
            point: 6,
            append: false,
        }),
        "and each pair carries its own point"
    );
    assert!(
        save_armed(&scene, wearer()),
        "815's `QueueAppearanceSave` runs on the frame thread behind the loop"
    );
}

/// 804–805's return answers **no slots at all**, which is not two `None`s: the
/// region's loop skips a `None` and posts the rest, so an empty answer and a
/// vector of refusals are different facts and 815's save is behind the return.
/// The arrival runs first and seats the wearer, so 1447–1451's presence test is
/// passed and 804–805 is what answers; without it the handler's own refusal would
/// give this case the same two assertions and witness nothing of the gate.
#[test]
fn a_batch_with_no_module_answers_no_slots_and_arms_no_save() {
    let mut scene = pre_arrival_scene();
    let items = [(stored_row_item(0x00a1), 5u8), (stored_row_item(0x00b2), 6)];
    arrive(&mut scene);
    assert!(!scene.attachments.enabled(), "nothing installed the module");
    assert!(
        scene.presences.contains_key(&wearer()),
        "the arrival seated the wearer, so the refusal under test is 804–805's"
    );

    let answered = batch_rez(&mut scene, wearer(), &items);

    assert!(
        answered.is_empty(),
        "804–805's return carries no slots for the pairs that never ran"
    );
    assert!(
        !save_armed(&scene, wearer()),
        "815 is behind 804–805's return and never runs"
    );
}

/// 1435–1440: `remoteClient.SceneAgent is not ScenePresence sp`, answered with a
/// `LogError` and null. The scene is the one the region's call order leaves
/// before it posts — a viewer attached and no presence — and the module is
/// installed, so 765–766 would let the request through and the `None` can only be
/// the handler's. The second half is what makes that reading: the same request
/// once the arrival has seated the wearer is 1303's, so a handler that had lost
/// 1435–1440 answers `Some` in the first place and reddens the first assertion.
#[test]
fn a_single_rez_from_an_agent_the_frame_holds_no_presence_for_answers_nothing() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    let item = stored_row_item(0x00b2);
    assert!(
        !scene.presences.contains_key(&wearer()),
        "the viewer is attached and not arrived, so 1435's test has nothing to find"
    );

    assert!(
        single_rez(&mut scene, wearer(), item, 5).is_none(),
        "1435–1440 refuses ahead of 763's gate, and 9385's caller drops the null"
    );

    arrive(&mut scene);

    assert!(
        single_rez(&mut scene, wearer(), item, 5).is_some(),
        "the same request once the wearer is seated is the 1303 request"
    );
}

/// 1447–1451: the batch handler's else arm logs and calls nothing, so 811–814's
/// loop and 815's save queue are both behind the refusal. The save is the
/// assertion that carries the weight: `queue_appearance_save` skips only a child
/// presence, so a batch that reached it for an agent with no presence would arm
/// an appearance row write for an agent nothing removes, and the empty answer
/// alone would not show it.
#[test]
fn a_batch_from_an_agent_the_frame_holds_no_presence_for_answers_no_slots() {
    let mut scene = pre_arrival_scene();
    assert!(install_attach_module(&mut scene, attach_config(true, true)));
    let items = [(stored_row_item(0x00a1), 5u8), (stored_row_item(0x00b2), 6)];
    assert!(!scene.presences.contains_key(&wearer()));

    let answered = batch_rez(&mut scene, wearer(), &items);

    assert!(
        answered.is_empty(),
        "1447's else arm calls nothing, so 813's loop never runs"
    );
    assert!(
        !save_armed(&scene, wearer()),
        "815 is behind 1447–1451, so no appearance row write is armed for an \
         agent the frame holds no presence for"
    );
}
