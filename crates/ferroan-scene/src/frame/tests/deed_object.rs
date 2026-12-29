// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q757 (P5.6b): the `ObjectOwner` packet through the frame's own inbound
//! door — `Inbound::ObjectOwner`, applied by `Scene::apply_object_owner` in
//! `crate::frame::scene_object_owner`, gated by
//! [`crate::object_owner::can_deed_object`] and committed by
//! [`crate::StoredScene::object_owner`].
//!
//! Every expectation below is read off the pin's C# at the line the case
//! names, at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: the handler
//! `Scene.Inventory.cs` 3581–3653, its deed gate `PermissionsModule.cs`
//! 1198–1235 behind the `Scene.Permissions.cs` 1017–1033 facade,
//! `SceneObjectGroup.SetOwnerId` 3190–3206 and `SetGroup` 6597–6617,
//! `SceneObjectPartInventory.ChangeInventoryOwner` 234–261 and
//! `ChangeInventoryGroup` 267–292, `SceneObjectGroup.Inventory.cs` 477–484
//! with `SceneObjectPart.cs` 5645–5657 for the next-owner fold,
//! `SceneObjectGroup.cs` 4047–4063 and `SceneObjectPart.cs` 3404, 4224 for
//! the two branches' wire-CRC steps, and `LLClientView.cs` 11536–11547 for
//! what the circuit puts on the wire.
//!
//! There is no recording to replay against — the row's oracle is owed and
//! the lane report carries it as pending — so unlike the `*_replay` files
//! beside this one these cases hold their own fixture and read the pin
//! directly. The scenes are the hand-built ones [`scene_with`] and
//! [`StoredScene::admit`] make: no frame thread runs, so one post is exactly
//! one apply and each feed holds only what that apply sent.

use super::*;

use crate::object_owner::powers;
use crate::xml::blank_item;

/// The estate owner the test region's one parcel carries. It is not the
/// administrator: [`ParcelMap::is_administrator`] reads the installed
/// callback and the estate row is a different rule, so the stranger cases
/// below cannot pass by accident.
const ESTATE: Uuid = Uuid::from_u128(31);

/// The member who deeds, the administrator who may name an owner, and the
/// new owner the administrator names.
const MEMBER: Uuid = Uuid::from_u128(12);
const ADMIN: Uuid = Uuid::from_u128(11);
const NEW_OWNER: Uuid = Uuid::from_u128(23);

/// The group the linkset already names, and a group it does not.
const GROUP: Uuid = Uuid::from_u128(21);
const OTHER: Uuid = Uuid::from_u128(22);

/// A local id the region holds nothing under: `GetSceneObjectPart`'s null at
/// 3594–3596 and again at 3648–3650.
const MISSING: u32 = 999;

/// Where every part of the admitted linkset sits, and where the viewer
/// arrives over it.
const SEAT: [f32; 3] = [128.0, 128.0, 25.0];

