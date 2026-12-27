// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! A linked object out of the inventory (Q851): the `linked-single` case Q73's
//! rez oracle recorded and `Scene::rez_inventory` refused until now, driven
//! through the real door — the queue slot, the plan, the commit, the offer and
//! the backup — and read against the recording rather than a round trip.
//!
//! The plan half of every case is replayed case by case in
//! [`crate::inventory_rez`]'s fixture tests, and
//! `ferroan_writes_the_assets_the_csharp_rez_read` proves Ferroan writes back
//! the very asset these tests feed, byte for byte. What was missing was the
//! insert half, which refused every group of more than one part. These tests
//! hand [`TerrainFrame::rez_from_inventory`] the item and the asset bytes the
//! pinned `BasicInventoryAccessModule.RezObject` read, and then compare what
//! landed — the runtime linkset, the open viewers' blocks, the prims the frame
//! would give a body and the saved group — field by field with what
//! `Scene.GetObjectsToRez`, `SceneGraph.AddSceneObject` and
//! `SceneObjectGroup.AttachToScene` left (`InventoryAccessModule.cs`
//! 944–1135 at Pin10 `7dbaf74dd6`).
//!
//! Two clauses of the row the recording cannot witness, said here so no test
//! claims them: its two parts carry an empty task inventory, so the `on_rez`
//! seeds of **every** part are witnessed by a test that builds the asset with
//! the writer the recording proves, and no case is an attachment, so the seat
//! is witnessed by a test that sets the packet's own attachment bit. Neither
//! replays a recording; both say so. What stays pending is a coalesced asset
//! whose member is a linkset, which no case and no test here reaches.

use super::*;
use crate::inventory_rez::{RezAsset, RezFromInventory, RezItem};

/// The recording, as it stands on this branch.
fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../../../fixtures/rez/cases.json"))
        .expect("the rez fixture is JSON")
}

fn case_named(name: &str) -> serde_json::Value {
    fixture()["cases"]
        .as_array()
        .expect("the fixture holds a case list")
        .iter()
        .find(|entry| entry["input"]["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture holds no {name} case"))
        .clone()
}

/// The `linked-single` case: one inventory item whose asset is a two-part
/// linkset — the case Q73 recorded, and the scene refused while it held a
/// post-startup object as one part.
fn linked_case() -> serde_json::Value {
    let case = case_named("linked-single");
    assert_eq!(
        case["input"]["linked"].as_bool(),
        Some(true),
        "the case is the pin's linked object, not a plain box"
    );
    assert_eq!(
        case["input"]["groupCount"].as_i64(),
        Some(1),
        "one group, so the coalesced refusals do not apply"
    );
    assert_eq!(
        case["expected"]["groups"]
            .as_array()
            .expect("one group")
            .len(),
        1
    );
    case
}

fn uuid_of(value: &serde_json::Value) -> Uuid {
    Uuid::parse_str(value.as_str().expect("a recorded uuid"))
        .unwrap_or_else(|error| panic!("the recorded uuid does not parse: {error}"))
}

fn vector_of(value: &serde_json::Value) -> [f32; 3] {
    let rows = value.as_array().expect("a recorded vector");
    [
        rows[0].as_f64().expect("x") as f32,
        rows[1].as_f64().expect("y") as f32,
        rows[2].as_f64().expect("z") as f32,
    ]
}

