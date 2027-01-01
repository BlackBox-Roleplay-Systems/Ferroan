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
//!
//! Three tests at the foot of the file are Q851's review fixes and reach past
//! the recording: a first wear read through the inventory request rather than
//! through the argument the clamp takes, the parcel-full alert on the channel
//! the pin sends it on, and a delete freeing the parcel capacity the object
//! held. The first and the third build their asset with the writer above and say
//! so; the second reads one refusal off the owner's feed.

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
    // `group_parts` is the walk that answers it, root first: `linkset_target`
    // replaced `link_children`, which deep-copied every member (Q856).
    let (link_root, members) = frame.objects.group_parts(child_id).expect("the linkset");
    assert_eq!(
        members.len(),
        2,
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
    let (link_root, members) = after.objects.group_parts(after_child).expect("the linkset");
    assert_eq!(
        (link_root.local_id, members.len()),
        (after_root, 2),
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
        owner_changed: false,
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
         every part, and each part's own inventory (SceneObjectPartInventory.cs \
         369–387) loops its scripts"
    );
    // `ResetIDs` (1080) gives every part and every task item a new uuid, so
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
            // `ResetIDs` (1080) gives every part and every task item a new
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

/// The same bound from the seat: a group being worn spends it for its whole
/// part count too, and one part of room refuses the recorded two-part linkset.
///
/// The pin's parcel permission is not asked for a group being worn —
/// `InventoryAccessModule.cs` 1020's guard ends `&& !attachment` — so
/// `FrameRez::can_rez`, which is where a ground rez spends the bound, never runs
/// for one and the review's probe wore the recorded linkset into a region capped
/// at one prim and left two live prims. The bound is Ferroan's own resource limit
/// and not one of the pin's parcel answers ([D42](../../../docs/DECISIONS.md),
/// [the row](../../../docs/limits/region.objects.md)), so that exemption does not
/// reach it and `plan_rez` spends it through `RezScene::room_for_parts` instead.
///
/// No recorded case is an attachment, so — as in the seat test below — this
/// drives the recorded request with the packet's own attachment bit set and says
/// so rather than claiming a recording.
#[test]
fn the_region_bound_counts_every_part_of_a_linkset_being_worn() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_wearer_view, _owner_feed, _owner_seeds) = attach(&frame, owner);
    login(
        &frame,
        owner,
        pose_at(vector_of(
            &case["expected"]["groups"][0]["absolutePosition"],
        )),
    );
    let hits = || crate::parcels::limit_hits("region.objects", "refuse");
    frame.objects.set_object_cap(1);

    let worn = || {
        let mut rez = rez_of(&case);
        // `AttachmentPt` 1 (Chest) with the append bit clear, as the seat test
        // below sets it.
        rez.attachment = Some(crate::inventory_rez::AttachmentRez {
            point: 1,
            append: false,
        });
        rez
    };

    let before = hits();
    let answer = frame
        .rez_from_inventory(owner, worn())
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        !answer.consumed,
        "a refused rez consumes nothing, whatever the item's copyability"
    );
    assert!(answer.seeds.is_empty(), "a refused rez starts nothing");
    wait_frames(&frame, 2);
    assert!(
        frame.objects.runtime_ids().is_empty(),
        "the worn group commits nothing into a region with one part of room, \
         which is the whole of the review's probe"
    );
    assert!(
        hits() > before,
        "the refusal reports the bound through `region.objects`, as the row \
         names, and not only through a log line: `inventory_rez.rs` holds none"
    );

    // With room for both parts the same worn group seats whole, so the refusal
    // above is the bound and not the seat.
    frame.objects.set_object_cap(2);
    frame
        .rez_from_inventory(owner, worn())
        .unwrap()
        .blocking_wait()
        .unwrap();
    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (root_id, _root, child_id, _child) = shape(&frame, &frame.objects.runtime_ids());
    assert_ne!(root_id, child_id, "the worn group landed as two parts");
    assert!(
        frame.objects.is_attachment(child_id),
        "and it is worn, not rezzed on the ground"
    );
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

/// A two-part asset whose root and child carry the flags a clamp test names,
/// each 1 m across and the child 20 m deep.
fn flagged_two_part_asset(root_flags: u32, child_flags: u32) -> Vec<u8> {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x5161);
    root.name = "Clamp Root".into();
    root.link_num = 1;
    root.flags = root_flags;
    root.shape.scale = [1.0, 1.0, 1.0];
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x5162);
    child.name = "Clamp Child".into();
    child.link_num = 2;
    child.flags = child_flags;
    child.offset = [0.0, 0.0, 1.5];
    child.shape.scale = [1.0, 1.0, 20.0];
    crate::xml::to_original_xml(&ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    })
    .into_bytes()
}