/// A hand-built region: one 256 m parcel under [`ESTATE`], the administrator
/// and god-mode rules installed the way the region installs both — the two
/// callbacks `[Permissions]` folds into, which is what
/// [`Scene::is_god`] (3584's `Permissions.IsGod`) and
/// [`Scene::is_god_mode`] (`CanDeedObject`'s 1214 `sp.IsGod`) read — and one
/// admitted linkset of `count` parts owned by `owner` and sharing `group`.
///
/// `contents` gives the root one inventory row, and that row is the only part
/// whose serial moves: `ChangeInventoryOwner` (240–244) and
/// `ChangeInventoryGroup` (273–277) both return before the bump on an empty
/// inventory, so a part with no contents keeps the serial it loaded with.
/// `next_owner` is the word the next-owner fold narrows the three masks by
/// (`SceneObjectPart.cs` 5645–5657).
fn region(owner: Uuid, group: Uuid, count: u32, contents: bool, next_owner: u32) -> Scene {
    let parcels = Arc::new(crate::parcels::test_parcel_cover(ESTATE, 0));
    let mut scene = scene_with(&parcels);
    // The mode the gate runs its rules under. `PermissionMode::Enforce` is the
    // shipped `[Permissions]` section, and it is the only mode in which
    // `bypass_value` is not read first.
    scene.permission_mode = PermissionMode::Enforce;
    let administrator = ADMIN;
    parcels.set_administrator(Arc::new(move |agent| agent == administrator));
    let god = ADMIN;
    parcels.set_god_mode(Arc::new(move |agent| agent == god));

    let mut parts = Vec::new();
    for index in 0..count {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(0x757_0000 + u128::from(index));
        // The root's link number is 1 once the linkset has more than one part
        // and 0 when it does not, as the object-owners replay builds it.
        part.link_num = if index == 0 {
            i32::from(count > 1)
        } else {
            index as i32 + 1
        };
        part.name = format!("deed-{index}");
        part.group_position = SEAT;
        part.owner_id = owner;
        part.group_id = group;
        // Every mask word set, so the linkset is shared with its group and its
        // owner holds the transfer bit `CanDeedObject` asks for at 1221–1223.
        part.base_mask = u32::MAX;
        part.owner_mask = u32::MAX;
        part.group_mask = u32::MAX;
        part.everyone_mask = u32::MAX;
        part.next_owner_mask = next_owner;
        if contents && index == 0 {
            let mut item = blank_item(0);
            item.owner_id = owner;
            item.group_id = group;
            part.items.push(item);
        }
        parts.push(part);
    }

    let mut next = 200u32;
    scene.objects = Arc::new(StoredScene::admit(
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        || {
            let id = next;
            next += 1;
            id
        },
    ));
    scene
}

/// The local ids [`StoredScene::admit`] assigned, root first: the allocator
/// runs in part order, which is the order the group's parts were listed in.
fn ids(count: u32) -> Vec<u32> {
    (200..200 + count).collect()
}

/// The acting viewer, attached and arrived over the linkset, holding `powers`
/// in `group` — the login-time rights map the region fetched asynchronously
/// when the presence was created (`LLClientView.cs` 421 and 8474–8482, behind
/// `GroupMemberPowers` 562–574), and the map
/// [`crate::object_owner::DeedContext`]'s `memberships` callback reads. A zero
/// `powers` installs nothing, which is the unreachable group service leaving
/// the map empty.
fn viewer(scene: &mut Scene, agent: Uuid, group: Uuid, powers: u64) -> Arc<ViewerFeed> {
    // `open_stored_viewer`, and not [`open_viewer`]: a feed a test drains has
    // to read the same `StoredScene` the frame commits to, and `open_viewer`
    // builds its feed over an empty one, so its `take_update` and
    // `drain_properties` would find no part and report nothing the frame did
    // not send. The scene is built before this runs, so the clone below is
    // the one `region` admitted.
    let feed = open_stored_viewer(scene, agent);
    arrive_in(scene, agent, SEAT);
    if powers != 0 {
        scene
            .viewers
            .get_mut(&agent)
            .unwrap()
            .link
            .rights
            .groups
            .insert(group, powers);
    }
    feed
}

/// One `ObjectOwner` post through the inbound door, as the circuit makes it:
/// `HandleObjectOwner` (`LLClientView.cs` 11536–11547) reads the header's two
/// UUIDs and collects `ObjectData.ObjectLocalID` in packet order, duplicates
/// kept, and hands the three to the scene.
fn post(scene: &mut Scene, agent: Uuid, owner_id: Uuid, group_id: Uuid, local_ids: Vec<u32>) {
    apply(
        Inbound::ObjectOwner {
            agent,
            owner_id,
            group_id,
            local_ids,
        },
        scene,
    );
}

/// One part's stored words and the wire CRC the store's last revision left on
/// it. `revise_steps` (`prim_update.rs` 451–481) writes the old CRC plus the
/// branch's steps, so the difference between two readings is exactly the
/// steps that branch took.
///
/// The three tests below compare that difference against the pin's own counts
/// written as literals — one for the deed, two for the administrator's
/// set-owner — and not against `object_owner::DEED_STEPS` and
/// `object_owner::GOD_STEPS`. Those constants are what `OwnerPlan::steps`
/// returns and what the store then adds, so comparing against them would let
/// the implementation and the test move together and leave both wrong; the
/// literals are read off `SceneObjectPart.cs` 3404 and 4224 and are the only
/// witness either count has.
fn part_of(scene: &Scene, local_id: u32) -> (Arc<ObjectPart>, u32) {
    let view = scene.objects.view(local_id).unwrap();
    let crc = match view.update.as_ref() {
        Ok(update) => update.crc(),
        // A part whose block failed to build carries no CRC to step; every
        // part below builds, and an `Err` here would fail the owner and
        // group assertions beside it.
        Err(_) => 0,
    };
    (Arc::clone(&view.part), crc)
}