/// The request the packet's post fills for the recorded case: the item the C#
/// module read after the owner overwrite, and the asset bytes it read, NUL
/// included the way `Utils.BytesToString` takes them.
fn rez_of(case: &serde_json::Value) -> RezFromInventory {
    let input = &case["input"]["rez"];
    let item = &case["expected"]["item"];
    let asset = &fixture()["assets"][case["expected"]["asset"].as_str().expect("an asset key")];
    let mut data = asset["xml"]
        .as_str()
        .expect("the asset holds xml")
        .to_owned()
        .into_bytes();
    if asset["nul"].as_bool().expect("the asset's nul flag") {
        data.push(0);
    }
    RezFromInventory {
        attachment: None,
        item: RezItem {
            id: uuid_of(&item["id"]),
            asset_id: uuid_of(&item["assetId"]),
            folder: uuid_of(&item["folder"]),
            // `RezObject` overwrites the owner with the rezzer (924); the
            // recording's item is the rezzer's own, so the two agree.
            owner: uuid_of(&item["owner"]),
            name: item["name"].as_str().expect("name").to_owned(),
            description: item["description"]
                .as_str()
                .expect("the description")
                .to_owned(),
            current_permissions: item["currentPermissions"].as_u64().expect("current") as u32,
            base_permissions: item["basePermissions"].as_u64().expect("base") as u32,
            next_permissions: item["nextPermissions"].as_u64().expect("next") as u32,
            everyone_permissions: item["everyOnePermissions"].as_u64().expect("everyone") as u32,
            group_permissions: item["groupPermissions"].as_u64().expect("group") as u32,
            flags: item["flags"].as_u64().expect("flags") as u32,
            sale_type: item["saleType"].as_u64().expect("sale type") as u8,
            sale_price: item["salePrice"].as_i64().expect("sale price") as i32,
        },
        asset: RezAsset::Data(data),
        ray_start: vector_of(&input["rayStart"]),
        ray_end: vector_of(&input["rayEnd"]),
        ray_target: Uuid::nil(),
        ray_end_is_intersection: input["rayEndIsIntersection"]
            .as_bool()
            .expect("the intersection flag"),
        rez_selected: input["rezSelected"].as_bool().expect("the selection"),
        // The packet's `GroupID` and target: `false` in the recording, which
        // the reader spells as the nil uuid.
        group: Uuid::nil(),
        propagate: input["propagate"].as_bool().expect("propagate"),
        bypass: input["bypass"].as_bool().expect("bypass"),
        region_name: "Fixture".to_owned(),
    }
}

/// One recorded part against the part the frame landed, field for field: the
/// columns `DescribePart` writes and the frame keeps, which is every field the
/// row names — position, rotation, permissions, group and last owner.
fn check_recorded_part(part: &ObjectPart, want: &serde_json::Value, label: &str) {
    assert_eq!(
        part.link_num,
        want["linkNum"].as_i64().expect("link number") as i32,
        "{label} link number"
    );
    assert_eq!(
        part.name,
        want["name"].as_str().expect("name"),
        "{label} name"
    );
    assert_eq!(
        part.description,
        want["description"].as_str().expect("description"),
        "{label} description"
    );
    assert_eq!(part.owner_id, uuid_of(&want["ownerId"]), "{label} owner");
    assert_eq!(
        part.last_owner_id,
        uuid_of(&want["lastOwnerId"]),
        "{label} last owner"
    );
    assert_eq!(part.rezzer_id, uuid_of(&want["rezzerId"]), "{label} rezzer");
    assert_eq!(part.group_id, uuid_of(&want["groupId"]), "{label} group");
    assert_eq!(
        part.base_mask,
        want["baseMask"].as_u64().expect("base mask") as u32,
        "{label} base mask"
    );
    assert_eq!(
        part.owner_mask,
        want["ownerMask"].as_u64().expect("owner mask") as u32,
        "{label} owner mask"
    );
    assert_eq!(
        part.group_mask,
        want["groupMask"].as_u64().expect("group mask") as u32,
        "{label} group mask"
    );
    assert_eq!(
        part.everyone_mask,
        want["everyoneMask"].as_u64().expect("everyone mask") as u32,
        "{label} everyone mask"
    );
    assert_eq!(
        part.next_owner_mask,
        want["nextOwnerMask"].as_u64().expect("next owner mask") as u32,
        "{label} next owner mask"
    );
    assert_eq!(
        part.sale_type,
        want["saleType"].as_u64().expect("sale type") as u8,
        "{label} sale type"
    );
    assert_eq!(
        part.sale_price,
        want["salePrice"].as_i64().expect("sale price") as i32,
        "{label} sale price"
    );
    assert_eq!(
        part.from_user_inventory_item_id,
        uuid_of(&want["fromUserInventoryItemId"]),
        "{label} links back to the item"
    );
    assert_eq!(
        part.shape.state as u32,
        want["shapeState"].as_u64().expect("shape state") as u32,
        "{label} shape state"
    );
    assert_eq!(
        part.shape.last_attach_point,
        want["lastAttachPoint"].as_u64().expect("attach point") as u8,
        "{label} attach point"
    );
    assert_eq!(
        part.attached_pos,
        vector_of(&want["attachedPos"]),
        "{label} attached position"
    );
    assert_eq!(
        part.offset,
        vector_of(&want["offsetPosition"]),
        "{label} offset"
    );
    assert_eq!(part.shape.scale, vector_of(&want["scale"]), "{label} scale");
    let rotation = want["rotation"].as_array().expect("a rotation");
    assert_eq!(
        part.rotation,
        [
            rotation[0].as_f64().expect("x") as f32,
            rotation[1].as_f64().expect("y") as f32,
            rotation[2].as_f64().expect("z") as f32,
            rotation[3].as_f64().expect("w") as f32,
        ],
        "{label} rotation"
    );
}