/// The request one rez of `asset` sends, from an item the owner holds, with the
/// packet's `RezSelected` bit as `selected` and the seat's `attachment` as
/// given. The item is copyable, so `DoPostRezWhenFromItem` keeps it and the
/// answer consumes nothing, and every part these tests build comes from
/// `blank_part`, whose task inventory is empty, so the answer carries no `on_rez`
/// seed either.
fn rez_request(
    owner: Uuid,
    asset: Vec<u8>,
    selected: bool,
    attachment: Option<crate::inventory_rez::AttachmentRez>,
) -> RezFromInventory {
    RezFromInventory {
        attachment,
        item: RezItem {
            id: Uuid::from_u128(0x5170),
            asset_id: Uuid::from_u128(0x5171),
            folder: Uuid::nil(),
            owner,
            name: "Linked Group".into(),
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
        rez_selected: selected,
        group: Uuid::nil(),
        propagate: true,
        bypass: false,
        region_name: "Fixture".to_owned(),
    }
}

/// One rez of `asset` into a region whose owner is already logged in, with the
/// packet's `RezSelected` bit as `selected`.
fn rez_asset(frame: &TerrainFrame, owner: Uuid, asset: Vec<u8>, selected: bool) {
    let answer = frame
        .rez_from_inventory(owner, rez_request(owner, asset, selected, None))
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        answer.seeds.is_empty(),
        "a `blank_part` carries no task inventory, so the rez starts no script"
    );
}

/// The same rez **into a hand**: `AttachmentPt` 1 (Chest) with the append bit
/// clear, the point the chain at `AttachmentsModule.cs` 632–675 leaves, and not
/// the default 0 that falls back to the stored point (`InventoryAccessModule.cs`
/// 1094's `else` arm).
fn rez_asset_worn(frame: &TerrainFrame, owner: Uuid, asset: Vec<u8>) {
    let answer = frame
        .rez_from_inventory(
            owner,
            rez_request(
                owner,
                asset,
                false,
                Some(crate::inventory_rez::AttachmentRez {
                    point: 1,
                    append: false,
                }),
            ),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        answer.seeds.is_empty(),
        "a `blank_part` carries no task inventory, so the rez starts no script"
    );
}

/// The two scales one linked rez of that asset leaves: the root's and the
/// child's, in the group's part order.
fn clamped_scales(root_flags: u32, child_flags: u32) -> ([f32; 3], [f32; 3]) {
    let _limits = crate::parcels::limits_lock();
    let owner = Uuid::from_u128(0x512);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_id, _feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));
    rez_asset(
        &frame,
        owner,
        flagged_two_part_asset(root_flags, child_flags),
        false,
    );

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (_root_id, root, _child_id, child) = landed(&frame);
    (root.shape.scale, child.shape.scale)
}

/// Every part of a linked rez clamps from the **root's** flags, and a child's
/// own physics flag plays no part in which bound it takes.
///
/// `ApplyPhysicsToParts` (`SceneObjectGroup.cs` 3163–3188 at Pin10
/// `7dbaf74dd6`) hands a group of more than one part
/// `m_rootPart.GetEffectiveObjectFlags()` to the root and then to every member,
/// and `ClampScale` (`SceneObjectPart.cs` 3252, reached from `AddToPhysics`
/// at 5042) picks the physical or the non-physical bound from that same flag.
/// So a physical root clamps a collidable 20 m child to the 10 m physical
/// maximum even when the child's own flag is clear. `ClampPrimSize`'s loop
/// (`SceneGraph.cs` 474–487) runs first and takes the non-physical bounds for
/// every part; this frame holds it off, as the fixture's `Scene` does, so what
/// the two scales below carry is the actor clamp alone.
///
/// [fixtures/prim-scale/pin8-scales.txt](../../../../../fixtures/prim-scale/pin8-scales.txt)
/// records the pin's own answer for exactly this pair — the `physical-link`
/// rows, a physical root over a child whose flag is clear, clamped to the
/// physical bounds — on the admitted path, which `StoredScene::admit` already
/// read from the root. This drives the runtime insert, the door Q851 opened,
/// and reaches the same rule. The recording cannot witness it: `linked-single`'s
/// parts are 0.5–2 m and carry no physics flag, so both bounds leave them
/// alone. This builds the two parts with `to_original_xml` — the writer
/// `ferroan_writes_the_assets_the_csharp_rez_read` proves reproduces the
/// recording byte for byte — and reads the landed scales back. It is wiring
/// evidence, not a recording.
#[test]
fn a_linked_group_clamps_every_part_from_the_root_s_flags() {
    // `PhysicsScaleLimits::default()` is the pin's own fields: physical 0.01 to
    // 10, non-physical 0.001 to 256.
    let (root, child) = clamped_scales(crate::prim_flags::PHYSICS, 0);
    assert_eq!(
        root,
        [1.0, 1.0, 1.0],
        "the physical root sits inside both bounds and keeps its scale"
    );
    assert_eq!(
        child,
        [1.0, 1.0, 10.0],
        "a collidable child of a physical root takes the physical maximum even \
         though its own physics flag is clear"
    );

    // The mirror arm: the same 20 m child under a root whose physics flag is
    // clear takes the non-physical bound and stays, so what decides is the
    // root's flag and not the part's size or its own.
    let (_root, child) = clamped_scales(0, crate::prim_flags::PHYSICS);
    assert_eq!(
        child,
        [1.0, 1.0, 20.0],
        "a physical child of a non-physical root takes the non-physical maximum, \
         which 20 m is inside"
    );
}

