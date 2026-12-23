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

use super::*;
use crate::terse::ViewerFeed;

/// The module's resolved section, the two reads `Initialise` (64–76) makes.
fn attach_config(enabled: bool, wear_replaces_all: bool) -> crate::attachments::AttachmentsModuleConfig {
    crate::attachments::AttachmentsModuleConfig {
        enabled,
        wear_replaces_all,
    }
}

/// Install a resolved section through the frame's own door and answer its
/// active state, as Q571b's report scene and Q571d's drop scene do.
fn install_attach_module(scene: &mut Scene, config: crate::attachments::AttachmentsModuleConfig) -> bool {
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
/// `CanTakeObject` (1977–1980) answers true for an owner, and that is the arm
/// the positive cases ride. A stranger's refusal is not built here — Q212's
/// take tests witness the ownership, god, friend and group arms of the same
/// method, and this row witnesses only that the handler calls it and sends the
/// one alert 1481 names, which the already-worn case does deterministically
/// through 1973–1975.
fn wearer() -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_0004)
}

fn other_agent(tail: u128) -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_0000 | tail)
}

/// The item id a worn group carries. Non-zero, because 720 lifts only a group
/// that came out of an inventory and a temp attachment's is zero.
fn worn_item() -> Uuid {
    Uuid::from_u128(0x571c_0000_0000_4000_8000_0000_0000_00a1)
}