/// Two local ids read as one linkset: the root first, the child under it.
fn pair(frame: &TerrainFrame, ids: &[u32]) -> (u32, Arc<ObjectPart>, u32, Arc<ObjectPart>) {
    let group = shape(frame, ids);
    assert_eq!(
        group.1.parent_id, 0,
        "the root's parent is 0 (AttachToScene), nothing wearing it"
    );
    group
}

/// The same two ids with the shape only: two parts, the child under the root.
/// The root's own parent belongs to the caller, because a seat re-parents it to
/// the wearer (`AttachmentsModule.cs` 1144's `sp.LocalId`) and a group the
/// region rezzed onto the ground has 0 there.
fn shape(frame: &TerrainFrame, ids: &[u32]) -> (u32, Arc<ObjectPart>, u32, Arc<ObjectPart>) {
    assert_eq!(
        ids.len(),
        2,
        "the pin added one group of two parts (1111), not two objects"
    );
    let mut parts: Vec<(u32, Arc<ObjectPart>)> = ids
        .iter()
        .map(|&id| (id, frame.objects.view(id).expect("a part").part))
        .collect();
    parts.sort_by_key(|(_, part)| part.link_num);
    assert_eq!(parts[0].1.link_num, 1, "the root is link number one");
    assert_eq!(parts[1].1.link_num, 2, "the child is link number two");
    let (root_id, root) = &parts[0];
    let (child_id, child) = &parts[1];
    assert_eq!(
        child.parent_id, *root_id,
        "the child's parent is the new root"
    );
    (*root_id, Arc::clone(root), *child_id, Arc::clone(child))
}

/// The runtime linkset the recorded rez left.
fn landed(frame: &TerrainFrame) -> (u32, Arc<ObjectPart>, u32, Arc<ObjectPart>) {
    pair(frame, &frame.objects.runtime_ids())
}

/// The same two parts in a region stood up from the save, under the ids the
/// store gives them after the restart.
fn restored(frame: &TerrainFrame, uuids: &[Uuid]) -> (u32, Arc<ObjectPart>, u32, Arc<ObjectPart>) {
    let ids: Vec<u32> = uuids
        .iter()
        .filter_map(|uuid| frame.objects.local_id_of_uuid(*uuid))
        .collect();
    pair(frame, &ids)
}