/// The roots the store has marked for the next save, which is what carries a
/// new owner across a restart: `OwnerID`, `GroupID` and `LastOwnerID` are
/// columns the existing save writes (`persist.rs` 1160, 1200, 1202), and
/// `stamp_changed` (`stored_scene.rs` 5333–5345) is the mark that puts the root
/// on the list the save reads. `StoredScene::admit` leaves that set empty, as
/// `a_removed_group_is_dirty_and_has_no_bodies` (`stored_scene.rs` 12440)
/// asserts before it removes anything, so every element here is this row's and
/// nothing the fixture left behind can stand in for it. The frame's physics
/// sync drains the same set and no test here runs one. The set carries a reason
/// per root since Q464's ground-detach fix (`PhysicsDirty`), and nothing a deed
/// writes is the pin's `ApplyPhysics` route, so this reader drops it and the
/// cases below stay about which roots are marked.
fn marked(scene: &Scene) -> Vec<u32> {
    scene
        .objects
        .take_physics_dirty()
        .into_iter()
        .map(|(root, _)| root)
        .collect()
}

/// The parts the feed's queued full updates carry, in dequeue order:
/// `ScheduleGroupForFullUpdate` (3617, 3635) offers one per part of the
/// group, the root included.
fn full_updates(feed: &ViewerFeed) -> Vec<Arc<ObjectPart>> {
    let mut parts = Vec::new();
    while let Some(update) = feed.take_update() {
        if let ViewerUpdate::Full { part, .. } = update {
            parts.push(part);
        }
    }
    parts
}

/// The local ids the asker's feed is waiting to send properties for, in
/// dequeue order. `ProcessEntityPropertyRequests` (`ProcessEntityUpdates`'s
/// property pass) pairs each object block with the physics part it came from,
/// so the id rides beside the block; an id the region does not hold is
/// skipped there and contributes nothing.
fn properties(feed: &ViewerFeed) -> Vec<u32> {
    feed.drain_properties(i32::MAX)
        .physics
        .iter()
        .map(|part| part.local_id)
        .collect()
}