/// A **first wear** of that same physical-root asset keeps every part's depth.
///
/// This is the arm the clamp test above cannot reach, and the one Q851's review
/// found its own regression test missing: `a_worn_group_clamps_no_member_and_a_rez_group_clamps_the_physical_ones`
/// in `frame.rs` hands `clamp_new_group` the attachment argument itself, so it
/// reads the rule and not the wear. Reverting the argument
/// [`crate::stored_scene::StoredScene::clamp_new_group`] receives at
/// `frame/scene_rez_group.rs` to `None` left that test green while a worn child
/// measured 10 m. This drives the inventory request instead, so the argument is
/// the one the seat computes.
///
/// The pin's order is what makes the wear the deciding fact.
/// `InventoryAccessModule.cs` 1094 sets `group.IsAttachment = true` in the
/// `isAttachment` arm **before** `AddNewSceneObject` at 1120, and the physics
/// guard reads the group's own state: `SceneObjectPart.cs` 2356-2360 denies
/// `AddToPhysics` — and with it `ClampScale` at 5042 — whenever
/// `!ParentGroup.IsAttachmentCheckFull()`, and `IsAttachmentCheckFull`
/// (`SceneObjectGroup.cs` 816-819) is `IsAttachment || (the root is a prim &&
/// its shape state is not 0)`. The shape half is the second clause and this
/// asset answers false to it: the root is a prim (`PCode 9`,
/// `PrimitiveBaseShape.cs` 58-66) and its stored attachment point is 0, which is
/// what the clamp reads, because the seat writes the point byte afterwards. So
/// the flag the wear sets is the only thing left that can hold the child at
/// 20 m, and if the seat stops passing it the physical bound takes over — that
/// mutation is what this test is for, and the ground arm of the clamp test above
/// is what shows this same asset taking the clamp.
///
/// Not a recording, and said so: no case is an attachment
/// (`tools/rez-oracle/README.md`), and `linked-single`'s parts are 0.5–2 m with
/// no physics flag, so both bounds leave them alone. The asset is the very one
/// the clamp test above builds with `to_original_xml` — the writer
/// `ferroan_writes_the_assets_the_csharp_rez_read` proves reproduces the
/// recording byte for byte — and the ground arm of that test is what witnesses
/// the clamp itself running on it, so this cannot pass by the clamp never
/// firing.
#[test]
fn a_first_wear_of_a_physical_root_keeps_its_child_s_depth() {
    let _limits = crate::parcels::limits_lock();
    let owner = Uuid::from_u128(0x512);
    let frame = link_test_frame(estate(owner), vec![]);
    let (wearer_view, _feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));

    // The physical root and the 20 m child of `a_linked_group_clamps_every_part_from_the_root_s_flags`,
    // worn instead of rezzed on the ground.
    rez_asset_worn(
        &frame,
        owner,
        flagged_two_part_asset(crate::prim_flags::PHYSICS, 0),
    );
    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);

    let (root_id, root, child_id, child) = shape(&frame, &frame.objects.runtime_ids());
    // The wear ran: the seat took the group, and a worn group answers no prims.
    // Without this the depth below could be a ground rez that failed to seat.
    assert_eq!(root.parent_id, wearer_view, "the seat re-parented the root");
    assert!(
        frame.objects.is_attachment(child_id),
        "the child reads the group's attachment mark through its root"
    );
    assert!(
        frame.objects.physics_prims(root_id).is_empty(),
        "a worn group answers no prims, so the physics guard is what skipped \
         the clamp and not a missing actor"
    );

    // The shape half of `IsAttachmentCheckFull` answered false at the clamp, and
    // these three bytes say so after the fact. `AttachmentPoint` *is*
    // `Shape.State` (`SceneObjectGroup.cs` 450–457), so the seat's write of the
    // requested point is the 1; the plan copies a non-zero state into
    // `LastAttachPoint` before the clamp ever runs and no writer on the attach
    // path touches it again (`stored_scene.rs`'s `ground_root_writes` doc names
    // the three that exist), so the 0 there is the asset's own state and the
    // state the clamp read. A prim root whose shape half is false: only the flag
    // the wear set can hold the child's depth.
    assert_eq!(
        (
            root.shape.pcode,
            root.shape.state,
            root.shape.last_attach_point
        ),
        (9, 1, 0),
        "a prim root, the seat's attachment point in the state byte and the \
         asset's 0 in the last-attach-point byte the clamp read"
    );
    assert_eq!(
        root.shape.scale,
        [1.0, 1.0, 1.0],
        "the physical root sits inside both bounds and keeps its scale"
    );
    assert_eq!(
        child.shape.scale,
        [1.0, 1.0, 20.0],
        "the seated child keeps the depth its asset carries: a worn group is \
         denied `AddToPhysics` at `SceneObjectPart.cs` 2356-2360 and so never \
         reaches `ClampScale`, which the ground rez of this same asset takes to \
         the 10 m physical maximum"
    );
}

/// The owner the parcel-bound tests below rez and delete as.
fn bound_owner() -> Uuid {
    Uuid::from_u128(0x851_0002)
}

/// One part standing on the parcel out of the save, the group
/// `a_parcel_bound_refuses_a_rez_that_does_not_fit_and_only_when_the_module_is_listed`
/// builds for a bare `Scene`, admitted through `link_test_frame` so the frame
/// thread holds it and the region's own delete door can reach it.
fn standing_part() -> crate::ObjectGroup {
    let owner = bound_owner();
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x851_0101);
    root.owner_id = owner;
    root.group_position = [128.0, 130.0, 23.0];
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root],
    }
}