/// Q851's first evidence clause: the case Q73 recorded and refused now lands.
/// The whole group is one runtime linkset carrying every field the recording
/// left, both open viewers get both parts in one pass, and the prims the frame
/// gives a body are both parts off the root's one mark. The compound itself is
/// `ferroan-physics`' and not built here; what this test reads is the list
/// `sync_prim_bodies` takes.
#[test]
fn the_recorded_linked_object_lands_as_one_linkset() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_owner_id, owner_feed, _owner_seeds) = attach(&frame, owner);
    let stranger = Uuid::from_u128(0x511);
    let (_stranger_id, stranger_feed, _stranger_seeds) = attach(&frame, stranger);
    login(
        &frame,
        owner,
        pose_at(vector_of(
            &case["expected"]["groups"][0]["absolutePosition"],
        )),
    );
    // Clear anything the presence queued, so the counts below are the rez's.
    let _ = wire_fulls_and_kills(&owner_feed);
    let _ = wire_fulls_and_kills(&stranger_feed);

    let answer = frame
        .rez_from_inventory(owner, rez_of(&case))
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        !answer.consumed,
        "the recorded item is copyable, so `DoPostRezWhenFromItem` keeps it"
    );
    assert!(
        answer.seeds.is_empty(),
        "the recording's two parts carry an empty task inventory"
    );

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (root_id, root, child_id, child) = landed(&frame);
    let mut both = [root_id, child_id];
    both.sort_unstable();

    let recorded = &case["expected"]["groups"][0];
    let parts = recorded["parts"].as_array().expect("the recorded parts");
    assert_eq!(parts.len(), 2);
    check_recorded_part(&root, &parts[0], "root");
    check_recorded_part(&child, &parts[1], "child");
    assert_eq!(
        root.group_position,
        vector_of(&recorded["absolutePosition"]),
        "the group took `GetNewRezLocation`'s position"
    );
    assert_eq!(
        frame.objects.group_meta(root_id),
        (
            uuid_of(&recorded["fromItemId"]),
            // An agent-inventory rez carries no `llRezObject` parameter.
            None
        ),
        "the group keeps what the recording's group carried"
    );

    // `ScheduleGroupForUpdate` (4096–4115) marks the root and every child and
    // `SceneObjectGroup.Update` sends `RootPart` first: one full update per
    // part, to every open viewer, in the one pass the commit offers.
    for (feed, who) in [
        (&owner_feed, "the rezzer"),
        (&stranger_feed, "a second client"),
    ] {
        let fulls = wait_fulls(feed, 2);
        assert_eq!(
            sorted_full_ids(&fulls),
            both,
            "{who} saw both parts of the linkset in the one pass"
        );
        for (local_id, flags) in &fulls {
            assert_eq!(
                *flags,
                crate::entity_queue::FULL_UPDATE,
                "{who}: part {local_id} was offered the group's full update"
            );
        }
    }

    // One mark on the root, and every member of the linkset answers it:
    // `ApplyPhysicsToParts` (3163–3188) re-applies a group of more than one
    // part from the root, to the root and then to every member, and
    // `physics_prims` is the list the frame's sync takes to build the group's
    // one compound.
    let prims = frame.objects.physics_prims(root_id);
    let mut locals: Vec<u32> = prims.iter().map(|prim| prim.local).collect();
    locals.sort_unstable();
    assert_eq!(
        locals, both,
        "the root's one mark puts a body's worth of prims behind every part"
    );
    let (_, link_root, children) = frame.objects.link_children(child_id).expect("the linkset");
    assert_eq!(
        children.len(),
        1,
        "the runtime linkset holds the child under its root"
    );
    assert_eq!(link_root.local_id, root_id);
}

/// "Written to the database, there after a restart": the commit leaves the
/// root the dirty mark a backup reads, the saved group carries both parts, and
/// a frame stood up from that save holds the same linkset.
#[test]
fn the_rezzed_linkset_reaches_the_backup_and_comes_back() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    frame
        .install_backup(crate::persist::BackupPolicy::default())
        .unwrap()
        .blocking_wait()
        .unwrap();
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));

    frame
        .rez_from_inventory(owner, rez_of(&case))
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (_root_id, root, _child_id, child) = landed(&frame);
    let uuids = [root.uuid, child.uuid];

    let batch = frame.force_backup().unwrap().blocking_wait().unwrap().batch;
    assert_eq!(batch.save.len(), 1, "one group, however many parts");
    assert!(batch.delete.is_empty(), "a copyable item is not deleted");
    let saved = &batch.save[0];
    assert_eq!(saved.parts.len(), 2);
    assert_eq!(
        saved.parts.iter().filter(|part| part.link_num == 1).count(),
        1,
        "the saved group keeps its root"
    );
    for part in &saved.parts {
        assert_eq!(
            part.group_position,
            [128.0, 130.0, 23.0],
            "the backup carries the placed position for every part"
        );
    }

    // A region restarted on that save: the two parts come back as one
    // linkset, with the fields the row names.
    let after = link_test_frame(estate(owner), batch.save);
    let (after_root, root, after_child, child) = restored(&after, &uuids);
    let parts = case["expected"]["groups"][0]["parts"]
        .as_array()
        .expect("the recorded parts");
    check_recorded_part(&root, &parts[0], "restored root");
    check_recorded_part(&child, &parts[1], "restored child");
    let (_, link_root, children) = after
        .objects
        .link_children(after_child)
        .expect("the linkset");
    assert_eq!(
        (link_root.local_id, children.len()),
        (after_root, 1),
        "the restored group is a linkset, not two solos"
    );
}