/// The deed (`Scene.Inventory.cs` 3619–3643): a member holding `DeedObject`
/// deeds the linkset to the group it already names, and the group ends up
/// owning every part — the root included, because both of the pin's per-part
/// loops walk `sog.Parts` (695–699), which is the whole linkset in insertion
/// order with the root first (2900).
///
/// The next-owner fold runs at 3633 and the contents move at 3640; the group
/// id is **not** written, which is the pin's own commented-out `GroupMask`
/// line at 3626–3628 and `docs/found/Q757.md`'s sixth bullet, and the gate at
/// `PermissionsModule.cs` 1206–1208 has already proved the object names the
/// target group. `docs/found/Q757.md`'s fifth bullet is the serial: this
/// branch bumps it once, where the administrator's branch bumps it twice.
#[test]
fn a_member_deeds_a_linked_prim_and_the_group_owns_every_part() {
    // Every permission but transfer, so the fold at 5645–5657 has a bit to
    // clear on all three masks.
    let mut scene = region(MEMBER, GROUP, 2, true, !ferroan_types::PERM_TRANSFER);
    let feed = viewer(&mut scene, MEMBER, GROUP, powers::DEED_OBJECT);
    let before: Vec<(Arc<ObjectPart>, u32)> =
        ids(2).iter().map(|id| part_of(&scene, *id)).collect();
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, MEMBER, Uuid::nil(), GROUP, vec![201, 200]);

    for (local_id, (_, old_crc)) in ids(2).into_iter().zip(before) {
        let (part, crc) = part_of(&scene, local_id);
        // 3624's `SetOwnerId` (3190–3206) over every part of `sog.Parts`.
        assert_eq!(part.owner_id, GROUP, "3624 owns part {local_id}");
        // The previous owner is recorded, and 3199's inner test keeps a part
        // whose group already equals its owner from recording that group.
        assert_eq!(part.last_owner_id, MEMBER, "3200 records part {local_id}");
        // 3619–3643 writes no group: the contents keep the one they carried.
        assert_eq!(part.group_id, GROUP, "the deed names no group");
        // 3633's fold: the three words narrow by `next_owner_mask` and the
        // group's word is zeroed (5653–5657).
        assert_eq!(
            part.owner_mask & ferroan_types::PERM_TRANSFER,
            0,
            "5655 narrowed part {local_id}"
        );
        assert_eq!(part.group_mask, 0, "5657 zeroed part {local_id}");
        // 3635 → `ScheduleGroupForFullUpdate` (4047–4063) → 3404, once: the
        // deed branch never reaches `SetGroup`, so 4224 does not run.
        assert_eq!(
            crc.wrapping_sub(old_crc),
            1,
            "3635 stepped part {local_id} once"
        );
    }

    let (root, _) = part_of(&scene, 200);
    assert_eq!(root.items.len(), 1, "the row survived");
    // 3640's `ChangeInventoryOwner` (234–261): the owner moves, the previous
    // one is recorded, the two grant words are zeroed (252–253) and the
    // serial moves last (259) — once, on this branch.
    assert_eq!(root.items[0].owner_id, GROUP, "255 moved the row");
    assert_eq!(root.items[0].last_owner_id, MEMBER, "258 recorded it");
    assert_eq!(root.items[0].perms_mask, 0, "252 cleared the grant");
    assert_eq!(
        root.items[0].perms_granter,
        Uuid::nil(),
        "253 cleared the grant"
    );
    assert_eq!(root.items[0].group_id, GROUP, "6607 did not run");
    assert_eq!(root.inventory_serial, Some(1), "259 once");
    // The child has no contents, so 240–244 returns before the bump.
    let (child, _) = part_of(&scene, 201);
    assert_eq!(child.inventory_serial, None, "240–244 on an empty part");

    // 3617 and 3635: a full update per part of the group, the root included.
    let offered = full_updates(&feed);
    assert_eq!(
        offered.iter().map(|part| part.local_id).collect::<Vec<_>>(),
        vec![200, 201],
        "one full update per part"
    );
    assert_eq!(
        offered[0].owner_id, GROUP,
        "and the full update carries the deeded owner"
    );

    // 3646–3652: the asker hears the new properties for every id it listed.
    assert_eq!(properties(&feed), vec![201, 200], "3651 answered the asker");

    // The mark the next save reads, so the deeded owner survives a restart;
    // the save itself is existing code this row does not change.
    assert_eq!(marked(&scene), vec![200], "the deeded root is marked");
}

/// A refusal leaves the object where it was — and still answers the asker,
/// because 3621–3622's `continue` skips only this group's writes and the
/// second walk at 3646–3652 runs over the raw list whatever the gate said.
///
/// `CanDeedObject` asks for `DeedObject` at 1231 and nothing else, so a
/// member whose role carries the land powers is refused: the bit is 36 and no
/// other.
#[test]
fn a_refused_deed_leaves_the_object_but_still_answers_the_asker() {
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    let feed = viewer(
        &mut scene,
        MEMBER,
        GROUP,
        crate::parcels::ownership::powers::LAND_DEED,
    );
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, MEMBER, Uuid::nil(), GROUP, vec![200]);

    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    assert_eq!(part.owner_id, MEMBER, "3624 did not run");
    assert_eq!(part.group_mask, u32::MAX, "3633 did not run");
    assert_eq!(part.items[0].owner_id, MEMBER, "3640 did not run");
    assert_eq!(part.inventory_serial, None, "259 did not run");
    assert_eq!(crc, old_crc, "3635 did not run");
    assert!(full_updates(&feed).is_empty(), "no group was scheduled");
    // The refusal still answers: 3651 ran over the raw list.
    assert_eq!(properties(&feed), vec![200], "3646–3652 ran anyway");
    // And a refusal marks nothing: the gate's `continue` at 3621–3622 skips the
    // store's branch body, and that body's stamp is the only mark there is.
    assert!(
        marked(&scene).is_empty(),
        "the gate's continue skipped the store"
    );
}