/// A four-part group out of the inventory: the request the parcel bound refuses
/// while one part stands on it, and admits once that part is gone. Every part is
/// 1 m across, so neither clamp touches it and what lands is the count alone.
fn four_part_asset() -> Vec<u8> {
    let mut parts = Vec::new();
    for index in 0..4_u32 {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(0x851_0200 + u128::from(index));
        part.name = format!("Bound Part {index}");
        part.link_num = index as i32 + 1;
        part.owner_id = bound_owner();
        part.shape.scale = [1.0, 1.0, 1.0];
        parts.push(part);
    }
    crate::xml::to_original_xml(&crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    })
    .into_bytes()
}

/// A region whose estate is the one parcel `estate` covers, with the parcel
/// bound at `capacity`, the `PrimLimitsModule` listed, `standing` admitted from
/// storage on it, and the owner attached, logged in and holding delete rights
/// over their own objects. Trash is off, so a delete removes the group at once
/// and not through the copy worker (`Scene.m_useTrashOnDelete`, `Scene.cs`
/// 1069). The feed is drained, so a test reads only its own traffic.
fn parcel_bound_frame(
    capacity: i32,
    standing: Vec<crate::ObjectGroup>,
) -> (TerrainFrame, Uuid, Arc<ViewerFeed>) {
    let owner = bound_owner();
    let frame = link_test_frame(estate(owner), standing);
    let region = crate::parcels::ParcelRegion {
        object_capacity: capacity,
        ..Default::default()
    };
    frame
        .set_parcel_region(region)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .set_prim_limits_module(true)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let (_id, feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));
    frame
        .set_delete_rights(owner, DeleteRights::default())
        .unwrap();
    frame.set_use_trash_on_delete(false).unwrap();
    wait_frames(&frame, 6);
    let _ = feed.take_avatar_packets(usize::MAX);
    (frame, owner, feed)
}

/// The four-part rez `parcel_bound_frame` sets up, as one request.
fn rez_four_parts(frame: &TerrainFrame, owner: Uuid) {
    let answer = frame
        .rez_from_inventory(owner, rez_request(owner, four_part_asset(), false, None))
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        answer.seeds.is_empty(),
        "a `blank_part` carries no task inventory, so the rez starts no script"
    );
}

/// A full parcel tells the requesting viewer why the rez was refused.
///
/// `PrimLimitsModule.CanRezObject` (104–116 at Pin10 `7dbaf74dd6`) answers its
/// own refusal: `DoCommonChecks` sets "Unable to rez object because the parcel
/// is full" at 200 and 112 hands it to `DialogModule.SendAlertToUser`, which is
/// `SendAgentAlertMessage(message, false)` (`DialogModule.cs` 94–98). Ferroan's
/// bound answered the caller, recorded an operator diagnostic through
/// `region.simwide-prims` and sent the viewer nothing, so an owner who asked to
/// rez watched the object simply not appear (Q851).
///
/// The channel is a witness here and not only the text. `SendAlertMessage` is
/// the other alert and the pin gives it to `InventoryAccessModule.cs` 1197 for
/// its own "Can't rez object" text at the **per-group** check 1183–1185; this
/// refusal is the whole-rez check at 1020, which the pin answers with the
/// module's alert alone. So the text below must arrive on `AgentAlert` and must
/// not arrive on `Alert`. The string is spelled out and not read from
/// `PARCEL_FULL_ALERT`, so the wire text is what is compared and not a constant
/// against itself.
#[test]
fn a_full_parcel_tells_the_viewer_why_the_rez_was_refused() {
    let _limits = crate::parcels::limits_lock();
    let (frame, owner, feed) = parcel_bound_frame(4, vec![standing_part()]);

    // One part holds of four, and four are wanted: 5 against a capacity of 4.
    rez_four_parts(&frame, owner);
    wait_frames(&frame, 3);
    assert!(
        frame.objects.runtime_ids().is_empty(),
        "the parcel bound refused the rez, so nothing landed"
    );

    let mut agent_alerts = Vec::new();
    let mut alerts = Vec::new();
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::AgentAlert(text) => agent_alerts.push(text),
            AvatarPacket::Alert(text) => alerts.push(text),
            _ => {}
        }
    }
    assert_eq!(
        agent_alerts
            .iter()
            .filter(|text| text.as_str() == "Unable to rez object because the parcel is full")
            .count(),
        1,
        "the refusal reached the viewer on `SendAgentAlertMessage`, once, as \
         `PrimLimitsModule.cs` 112 sends it"
    );
    assert!(
        !alerts.iter().any(|text| text.contains("parcel is full")),
        "the whole-rez refusal at 1020 carries the module's alert and not the \
         per-group `SendAlertMessage` text 1197 writes"
    );
}