/// One admitted group: a two-prim box the wearer owns. `from_item` is the
/// inventory item id 720's guard tests and 751 reads.
fn attach_group(uuid_tail: u128, from_item: Uuid) -> crate::ObjectGroup {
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

/// A cull setting with the viewer cache off, as the detach scene's is: the
/// offers below are read as full and terse updates and not as probes.
fn attach_interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

/// One seated viewer with an open circuit and default rights, the shape
/// `can_take` reads.
fn seat_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    scene
        .presences
        .insert(agent, Avatar::new(agent, pose_at([64.0, 64.0, 25.0]), false));
    let feed = Arc::new(ViewerFeed::with_objects(
        scene.board.clone(),
        Arc::clone(&scene.objects),
    ));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(true)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            first_name: "Dee".to_owned(),
            last_name: "Wear".to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: DeleteRights::default(),
        viewer_god: false,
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
/// the queue the appearance write arms.
fn attach_scene(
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
fn attach_post(scene: &mut Scene, agent: Uuid, local_id: u32, point: u8) {
    apply(Inbound::ObjectAttach { agent, local_id, point }, scene);
}

/// A group's root local id, resolved through the scene rather than assumed:
/// the allocation counter is the scene's own and a case that guessed it would
/// be reading the allocator and not the attach path.
fn root_of_uuid(scene: &Scene, uuid: Uuid) -> u32 {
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

/// The count of `region.attachments` refusals reported with the `refuse`
/// action, which is the bound's readout.
fn attachment_hits() -> u64 {
    let prefix = "ferroan_limit_hits_total{limit=\"region.attachments\",action=\"refuse\"} ";
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
        .unwrap_or(0)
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
        Ok(crate::attachments::ResolvedPoint { point: 2, pos: zero }),
    );
    // 644–647: the asked point equal to the saved last point restores the
    // stored position instead of zeroing it.
    assert_eq!(
        crate::attachments::resolve_point(1, 4, 1, attached, absolute),
        Ok(crate::attachments::ResolvedPoint { point: 1, pos: attached }),
    );
    // 650–654 then 657–661: asking 0 falls back to the stored point, and when
    // that is also zero to the saved last point with its position.
    // 650–654 keeps the absolute position: 637's zeroing needs an asked point
    // that is neither Default nor the stored one, and an asked point of 0 is
    // Default, so the offset the chain carries out is 628's own.
    assert_eq!(
        crate::attachments::resolve_point(0, 3, 0, attached, absolute),
        Ok(crate::attachments::ResolvedPoint { point: 3, pos: absolute }),
    );
    assert_eq!(
        crate::attachments::resolve_point(0, 0, 5, attached, absolute),
        Ok(crate::attachments::ResolvedPoint { point: 5, pos: attached }),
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
        Ok(crate::attachments::ResolvedPoint { point: 2, pos: zero }),
    );
    // 671–675: the bound refuses what the four steps left above `LastValid`,
    // which is what makes the refusal reachable at all — the mask leaves 0 to
    // 127 and the stored byte reaches 255.
    assert_eq!(crate::attachments::resolve_point(0, 56, 0, attached, absolute), Err(56));
    assert_eq!(crate::attachments::resolve_point(0, 0, 200, attached, absolute), Err(200));
    assert_eq!(crate::attachments::resolve_point(127, 0, 0, attached, absolute), Err(127));
    assert!(crate::attachments::resolve_point(55, 0, 0, attached, absolute).is_ok());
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
    assert_eq!(scene.objects.attachment_point(local), 1, "the root wears Chest");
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
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
    drain(&feed);
    attach_post(&mut scene, wearer(), local, 1);
    assert!(!scene.presences[&wearer()].attachments.holds(local));
    assert!(alerts_of(&feed).is_empty(), "the disabled gate sends nothing");

    // An id the scene holds no part for (1473–1475), which logs nothing.
    let (mut scene, feed, _save) = one_group_scene();
    drain(&feed);
    attach_post(&mut scene, wearer(), 1000, 1);
    assert_eq!(scene.attachments_count(wearer()), 0, "nothing is worn");
    assert!(alerts_of(&feed).is_empty(), "a missing part sends nothing");

    // A group already worn is not takeable (1973–1975), so the refusal lands
    // before 684's duplicate test and sends the one alert 1481 names.
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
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

/// A group an avatar sits on is not attachable (619–626): the count is above
/// zero, the request is refused and the group stays where it is.
#[test]
fn a_sat_group_is_refused() {
    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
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

/// 697–698 with the option off: the check stops at the first match, so one
/// group leaves and the other stays worn.
#[test]
fn wear_without_replaces_all_lifts_only_the_first() {
    let (mut scene, _feed, _save, a, b, c) = two_worn_at_chest(false, second_item());
    attach_post(&mut scene, wearer(), c, 1);
    assert_eq!(scene.attachments_count(wearer()), 2, "one left, one stays");
    assert!(
        scene.presences[&wearer()].attachments.holds(a)
            || scene.presences[&wearer()].attachments.holds(b),
        "one of the two is still worn"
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
    let (mut scene, _feed, asked) = scene_with_worn(37);
    let before = attachment_hits();
    attach_post(&mut scene, wearer(), asked, 1);
    assert_eq!(scene.attachments_count(wearer()), 38, "37 plus the admitted");
    assert_eq!(attachment_hits(), before, "the admitted one reports nothing");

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
            uuid: Uuid::from_u128(u128::from(index as u32) + 1),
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
        (a.join().expect("the first racer"), b.join().expect("the second racer"))
    });
    assert_ne!(admitted_a, admitted_b, "exactly one racer is admitted");
    assert_eq!(list.count(), 38, "the bound holds at 38");

    // A third arrival is refused on the re-read alone, with the count the lock
    // found and not one it inferred.
    assert_eq!(list.add_within(seat(1002), MAX), Err(38));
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
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
    let watcher = other_agent(5);
    let watcher_feed = seat_viewer(&mut scene, watcher);
    drain(&feed);
    drain(&watcher_feed);

    attach_post(&mut scene, wearer(), local, 31);

    assert_eq!(kills_of(&watcher_feed), vec![local], "the other client is told");
    assert!(kills_of(&feed).is_empty(), "the wearer is not");

    let (mut scene, feed, _save) = one_group_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
    let watcher_feed = seat_viewer(&mut scene, other_agent(6));
    drain(&feed);
    drain(&watcher_feed);
    attach_post(&mut scene, wearer(), local, 1);
    assert!(kills_of(&watcher_feed).is_empty(), "Chest is not a HUD point");
}

/// 1414 and 1415–1421: the appearance record carries the point the chain
/// resolved and the group's item id, and the save queue is armed behind the
/// `changed` answer. The asset is nil, because the scene holds no inventory
/// rows to read `AssetID` from (1409).
#[test]
fn the_wear_writes_the_appearance_record_and_arms_the_save() {
    let (mut scene, _feed, save_rx) = one_group_scene();
    let local = root_of_uuid(&scene, Uuid::from_u128(0x1111_1111_2222_4333_8444_5555_5555_5551));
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