/// An administrator naming a new owner (3604–3618), and everyone else who
/// names one getting nothing at all: 3584–3588 reads
/// `Permissions.IsGod(remoteClient.AgentId)` — the administrator rule, which
/// Ferroan resolves to [`Scene::is_god`] — and its refusal is a `return`, so
/// neither walk runs and the asker is not even answered. That is the
/// difference between this case and the one above.
#[test]
fn a_caller_who_is_not_an_administrator_gets_nothing_at_all() {
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    let feed = viewer(&mut scene, MEMBER, GROUP, powers::DEED_OBJECT);
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, MEMBER, NEW_OWNER, GROUP, vec![200]);

    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    assert_eq!(part.owner_id, MEMBER, "3606 did not run");
    assert_eq!(part.group_id, GROUP, "3607 did not run");
    assert_eq!(part.items[0].owner_id, MEMBER, "3613 did not run");
    assert_eq!(crc, old_crc, "3617 did not run");
    assert!(full_updates(&feed).is_empty(), "3617 did not run");
    // The pin's `return` at 3587, not a `continue`: the second walk never
    // reaches 3651 either.
    assert!(properties(&feed).is_empty(), "3587 returns before 3646");
    // A `return`, not a `continue`: neither walk ran, so nothing is marked.
    assert!(marked(&scene).is_empty(), "3587 returns before any write");
}

/// The administrator's branch: the owner and the group both move, the
/// contents move with them, and the wire CRC takes **two** steps per part
/// where the deed takes one — `SetGroup` (6606) reaches
/// `SceneObjectPart.SetGroup`'s own `++PseudoCRC` (4224) before
/// `ScheduleGroupForFullUpdate` runs (3617 → 3404). The two inventory
/// writers bump the serial on opposite sides of their loops (278 before, 259
/// after), so a part with contents moves twice and an empty part not at all.
#[test]
fn an_administrator_naming_an_owner_moves_owner_group_and_contents() {
    let mut scene = region(MEMBER, GROUP, 2, true, u32::MAX);
    let feed = viewer(&mut scene, ADMIN, GROUP, 0);
    let before: Vec<(Arc<ObjectPart>, u32)> =
        ids(2).iter().map(|id| part_of(&scene, *id)).collect();
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, ADMIN, NEW_OWNER, Uuid::nil(), vec![200, 201]);

    for (local_id, (_, old_crc)) in ids(2).into_iter().zip(before) {
        let (part, crc) = part_of(&scene, local_id);
        assert_eq!(part.owner_id, NEW_OWNER, "3606 owns part {local_id}");
        // 3607's `SetGroup` (6597–6617) writes whatever group the packet
        // named, and this one named none, so the linkset is un-grouped. The
        // branch carries no permission check of its own.
        assert_eq!(part.group_id, Uuid::nil(), "3607 un-groups part {local_id}");
        // 3607's `SetGroup` reaches 6606's `SceneObjectPart.SetGroup`
        // (4217–4230), which increments at 4224, and 3617's schedule
        // increments again at 3404.
        assert_eq!(
            crc.wrapping_sub(old_crc),
            2,
            "4224 then 3404 stepped part {local_id} twice"
        );
    }

    let (root, _) = part_of(&scene, 200);
    // 6607's `ChangeInventoryGroup` (267–292) moves the row's group and bumps
    // the serial first, then 3613's `ChangeInventoryOwner` (234–261) moves
    // the owner and bumps again at 259.
    assert_eq!(root.items[0].owner_id, NEW_OWNER, "3613 moved the row");
    assert_eq!(root.items[0].group_id, Uuid::nil(), "6607 moved the row");
    assert_eq!(root.inventory_serial, Some(2), "278 then 259");

    // The child has no contents, so both writers return before their bumps
    // (273–277 and 240–244) and the part keeps the serial it loaded with.
    let (child, _) = part_of(&scene, 201);
    assert_eq!(child.inventory_serial, None, "both writers returned early");

    let offered = full_updates(&feed);
    assert_eq!(
        offered.iter().map(|part| part.local_id).collect::<Vec<_>>(),
        vec![200, 201],
        "one full update per part"
    );
    assert_eq!(
        offered[0].owner_id, NEW_OWNER,
        "and the full update carries the new owner"
    );
    assert_eq!(properties(&feed), vec![200, 201], "3651 answered the asker");
    // The administrator's branch marks the same root the deed's does: the
    // stamp is the store's, and both branches reach it once per group.
    assert_eq!(marked(&scene), vec![200], "the new owner is marked");
}