/// A delete frees the parcel capacity the object held, and the rez that the
/// bound refused while it stood lands once it is gone.
///
/// The pin's recount walks the scene's groups
/// (`PrimCountModule.Recount`, `PrimCountModule.cs` 467, forced by the taint a
/// delete raises at 395), and a deleted group is not in that walk:
/// `TriggerObjectBeingRemovedFromScene` then `DeleteGroupFromScene`
/// (`Scene.cs` 2971–2974), with `UnlinkSceneObject` marking it `IsDeleted`
/// (3009). Ferroan's admitted snapshot keeps the group after
/// [`crate::stored_scene::StoredScene::remove_group`] marked it and dropped its
/// runtime parts, so the mark is what the tally has to read — the same predicate
/// [`crate::parcels::object_owners`] takes for the recount Q655 ported.
///
/// Before the fix the stored group stayed in the count for ever: the tally
/// excluded an admitted root only while a runtime part shadowed it
/// (`StoredScene::count_inputs`), which a group loaded from the save and never
/// rezzed is not. So one part standing on a parcel of capacity four held the
/// count at one, the four-part request was refused — correctly — and after the
/// delete and the verified removal it was **still** refused, and the parcel's
/// capacity was gone for the rest of the region's life (Q851).
///
/// The sequence is the review's own, driven through the region's doors: the
/// delete is `TerrainFrame::derez_delete`, the arm the region's `DeRezObject`
/// reaches, and the rez is `TerrainFrame::rez_from_inventory`.
#[test]
fn a_deleted_object_frees_the_parcel_capacity_it_held() {
    let _limits = crate::parcels::limits_lock();
    let (frame, owner, _feed) = parcel_bound_frame(4, vec![standing_part()]);

    // Refused first, with the part standing: 1 held plus 4 wanted against 4.
    rez_four_parts(&frame, owner);
    wait_frames(&frame, 3);
    assert!(
        frame.objects.runtime_ids().is_empty(),
        "the standing part holds the parcel's capacity, so the request is refused"
    );

    let local = frame
        .stored_groups()
        .first()
        .and_then(|group| group.parts.first())
        .map(|root| root.local_id)
        .expect("the region admitted the standing part");
    frame.derez_delete(owner, Uuid::nil(), vec![local]).unwrap();
    wait_frames(&frame, 3);
    assert!(
        frame.objects.view(local).is_none(),
        "the delete left the group in the scene"
    );
    assert!(
        frame.objects.is_removed(local),
        "the deleted group carries no IsDeleted mark"
    );

    // The same request now: nothing holds the capacity, so 4 of 4 fits and the
    // group lands whole, under ids of its own.
    rez_four_parts(&frame, owner);
    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 4);
    assert!(
        !frame.objects.runtime_ids().contains(&local),
        "the four parts that landed are not the deleted group"
    );
}

/// A three-part asset written in storage order 1, 3, 2: the order
/// `SceneObjectSerializer.cs` 237 produces, since it walks
/// `sceneObject.Parts` and not `PartsInLinkOrder`. Every part is 1 m across,
/// so neither clamp touches it and what a test reads below is the offer alone.
fn three_part_asset_out_of_order() -> Vec<u8> {
    let rows = [
        (Uuid::from_u128(0x5180), 1, 0.0),
        (Uuid::from_u128(0x5181), 3, 1.0),
        (Uuid::from_u128(0x5182), 2, 2.0),
    ];
    let mut parts = Vec::new();
    for (uuid, link_num, height) in rows {
        let mut part = crate::xml::blank_part();
        part.uuid = uuid;
        part.name = format!("Out Of Order {link_num}");
        part.link_num = link_num;
        part.shape.scale = [1.0, 1.0, 1.0];
        part.offset = [0.0, 0.0, height];
        parts.push(part);
    }
    crate::xml::to_original_xml(&ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    })
    .into_bytes()
}

/// A viewer is told a group in `PartsInLinkOrder`, not in the order the asset
/// listed its parts.
///
/// The object-update packets carry no link number, so a viewer numbers a
/// linkset's parts in the order they arrive, and every path that sends a group
/// uses that order to match: `AttachToScene` allocates the children's local ids
/// through it (`SceneObjectGroup.cs` 2390) and `Update` walks it (4030–4036).
/// The asset below is written 1, 3, 2 and read back through the door the rez
/// reads, so the premise is the document's own order and not an assumption
/// about the writer; the offer is then asserted **unsorted**, which is the
/// observation. `the_recorded_linked_object_lands_as_one_linkset` sorts the ids
/// it receives (369) and so cannot see this either way.
///
/// This is wiring evidence, not a recording: no case in
/// [fixtures/rez/cases.json](../../../../../fixtures/rez/cases.json) holds a
/// three-part asset, and `linked-single`'s two parts are already in link order.
#[test]
fn a_linked_group_is_offered_in_link_order_not_storage_order() {
    let asset = three_part_asset_out_of_order();
    let text = std::str::from_utf8(&asset).expect("the writer emits utf-8");
    let written = crate::from_original_xml(text).expect("the asset reads");
    let listed: Vec<i32> = written.parts.iter().map(|part| part.link_num).collect();
    assert_eq!(
        listed,
        vec![1, 3, 2],
        "the asset lists its parts out of link order, which is the premise"
    );

    let _limits = crate::parcels::limits_lock();
    let owner = Uuid::from_u128(0x512);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_id, feed, _seeds) = attach(&frame, owner);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));
    let _ = wire_fulls_and_kills(&feed);
    rez_asset(&frame, owner, asset, false);

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 3);
    let fulls = wait_fulls(&feed, 3);
    let offered: Vec<i32> = fulls
        .iter()
        .map(|(local_id, _)| frame.objects.view(*local_id).expect("a part").part.link_num)
        .collect();
    assert_eq!(
        offered,
        vec![1, 2, 3],
        "the root arrives first and then the children by link number, while the \
         asset listed 1, 3, 2: the drain is a min-heap on the enqueue order and \
         every member of one group shares a priority, so this order is the offer"
    );
    for (_, flags) in &fulls {
        assert_eq!(
            *flags,
            crate::entity_queue::FULL_UPDATE,
            "each part was offered the group's full update"
        );
    }
}