/// The two scripted parts `to_original_xml` writes: a root and a child, each
/// carrying one LSL item — an asset `linked-single` cannot be, both of whose
/// parts carry an empty task inventory. `owner` is the rezzer, who the items
/// name as owner and last owner.
fn scripted_two_part_asset(owner: Uuid) -> Vec<u8> {
    let script = |item_id: u128, asset_id: u128| InventoryItem {
        item_id: Uuid::from_u128(item_id),
        parent_part_id: Uuid::nil(),
        asset_id: Uuid::from_u128(asset_id),
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: 10,
        name: "boot".into(),
        description: String::new(),
        creation_date: 0,
        creator_id: String::new(),
        xml_creator_data: None,
        owner_id: owner,
        last_owner_id: owner,
        group_id: Uuid::nil(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        flags: 0,
        experience_id: Uuid::nil(),
        running: false,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
    };
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x5121);
    root.name = "Scripted Root".into();
    root.link_num = 1;
    root.items = vec![script(0x5131, 0x5141)];
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x5122);
    child.name = "Scripted Child".into();
    child.link_num = 2;
    child.offset = [0.0, 0.0, 1.5];
    child.items = vec![script(0x5132, 0x5142)];
    crate::xml::to_original_xml(&ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    })
    .into_bytes()
}