/// The packet's list comes from outside. The dedupe walk (3592–3600)
/// collapses two prims of one linkset to one group, so the branch runs once
/// and the serial and the CRC move once; an id the region does not hold is
/// skipped there (3594–3596) and skipped again in the second walk
/// (3648–3650).
///
/// The duplicate the second walk does keep is a recorded divergence, not a
/// match: the pin sends the same properties twice (3651 over the raw list)
/// and Ferroan's property feed keeps one queued slot per local id, so it
/// lands once. `docs/found/Q757.md`'s seventh bullet.
#[test]
fn two_prims_of_one_linkset_count_once_and_an_id_the_region_lacks_is_skipped() {
    let mut scene = region(MEMBER, GROUP, 2, true, u32::MAX);
    let feed = viewer(&mut scene, MEMBER, GROUP, powers::DEED_OBJECT);
    // The child resolves to the root, which is what the pin's
    // `part.ParentGroup` (3598) compares.
    assert_eq!(scene.objects.root_local(201), Some(200), "one linkset");
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    post(
        &mut scene,
        MEMBER,
        Uuid::nil(),
        GROUP,
        vec![201, 201, 200, MISSING],
    );

    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    assert_eq!(part.owner_id, GROUP, "the branch ran once");
    assert_eq!(part.inventory_serial, Some(1), "259 ran once, not twice");
    assert_eq!(crc.wrapping_sub(old_crc), 1, "3635 ran once, not twice");
    assert_eq!(full_updates(&feed).len(), 2, "one offer per part, once");
    // The missing id contributes no block, and the repeated id contributes
    // one rather than two.
    let mut heard = properties(&feed);
    heard.sort_unstable();
    assert_eq!(heard, vec![200, 201], "the duplicate coalesced");
    // One group, so one mark: a repeated id does not stamp the root twice.
    assert_eq!(marked(&scene), vec![200], "the branch ran once");
}

/// The gate's own order, on the two conditions a member with the power still
/// fails. 1206–1208 refuses a group the object does not name — which is why
/// the deed branch needs no group write — and 1225–1228 refuses a caller the
/// viewer's membership cache does not hold, which is what an unreachable
/// group service leaves: the region fetched the map asynchronously when the
/// presence was created, so the frame never waits and the answer is no.
#[test]
fn the_gate_refuses_a_foreign_group_and_a_missing_membership() {
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    let feed = viewer(&mut scene, MEMBER, OTHER, powers::DEED_OBJECT);
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    // 1206–1208: the member holds `DeedObject` in `OTHER`, but the object
    // names `GROUP`.
    post(&mut scene, MEMBER, Uuid::nil(), OTHER, vec![200]);
    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    assert_eq!(part.owner_id, MEMBER, "1206–1208 refused");
    assert_eq!(crc, old_crc, "3635 did not run");
    assert_eq!(properties(&feed), vec![200], "the second walk still ran");

    // 1225–1228: the right group, and no membership at all.
    post(&mut scene, MEMBER, Uuid::nil(), GROUP, vec![200]);
    let (part, crc) = part_of(&scene, 200);
    assert_eq!(part.owner_id, MEMBER, "1225–1228 refused");
    assert_eq!(crc, old_crc, "3635 did not run");
    // Both refusals left the object where it was, so neither marked anything.
    assert!(marked(&scene).is_empty(), "neither refusal wrote");
}

/// A second agent, carrying the god mark and nothing else. [`region`] installs
/// both god rules for `ADMIN`, which is what the shipped `[Permissions]`
/// section does, so every case above names one agent for both and cannot tell
/// the two reads apart. The two rules are different predicates behind the same
/// pair of callbacks: [`Scene::is_god`] (3584's `Permissions.IsGod`) and
/// [`Scene::is_god_mode`] (`CanDeedObject`'s 1214 `sp.IsGod`).
const GODMARK: Uuid = Uuid::from_u128(33);