/// `RezSelected` on a linked rez puts `CreateSelected` on the **root's** block,
/// on the **owner's** block, and **once**.
///
/// `InventoryAccessModule.cs` 1084–1088 sets two things, inside `if
/// (!attachment)`: `group.IsSelected = true` at 1086, the runtime selection,
/// and `group.RootPart.CreateSelected = true` at 1087. The second is a
/// one-shot: `CreatePrimUpdateBlock` (`LLClientView.cs` 7571–7588) clears the
/// bit every viewer's word carries at 7579, sets it again only where
/// `sp.UUID == part.OwnerID` (7580), and clears the part's own flag as it
/// sends (7586). So the owner's first block of the root carries it, the owner's
/// next does not, the child never does, and an observer never does.
///
/// The recorded `linked-single` case rezzes with `rezSelected` false, so this
/// flips that one bit on the recorded request and keeps its asset, item and
/// ray — constructed input over a recording, as the module header says of the
/// seat and the seeds. The blocks are read through
/// `StoredPrimUpdate::block_for`, the block the drain hands the wire, whose
/// `swap` is 7586; the drain is read first, so the test also says both parts
/// were offered to both viewers and that what follows is not vacuous.
///
/// The observer's block is read **before** the owner's, and that order is the
/// point of the first assertion. The `swap` is the pin's `part.CreateSelected =
/// false` and it lives on the one stored update the root carries, shared by
/// every recipient, so the owner's own first read consumes it; an observer read
/// afterwards answers zero whatever 7580 does and cannot fail for the reason
/// its message gives. Read first, it is the read that witnesses the gate: drop
/// the `owns` test from `block_for` and this is the assertion that reddens.
#[test]
fn the_owner_of_a_linked_rez_sees_create_selected_once() {
    let _limits = crate::parcels::limits_lock();
    let case = linked_case();
    let owner = uuid_of(&case["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    let (_owner_id, owner_feed, _owner_seeds) = attach(&frame, owner);
    let stranger = Uuid::from_u128(0x513);
    let (_stranger_id, stranger_feed, _stranger_seeds) = attach(&frame, stranger);
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));
    let _ = wire_fulls_and_kills(&owner_feed);
    let _ = wire_fulls_and_kills(&stranger_feed);

    let mut rez = rez_of(&case);
    rez.rez_selected = true;
    frame
        .rez_from_inventory(owner, rez)
        .unwrap()
        .blocking_wait()
        .unwrap();

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (root_id, _root, child_id, _child) = landed(&frame);
    assert_eq!(
        wait_fulls(&owner_feed, 2).len(),
        2,
        "the owner was offered both parts"
    );
    assert_eq!(
        wait_fulls(&stranger_feed, 2).len(),
        2,
        "a second client was offered both parts"
    );
    assert!(
        frame.objects.group_selected_for_test(root_id),
        "1086's `group.IsSelected` lands on the root"
    );

    let root_update = frame
        .objects
        .runtime_update(root_id)
        .expect("the root is a runtime part");
    let child_update = frame
        .objects
        .runtime_update(child_id)
        .expect("the child is a runtime part");
    let Ok(root_stored) = root_update.as_ref() else {
        panic!("the root's block built");
    };
    let Ok(child_stored) = child_update.as_ref() else {
        panic!("the child's block built");
    };

    // The observer first, while the one-shot is still live: the owner's own
    // first read consumes it, and an observer read afterwards answers zero
    // whatever 7580 does.
    let root_observer = root_stored.block_for(stranger).update_flags;
    assert_eq!(
        root_observer & crate::rez::CREATE_SELECTED,
        0,
        "7580 gates the bit on the part's owner, so an observer never sees it \
         even while the one-shot is live"
    );
    let owner_first = root_stored.block_for(owner).update_flags;
    assert_ne!(
        owner_first & crate::rez::CREATE_SELECTED,
        0,
        "the owner's first block of the root carries `CreateSelected` (1087)"
    );
    let owner_second = root_stored.block_for(owner).update_flags;
    assert_eq!(
        owner_second & crate::rez::CREATE_SELECTED,
        0,
        "the bit rode once and 7586 cleared the part's flag, so the owner's next \
         block of the root does not carry it"
    );
    let child_owner = child_stored.block_for(owner).update_flags;
    assert_eq!(
        child_owner & crate::rez::CREATE_SELECTED,
        0,
        "1087 sets the root's flag alone, so the child never carries it"
    );
}

/// One populated face, as the asset's `<Media>` element carries it: the pin's
/// `MediaEntry.FromOSD` builds one face per array item, and a face with a url is
/// what a `llSetMediaURL` write or a viewer leaves behind.
fn media_face(url: &str) -> crate::MediaFace {
    crate::MediaFace {
        alt_image_enable: false,
        auto_loop: false,
        auto_play: false,
        auto_scale: false,
        auto_zoom: false,
        controls: 0,
        current_url: Some(url.to_owned()),
        first_click_interact: false,
        height_pixels: 0,
        home_url: None,
        perms_control: 0,
        perms_interact: 0,
        whitelist: None,
        whitelist_enable: false,
        width_pixels: 0,
    }
}