/// The scripts of **every** part, not only the root's.
///
/// The recording cannot witness this clause: `DescribePart` writes both of the
/// `linked-single` parts' empty task inventories, and the oracle's task-item
/// flag adds a notecard to the root alone (`Program.cs` 455–519). So this test
/// builds the two parts itself — with `to_original_xml`, which
/// `ferroan_writes_the_assets_the_csharp_rez_read` proves writes back the
/// recording's own two-part asset byte for byte — and reads the seeds off the
/// answer the real path gives. It is wiring evidence, not a recording. The seat
/// takes the same asset below; this one drives the ground path.
#[test]
fn every_part_s_scripts_are_seeded_for_on_rez() {
    let _limits = crate::parcels::limits_lock();
    let owner = Uuid::from_u128(0x512);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_id, _feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));

    let asset = scripted_two_part_asset(owner);

    let answer = frame
        .rez_from_inventory(
            owner,
            RezFromInventory {
                attachment: None,
                item: RezItem {
                    id: Uuid::from_u128(0x5150),
                    asset_id: Uuid::from_u128(0x5151),
                    folder: Uuid::nil(),
                    owner,
                    name: "Linked Scripted".into(),
                    description: String::new(),
                    current_permissions: ferroan_types::PERM_ALL_AND_EXPORT,
                    base_permissions: ferroan_types::PERM_ALL_AND_EXPORT,
                    next_permissions: 0,
                    everyone_permissions: 0,
                    group_permissions: 0,
                    flags: 0,
                    sale_type: 0,
                    sale_price: 0,
                },
                asset: RezAsset::Data(asset),
                ray_start: [128.0, 130.0, 40.0],
                ray_end: [128.0, 130.0, 22.0],
                ray_target: Uuid::nil(),
                ray_end_is_intersection: false,
                rez_selected: false,
                group: Uuid::nil(),
                propagate: true,
                bypass: false,
                region_name: "Fixture".to_owned(),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    assert_eq!(
        answer.seeds.len(),
        2,
        "CreateScriptInstances (SceneObjectGroup.Inventory.cs 63–82) loops \
         every part, and each part's own inventory (SceneObjectPartInventory \
         .cs 369–388) loops its scripts"
    );
    // `ResetIDs` (1082) gives every part and every task item a new uuid, so
    // the seed is read back through the part it names and the asset it holds.
    let mut seeded: Vec<(String, Uuid, Uuid)> = Vec::new();
    for seed in &answer.seeds {
        let local_id = frame
            .objects
            .runtime_ids()
            .into_iter()
            .find(|&id| frame.objects.view(id).expect("a landed part").part.uuid == seed.part_id)
            .unwrap_or_else(|| panic!("a seed names a part the region did not land"));
        let part = frame.objects.view(local_id).expect("a landed part").part;
        let item = part
            .items
            .iter()
            .find(|item| item.asset_id == seed.asset_id)
            .unwrap_or_else(|| panic!("the seeded part holds no such script"));
        assert_eq!(
            item.item_id, seed.item_id,
            "the seed names the item on the part it belongs to"
        );
        seeded.push((part.name.clone(), seed.asset_id, seed.part_id));
    }
    seeded.sort();
    assert_eq!(
        seeded
            .iter()
            .map(|(name, asset, _)| (name.as_str(), *asset))
            .collect::<Vec<_>>(),
        vec![
            // The root takes the inventory item's name (924) and the child
            // keeps its own, as the recording's `linked-single` leaves them.
            ("Linked Scripted", Uuid::from_u128(0x5141)),
            ("Scripted Child", Uuid::from_u128(0x5142)),
        ],
        "every part's script is seeded, and each names the part that holds it"
    );
    assert_ne!(
        seeded[0].2, seeded[1].2,
        "the two seeds name two different parts"
    );
}

/// A scripted group rezzed **into a hand** answers with every part's seed too.
///
/// The pin's 1114 `CreateScriptInstances` sits inside `if (!attachment)`, so
/// its rez starts nothing on this path and the attach's own `ResumeScripts` —
/// what 1359's `resumeScripts` true asks for, at 730–735 — does. Ferroan has no
/// asynchronous door for `ResumeScripts` on the frame thread (D6), so the seeds
/// the insert pushes ride the worker after this answer, and the pin's order —
/// seat, then create — holds exactly as the single-part arm's does (Q571e).
///
/// The recording cannot witness this: `linked-single`'s parts carry `items: []`,
/// so `a_linked_object_rezzed_into_a_hand_seats_as_one_worn_linkset` rezzes a
/// group with nothing to seed. This drives the asset the test above builds with
/// the packet's attachment bit set — the only difference — and reads the seeds
/// back off the seat's answer. Moving the seed loop below the attachment branch
/// empties the answer and reddens this; the seat's refusal is not driven here,
/// for the reason `tests/attach.rs`'s refusal witness gives, and the root's
/// parent below is what says the seat took the group rather than lifted it.
#[test]
fn a_scripted_group_seated_in_a_hand_seeds_every_part() {
    let _limits = crate::parcels::limits_lock();
    let owner = Uuid::from_u128(0x512);
    let frame = link_test_frame(estate(owner), vec![]);
    let (wearer_view, _feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));

    let answer = frame
        .rez_from_inventory(
            owner,
            RezFromInventory {
                // `AttachmentPt` 1 (Chest) with the append bit clear, as the
                // seat test below drives.
                attachment: Some(crate::inventory_rez::AttachmentRez {
                    point: 1,
                    append: false,
                }),
                item: RezItem {
                    id: Uuid::from_u128(0x5150),
                    asset_id: Uuid::from_u128(0x5151),
                    folder: Uuid::nil(),
                    owner,
                    name: "Scripted Attachment".into(),
                    description: String::new(),
                    current_permissions: ferroan_types::PERM_ALL_AND_EXPORT,
                    base_permissions: ferroan_types::PERM_ALL_AND_EXPORT,
                    next_permissions: 0,
                    everyone_permissions: 0,
                    group_permissions: 0,
                    flags: 0,
                    sale_type: 0,
                    sale_price: 0,
                },
                asset: RezAsset::Data(scripted_two_part_asset(owner)),
                ray_start: [128.0, 130.0, 40.0],
                ray_end: [128.0, 130.0, 22.0],
                ray_target: Uuid::nil(),
                ray_end_is_intersection: false,
                rez_selected: false,
                group: Uuid::nil(),
                propagate: true,
                bypass: false,
                region_name: "Fixture".to_owned(),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    wait_frames(&frame, 2);
    let (root_id, root, child_id, _child) = shape(&frame, &frame.objects.runtime_ids());
    assert_eq!(
        root.parent_id, wearer_view,
        "the seat took the group and re-parented its root, so the seeds below \
         are a seated group's and not a lifted one's"
    );
    assert!(
        frame.objects.is_attachment(child_id),
        "the child reads the group's attachment mark through its root"
    );

    let mut seeded: Vec<(String, Uuid)> = answer
        .seeds
        .iter()
        .map(|seed| {
            // `ResetIDs` (1082) gives every part and every task item a new
            // uuid, so the seed is read back through the part it names and the
            // asset it holds, as the test above does.
            let local_id = frame
                .objects
                .runtime_ids()
                .into_iter()
                .find(|&id| {
                    frame.objects.view(id).expect("a landed part").part.uuid == seed.part_id
                })
                .unwrap_or_else(|| panic!("a seed names a part the seat did not take"));
            let part = frame.objects.view(local_id).expect("a landed part").part;
            let item = part
                .items
                .iter()
                .find(|item| item.asset_id == seed.asset_id)
                .unwrap_or_else(|| panic!("the seeded part holds no such script"));
            assert_eq!(
                item.item_id, seed.item_id,
                "the seed names the item on the part it belongs to"
            );
            (part.name.clone(), seed.asset_id)
        })
        .collect();
    seeded.sort();
    assert_eq!(
        seeded,
        vec![
            // The root takes the inventory item's name (924) and the child
            // keeps its own, on this path exactly as on the ground path.
            ("Scripted Attachment".to_owned(), Uuid::from_u128(0x5141)),
            ("Scripted Child".to_owned(), Uuid::from_u128(0x5142)),
        ],
        "the seat answers with every part's script seeded, so the worker has \
         both to start after 1359's `ResumeScripts`"
    );
    assert_ne!(root_id, child_id, "the group seated as two parts");
}

/// The region's object bound counts **every part** of the rez, not every
/// object: with one part of room a solo lands and the two-part group comes
/// out, and the refusal reports the bound. The pin checks no capacity on any
/// path (D42, `docs/limits/region.objects.md`); this is Ferroan's own, spent
/// once by `plan_rez`'s `CanRezObject` over the whole part list and not spent
/// a second time by the insert.
#[test]
fn the_region_bound_counts_every_part_of_the_linked_group() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    login(
        &frame,
        owner,
        pose_at(vector_of(
            &case["expected"]["groups"][0]["absolutePosition"],
        )),
    );
    let hits = || crate::parcels::limit_hits("region.objects", "refuse");
    frame.objects.set_object_cap(1);

    // One part of room takes the recorded solo, which the same recording
    // rezzes as one group of one part.
    let solo = case_named("took-single");
    frame
        .rez_from_inventory(owner, rez_of(&solo))
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_until(&frame, |frame| !frame.objects.runtime_ids().is_empty());
    assert_eq!(
        frame.objects.runtime_ids().len(),
        1,
        "a solo fits the one part of room"
    );
    let solo_id = frame.objects.runtime_ids()[0];

    // The same room refuses the two-part group, and reports it.
    let before = hits();
    let answer = frame
        .rez_from_inventory(owner, rez_of(&case))
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        !answer.consumed,
        "a refused rez consumes nothing, whatever the item's copyability"
    );
    assert!(answer.seeds.is_empty(), "a refused rez starts nothing");
    wait_frames(&frame, 2);
    assert_eq!(
        frame.objects.runtime_ids().len(),
        1,
        "the refused group commits nothing"
    );
    assert!(
        hits() > before,
        "the refusal reports the bound through `region.objects`"
    );

    // With room for its part list the same group lands whole.
    frame.objects.set_object_cap(3);
    frame
        .rez_from_inventory(owner, rez_of(&case))
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 3);
    let mut group_ids: Vec<u32> = frame
        .objects
        .runtime_ids()
        .into_iter()
        .filter(|&id| id != solo_id)
        .collect();
    group_ids.sort_unstable();
    let (root_id, _root, child_id, _child) = pair(&frame, &group_ids);
    assert_ne!(root_id, child_id, "the group landed as two parts");
}