/// Install the god mark for `agent` alone and leave the administrator rule
/// where [`region`] put it, so the two reads can be given different answers.
/// This re-installs the callback the way the region does, from the same parcel
/// map, rather than reaching into the scene's own god state.
fn god_mark(scene: &Scene, agent: Uuid) {
    scene
        .parcels
        .as_ref()
        .expect("the fixture installs a parcel map")
        .set_god_mode(Arc::new(move |other| other == agent));
}

/// The caller the two god reads disagree about: god-marked, not an
/// administrator, and holding no membership at all.
///
/// 3584 gates only on `ownerID.IsNotZero()` (3586), so a caller who names no
/// owner reaches the deed branch whatever their standing, and there 1214 admits
/// on `sp.IsGod` — the mark — before the gate asks who owns the object (1218)
/// or whether the caller holds the group (1225–1228). The CRC stepping **once**
/// is the other half of the witness: 3584 answered no for this caller, so the
/// god branch at 3604 never ran and 3635 stepped alone. Collapse either read
/// into the other and this case fails — on the administrator rule the gate
/// falls past 1218 and is refused at 1225–1228, and on the mark 3584 admits and
/// 4224 then 3404 step twice. `docs/found/Q757.md`'s eighth bullet.
#[test]
fn a_god_marked_caller_with_no_membership_deeds_on_the_deed_branch() {
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    god_mark(&scene, GODMARK);
    // powers 0 installs no membership, so 1225–1228 would refuse a caller the
    // mark does not admit.
    let feed = viewer(&mut scene, GODMARK, GROUP, 0);
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, GODMARK, Uuid::nil(), GROUP, vec![200]);

    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    assert_eq!(part.owner_id, GROUP, "1214 admitted and 3624 deeded");
    assert_eq!(part.items[0].owner_id, GROUP, "3640 moved the contents");
    assert_eq!(crc.wrapping_sub(old_crc), 1, "3635 ran once, not twice");
    // 3607 did not run: the group the packet named is the one the object
    // already carried, so nothing wrote it and the branch's absent group write
    // stands.
    assert_eq!(part.group_id, GROUP, "the deed branch writes no group");
    assert_eq!(properties(&feed), vec![200], "3651 answered the asker");
    assert_eq!(marked(&scene), vec![200], "one group, one mark");
}

/// The other half of the split: an administrator who carries no god mark. 3584
/// admits on the administrator rule, so 3606 moves the owner and 3607 the group
/// whatever the mark says. Were 3584 to read the mark instead, this caller
/// would fail the `ownerID.IsNotZero()` test at 3586 and 3587 would return
/// before either walk ran, leaving the owner where it was and stepping nothing.
#[test]
fn an_administrator_with_no_god_mark_still_takes_the_god_branch() {
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    god_mark(&scene, GODMARK);
    let feed = viewer(&mut scene, ADMIN, GROUP, 0);
    let before = part_of(&scene, 200);
    let _ = feed.take_avatar_packets(usize::MAX);

    post(&mut scene, ADMIN, NEW_OWNER, Uuid::nil(), vec![200]);

    let (part, crc) = part_of(&scene, 200);
    let (_, old_crc) = before;
    // 3584 admitted on the administrator rule, so both writes ran.
    assert_eq!(part.owner_id, NEW_OWNER, "3606 ran");
    assert_eq!(part.group_id, Uuid::nil(), "3607 un-grouped");
    assert_eq!(part.items[0].owner_id, NEW_OWNER, "3613 moved the row");
    // 6607's `ChangeInventoryGroup` bumps at 278 before its loop and 3613's
    // `ChangeInventoryOwner` at 259 after its own.
    assert_eq!(part.inventory_serial, Some(2), "278 then 259");
    assert_eq!(
        crc.wrapping_sub(old_crc),
        2,
        "4224 then 3404 stepped the part twice"
    );
    assert_eq!(marked(&scene), vec![200], "the new owner is marked");
}