/// The root's store: one unprotected key, which is the figure a probe read back
/// empty. `GetCost` (`LinksetData.cs` 440–461) charges the key and the value,
/// 4 + 4 onto the [`LINKSETDATA_MAX`](crate::LINKSETDATA_MAX) a fresh store
/// opens with, so the account below is the one a script's own write would leave.
fn keyed_payload() -> crate::LinksetData {
    crate::LinksetData {
        entries: Some(vec![crate::LinksetEntry {
            key: "mode".to_owned(),
            value: Some("blue".to_owned()),
            password: None,
        }]),
        bytes_used: 8,
        bytes_free: crate::LINKSETDATA_MAX - 8,
    }
}

/// A two-part asset whose root carries that key and whose **both** parts carry a
/// populated face: the two fields the asset's `<LinksetData>` and `<Media>`
/// elements hold.
///
/// The pin turns both into live part state when it reads the asset and not when
/// it reads the region store's cell — `SceneObjectSerializer.ProcessLinksetData`
/// 923–936 at Pin10 `7dbaf74dd6` assigns the part's `LinksetData` through
/// `SceneObjectPart.DeserializeLinksetData` 6209–6215, and
/// `ProcessShpMedia` 1577–1589 assigns `shp.Media` — and the region store's
/// writer serialises the live field for every prim it writes
/// (`SQLiteSimulationData.cs` 2391–2394 for the cell and 2666–2667 for the
/// shape text). Both parts carry a face and not only the root, because the shape
/// row is built per part; the root alone would leave a stamp that wrote one part
/// green.
fn keyed_and_faced_two_part_asset() -> Vec<u8> {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(0x5190);
    root.name = "Keyed Root".into();
    root.link_num = 1;
    root.shape.scale = [1.0, 1.0, 1.0];
    root.linkset = Some(keyed_payload());
    root.shape.media_entries = Some(vec![Some(media_face(ROOT_FACE))]);
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x5191);
    child.name = "Faced Child".into();
    child.link_num = 2;
    child.offset = [0.0, 0.0, 1.5];
    child.shape.scale = [1.0, 1.0, 1.0];
    child.shape.media_entries = Some(vec![Some(media_face(CHILD_FACE))]);
    crate::xml::to_original_xml(&ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, child],
    })
    .into_bytes()
}

/// The two face urls, named once so the batch, the row and the reopened shape
/// are checked against one figure.
const ROOT_FACE: &str = "https://q851-rez.example/root";
const CHILD_FACE: &str = "https://q851-rez.example/child";

/// The key and the faces survive the whole trip: the script read finds the key
/// on the live store, the backup binds both fields, the row carries them, and a
/// region stood up from that row reads the key again.
///
/// The restart test above hands the in-memory batch straight to a second frame.
/// That proves the commit and the enumeration and neither of the two writers'
/// bindings: the cell is `ObjectRaw.linkset_data` and the shape text is
/// `ObjectRaw.media`, and both are "stored text and bytes … not parsed here"
/// (`crates/ferroan-scene/src/objects.rs` 413–424), filled only by a load. A
/// group that arrives by asset and is written without ever being re-loaded binds
/// NULL for both, so this drives the row: the real writer over the collected
/// batch, the pool closed, and [`open_objects`](crate::open_objects) — the
/// region's own loader — over the file.
#[test]
fn a_rezzed_linkset_keeps_its_key_and_its_faces_through_a_database() {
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
    rez_asset(&frame, owner, keyed_and_faced_two_part_asset(), false);

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 2);
    let (root_id, root, child_id, child) = landed(&frame);

    // The read a script makes, before any row is written. `llLinksetDataRead`
    // (`LSL_Api.cs` 21394–21408) takes the store off `m_host.ParentGroup.RootPart`
    // whatever `m_host` is, so a child's call answers the root's store too.
    assert_eq!(
        frame.objects.linkset_read(Some(root_id), "mode"),
        "blue",
        "the asset's unprotected key did not reach the live store"
    );
    assert_eq!(
        frame.objects.linkset_read(Some(child_id), "mode"),
        "blue",
        "a child's read resolves to the root's store, as 21401 reads it"
    );
    assert_eq!(
        frame.objects.linkset_account_for_test(root_id),
        Some((1, 8, crate::LINKSETDATA_MAX - 8)),
        "the account the asset carried is not the account the store answers"
    );

    // The batch as the frame collected and stamped it.
    let batch = frame.force_backup().unwrap().blocking_wait().unwrap().batch;
    assert_eq!(batch.save.len(), 1, "one group, however many parts");
    let saved = &batch.save[0];
    assert_eq!(saved.parts.len(), 2);
    let cell = saved.parts[0]
        .raw
        .linkset_data
        .as_deref()
        .expect("the backup carries the root's cell");
    assert!(
        cell.contains("\"mode\":{\"Password\":\"\",\"Value\":\"blue\"}"),
        "the root's key is not in the cell: {cell}"
    );
    for (part, url) in [(&saved.parts[0], ROOT_FACE), (&saved.parts[1], CHILD_FACE)] {
        let text = part
            .raw
            .media
            .as_deref()
            .expect("the backup carries this part's shape text");
        assert!(text.contains(url), "{url} is not in the cell: {text}");
    }

    // The row, and the region the row builds. A runtime of the test's own, as
    // the region's own reader takes one: the frame above runs on its thread and
    // its answers are blocked for, which a tokio worker refuses
    // (`Pending::blocking_wait`).
    let dir = ferroan_testkit::TempDir::new("ferroan-scene-q851-rez-keyed");
    let path = dir.path().join("store.db");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/persist/seeded.db"),
        &path,
    )
    .expect("the persist fixture store copies");
    let connection = format!("Data Source={};Version=3", path.display());
    let region = Uuid::parse_str("00000000-0000-0000-0000-000000000074").expect("the region");
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the region's reader");
    let stored = runtime.block_on(async {
        let pool =
            ferroan_db::Pool::open(ferroan_db::Backend::Sqlite, &connection, &["RegionStore"])
                .await
                .expect("the store opens");
        crate::save_groups(&pool, region, &batch.save)
            .await
            .expect("the batch writes");
        pool.close().await;
        crate::open_objects(&connection, region, crate::ObjectStoreKind::Sqlite)
            .await
            .expect("the reopened store loads")
    });
    let group = stored
        .iter()
        .find(|group| {
            group
                .parts
                .first()
                .is_some_and(|part| part.uuid == root.uuid)
        })
        .expect("the rezzed group is in the reopened store");
    let reloaded = group.parts[0]
        .raw
        .linkset_data
        .as_deref()
        .expect("the row carried the root's cell");
    assert!(
        reloaded.contains("\"mode\""),
        "the key did not reach the row: {reloaded}"
    );
    for (part, url) in [(&group.parts[0], ROOT_FACE), (&group.parts[1], CHILD_FACE)] {
        assert!(
            part.raw
                .media
                .as_deref()
                .is_some_and(|text| text.contains(url)),
            "{url} did not reach the row"
        );
        let loaded = part
            .shape
            .media_entries
            .as_deref()
            .and_then(|faces| faces.first())
            .and_then(|face| face.as_ref())
            .and_then(|face| face.current_url.as_deref());
        assert_eq!(loaded, Some(url), "{url} did not load back as a face");
    }

    // A region restarted on that row admits the group with the store the cell
    // holds, so the key is still readable after the restart and not only in the
    // cell.
    let after = link_test_frame(estate(owner), vec![group.clone()]);
    let (after_root, _root, after_child, _child) = restored(&after, &[root.uuid, child.uuid]);
    assert_eq!(
        after.objects.linkset_read(Some(after_root), "mode"),
        "blue",
        "the key did not survive the restart"
    );
    assert_eq!(
        after.objects.linkset_read(Some(after_child), "mode"),
        "blue",
        "the restarted child's read resolves to the root's store too"
    );
}