/// The row's attachment clause: a linked asset rezzed into a hand comes
/// through as **one worn linkset**, both parts under the seat.
///
/// No recorded case is an attachment — the oracle never sets `isAttachment`,
/// and `tools/rez-oracle/README.md` says so — so this drives the very request
/// the test above drives with the packet's attachment bit set, which is the
/// only difference, and reads what the seat left. The seat's refusal is not
/// driven here and the reason is recorded at
/// `tests/attach.rs`'s `a_refused_seat_lifts_the_group_and_leaves_the_scene`:
/// every refusal a seat can make reports a bound whose ring line
/// `ferroan_diag::RATE_INTERVAL` holds once a minute on a key that does not
/// name the agent, so a second driver of that id in this binary would
/// suppress the line `a_point_above_last_valid_is_refused_and_reports` reads,
/// which is that bound's witness.
#[test]
fn a_linked_object_rezzed_into_a_hand_seats_as_one_worn_linkset() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    let (wearer_view, owner_feed, _owner_seeds) = attach(&frame, owner);
    let stranger = Uuid::from_u128(0x513);
    let (_stranger_id, stranger_feed, _stranger_seeds) = attach(&frame, stranger);
    login(
        &frame,
        owner,
        pose_at(vector_of(
            &case["expected"]["groups"][0]["absolutePosition"],
        )),
    );
    let _ = wire_fulls_and_kills(&owner_feed);
    let _ = wire_fulls_and_kills(&stranger_feed);

    let mut rez = rez_of(&case);
    // `AttachmentPt` 1 (Chest) with the append bit clear: the point the chain
    // at `AttachmentsModule.cs` 632–675 leaves, and not the default 0 that
    // falls back to the stored point.
    rez.attachment = Some(crate::inventory_rez::AttachmentRez {
        point: 1,
        append: false,
    });

    frame
        .rez_from_inventory(owner, rez)
        .unwrap()
        .blocking_wait()
        .unwrap();
    // Let every offer the seat queues land before the feeds are read, so the
    // counts below are the whole rez's and not a partial pass.
    wait_frames(&frame, 2);
    let (root_id, root, child_id, _child) = shape(&frame, &frame.objects.runtime_ids());
    let mut both = [root_id, child_id];
    both.sort_unstable();

    // `AttachToScene`'s id block on the attachment path too: one group of two
    // parts, the child under the new root. The root's own parent is the seat's
    // and not 0, because 1144 writes `sp.LocalId` onto it.
    assert_eq!(
        root.parent_id, wearer_view,
        "the seat re-parented the root to the wearer, as 1144's `sp.LocalId` \
         does, and the child stayed under it"
    );
    assert!(
        frame.objects.is_attachment(child_id),
        "the child reads the group's attachment mark through its root, the \
         only part `SceneObjectGroup.IsAttachment`'s setter writes"
    );
    // The seat's point, and the item the group came from: 1307–1308's
    // `if (isAttachment) so.FromItemID = item.ID`, which is what makes 725–726's
    // inventory add write a row for that item instead of taking a copy of the
    // group it just rezzed. A plain rez leaves the id nil, as the test above
    // reads off the recording.
    assert_eq!(
        frame.objects.attachment(child_id),
        Some(crate::prim_update::Attachment {
            point: 1,
            from_item: uuid_of(&case["expected"]["item"]["id"]),
        }),
        "the seat took the root at the asked point and the plan wrote the \
         item onto it"
    );

    // A worn group has no body: `physics_prims`' attachment refusal is where
    // the frame's next sync pass finds the seat's `RemoveFromPhysics`
    // (1133–1142). The plain rez above holds both parts at the same read, so
    // this is the fact that separates the two arms.
    assert!(
        frame.objects.physics_prims(root_id).is_empty(),
        "a worn group answers no prims"
    );

    // Both parts reach both open viewers, and that is all the count witnesses:
    // the feed holds one slot per part and `EntityUpdateQueue::enqueue` merges a
    // repeat into the waiting entry, so a second offer for a part already queued
    // cannot be counted here. What the pin asks for at 1101–1107 — scheduling a
    // full update in the rez makes some clients fail to display the attachment —
    // is therefore taken on the pin's word and not measured, and so is the order
    // of the seat's 1175 `ScheduleGroupForUpdate`: both sides are sorted before
    // they meet — `sorted_full_ids` against `both` — so what this reads is the
    // set of parts each viewer saw and not a delivery order, and the feed could
    // not settle an order on its own either, `EntityUpdateQueue`'s heap ordering
    // by priority first and only then by `entry_order` (`entity_queue.rs` 466).
    // What the root contributes is measured above — it takes the wearer as its
    // parent and the child reads the group's mark through it — and that a client
    // which is not the wearer sees the worn set.
    for (feed, who) in [
        (&owner_feed, "the wearer"),
        (&stranger_feed, "a second client"),
    ] {
        let fulls = wait_fulls(feed, 2);
        assert_eq!(
            sorted_full_ids(&fulls),
            both,
            "{who} saw both parts of the worn linkset and nothing else"
        );
    }
}