/// The region under `[Permissions] serverside_object_permissions = false`,
/// which installs [`PermissionMode::Bypass`] (`crates/ferroan-region/src/main.rs`
/// 463–468 over `config.rs` 2214–2218), and the facade's refusals still in
/// front of it.
///
/// `Scene.Permissions.cs` 1022–1023 sits inside `if (handler is not null)` and
/// ahead of the handler loop, so `PermissionsModule.cs` 1201's bypass return is
/// reached only by a caller with a presence and a target that is not zero. Both
/// are packet-shaped: the circuit reads `OwnerID` and `GroupID` straight out of
/// the header (`LLClientView.cs` 11536–11547), so a connected viewer can name no
/// owner and no group, and an agent the region holds no presence for can post
/// through its own session. Admitting either reaches
/// [`crate::object_owner::plan_deed`] with a nil group, which would rewrite the
/// owner, the next-owner fold and the contents' owner to nil; the pin leaves the
/// object where it is and the second walk at 3646–3652 still answers.
///
/// The third post is the control: the same mode, the same object and the same
/// asker with a live target deed, so the two refusals above are 1022's and not a
/// bypass region refusing everything.
#[test]
fn a_bypass_region_refuses_a_nil_group_deed_and_an_absent_asker() {
    // An agent the region holds no presence for, so `client.SceneAgent is null`
    // (1022) and the module's 1203 `sp is null` both answer before either mode
    // arm's rules can.
    let stranger = Uuid::from_u128(41);
    let mut scene = region(MEMBER, GROUP, 1, true, u32::MAX);
    scene.permission_mode = PermissionMode::Bypass;
    // `powers::DEED_OBJECT` in the object's own group, and `region` owns the
    // linkset to `MEMBER`: every rule below the facade's would admit this
    // asker, so nothing but 1022 stands between the two posts below and a write.
    let feed = viewer(&mut scene, MEMBER, GROUP, powers::DEED_OBJECT);
    let before = part_of(&scene, 200);
    let (_, old_crc) = before;

    // 1022's `client.SceneAgent is null`. The asker has no feed, so the second
    // walk answers nobody and queues nothing.
    post(&mut scene, stranger, Uuid::nil(), GROUP, vec![200]);
    let (part, crc) = part_of(&scene, 200);
    assert_eq!(
        part.owner_id, MEMBER,
        "3624 did not run for an absent asker"
    );
    assert_eq!(crc, old_crc, "3635 did not run");
    assert!(marked(&scene).is_empty(), "the refusal wrote nothing");

    // 1022's `targetGroupID.IsZero()`: the packet names no owner, so the deed
    // branch runs, and names no group.
    post(&mut scene, MEMBER, Uuid::nil(), Uuid::nil(), vec![200]);
    let (part, crc) = part_of(&scene, 200);
    // A nil target admitted here would put the group into these three words.
    assert_eq!(
        part.owner_id, MEMBER,
        "3624 did not rewrite the owner to nil"
    );
    assert_eq!(part.group_id, GROUP, "the linkset keeps the group it names");
    assert_eq!(part.items[0].owner_id, MEMBER, "3640 did not move the row");
    assert_eq!(part.inventory_serial, None, "259 did not run");
    assert_eq!(crc, old_crc, "3635 did not run");
    assert!(full_updates(&feed).is_empty(), "no group was scheduled");
    // The refusal is the pin's `continue` (3622), not its `return`: the second
    // walk still answers the asker over the raw list.
    assert_eq!(properties(&feed), vec![200], "3646–3652 ran anyway");
    assert!(
        marked(&scene).is_empty(),
        "the gate's continue skipped the store"
    );

    // The control: bypass admits the same asker's deed to the group the object
    // already names, one wire-CRC step (3635) and no `SetGroup` (4224).
    post(&mut scene, MEMBER, Uuid::nil(), GROUP, vec![200]);
    let (part, crc) = part_of(&scene, 200);
    assert_eq!(part.owner_id, GROUP, "3624 deeded under bypass");
    assert_eq!(part.group_id, GROUP, "the deed branch writes no group");
    assert_eq!(part.items[0].owner_id, GROUP, "3640 moved the row");
    assert_eq!(crc.wrapping_sub(old_crc), 1, "3635 stepped once");
    assert_eq!(properties(&feed), vec![200], "3651 answered the asker");
    assert_eq!(marked(&scene), vec![200], "one group, one mark");
}