/// A one-part asset carrying the same `<LinksetData>` element. The pin
/// deserialises it whole on the same arm a linked asset takes —
/// `GetObjectsToRez`'s `isSingleObject || isAttachment` (`Scene.Inventory.cs`
/// 3158–3180) — so `ProcessLinksetData` 923–936 assigns the part's store on the
/// read however many parts the asset holds, and the count of parts changes
/// nothing about it.
fn keyed_one_part_asset() -> Vec<u8> {
    let mut solo = crate::xml::blank_part();
    solo.uuid = Uuid::from_u128(0x5192);
    solo.name = "Keyed Solo".into();
    solo.link_num = 1;
    solo.shape.scale = [1.0, 1.0, 1.0];
    solo.linkset = Some(keyed_payload());
    crate::xml::to_original_xml(&ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![solo],
    })
    .into_bytes()
}

/// The same key through the door a **one**-part rez takes. That door is not
/// `commit_link`: `Scene::rez_inventory` keeps a group of one part on its own
/// arm and installs it with `insert_runtime`, so a seed on the two commits does
/// not reach it. The pin loses nothing here either — the asset's element is live
/// part state from the read on every arm, and the writer serialises the live
/// field (`SQLiteSimulationData.cs` 2391–2394) — so both figures are checked:
/// the read a script makes, which answers the empty store while the seed is
/// missing, and the cell the backup stamps.
#[test]
fn a_rezzed_single_part_keeps_the_key_its_asset_carried() {
    let _limits = crate::parcels::limits_lock();
    let owner = uuid_of(&linked_case()["expected"]["item"]["owner"]);
    let frame = link_test_frame(estate(owner), vec![]);
    frame
        .install_backup(crate::persist::BackupPolicy::default())
        .unwrap()
        .blocking_wait()
        .unwrap();
    login(&frame, owner, pose_at([128.0, 130.0, 23.0]));
    rez_asset(&frame, owner, keyed_one_part_asset(), false);

    wait_until(&frame, |frame| frame.objects.runtime_ids().len() == 1);
    let solo = frame.objects.runtime_ids()[0];

    assert_eq!(
        frame.objects.linkset_read(Some(solo), "mode"),
        "blue",
        "the asset's key did not reach the live store on the one-part arm"
    );

    let batch = frame.force_backup().unwrap().blocking_wait().unwrap().batch;
    assert_eq!(batch.save.len(), 1, "one group, one part");
    let cell = batch.save[0]
        .parts
        .first()
        .and_then(|part| part.raw.linkset_data.as_deref());
    assert!(
        cell.is_some_and(|text| text.contains("\"mode\"")),
        "the backup carries no cell for the one-part group: {cell:?}"
    );
}
