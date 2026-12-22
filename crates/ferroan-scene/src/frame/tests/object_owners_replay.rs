// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q655's object-owners recording against the pin, replayed through the
//! frame's own inbound.
//!
//! [fixtures/object-owners](../../../../../fixtures/object-owners/README.md)
//! is written by `cargo xtask object-owners generate` from
//! [tools/object-owners-oracle](../../../../../tools/object-owners-oracle/README.md),
//! which builds the pin's client stack, land module and permissions module and
//! drives the real path: `LLClientView.HandleParcelObjectOwnersRequest`
//! (`LLClientView.cs` 10951-10955, a `doasync` static handler at 8630) into
//! `LandManagementModule.ClientOnParcelObjectOwnerRequest` (1711-1727), the
//! gate `CanEditParcelProperties` with `GroupPowers.LandOptions` and `true`
//! (1722), the recount `TriggerParcelPrimCountUpdate` runs (1195-1211, with
//! `ResetOverMeRecords` 1125-1133 and `EventManagerOnParcelPrimCountAdd`
//! 1136-1144), and `LandObject.SendLandObjectOwners` (1792-1840) into
//! `LLClientView.SendLandObjectOwners` (6975-7007). The circuit's own sends
//! are cleared before the request, so what the recording holds is the reply.
//!
//! The cases cover the gate's eight shapes — the parcel owner, a visitor, the
//! estate manager TB233 refuses, the estate owner an administrator is, a group
//! member on ungrouped land, a member holding the power, a member without it
//! and an outsider — then the recount's own rules: an unknown local id, an
//! empty parcel, a parcel the request does not name, a linkset counted by its
//! parts, two objects summed onto one owner, a `TemporaryOnRez` root the
//! recount keeps where `PrimCountModule.AddObject` (167-172) drops it, an
//! attachment the recount's `!IsAttachment` drops, an object off the region
//! `GetLandObject(x, y, true)` (972-975, 1029-1055) answers null for, an object
//! a delete took out of the scene — the recount's `!IsDeleted` (1205) over
//! `UnlinkSceneObject` (`Scene.cs` 2992-3015), which leaves the entities the
//! walk reads and marks the group, and whose removal event has already dropped
//! it from every parcel's record (1146-1154) — and the three shapes of the
//! reply's `IsGroupOwned` bit.
//!
//! Every case rebuilds the world the oracle recorded — the parcels by
//! rectangle, the objects by part count and position, the memberships and the
//! two `[Startup]` keys — and then asks the frame the question the packet
//! asks, through `TerrainFrame::parcel_object_owners`, the entry the region's
//! `SceneCall::ParcelObjectOwners` reaches. A row the recording marks
//! `deleted` is deleted first, through `TerrainFrame::derez_delete`, the door
//! the region's `DeRezObject` arm reaches, and the replay asserts the group
//! left and carries the mark before it asks. The reply's blocks are compared
//! field by field, in order, against what the pin's circuit was sent; the
//! land list is compared as a whole so a recount that dropped or invented a
//! parcel fails. The category the pin writes the packet on is not observable
//! from here: `crates/ferroan-client/src/circuit_tests.rs` carries the wire
//! half, the task outbox and the zero-coded flag.

use std::sync::Arc;

use uuid::Uuid;

use super::*;

/// The pin the recording is of (`docs/REFERENCES.md`, `OpenSim-Tranquillity`).
const OWNERS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The case count the fixture holds. The digest below already pins the file,
/// and this is the guard against a fixture that parses to nothing: the loop
/// over an empty array would pass without asking the frame once.
const OWNERS_CASES: usize = 21;

/// `0x2000_0000`, `PrimFlags.TemporaryOnRez`, the flag the recount keeps and
/// `PrimCountModule` drops.
const OWNERS_TEMPORARY: u32 = crate::prim_flags::TEMPORARY_ON_REZ;

/// The object-owners fixture: the digest, the pin, the case count, then one
/// replay per case.
#[test]
fn the_object_owners_fixture_matches_pin10() {
    let text = include_str!("../../../../../fixtures/object-owners/cases.json");
    let recorded = include_str!("../../../../../fixtures/object-owners/digest.txt").trim();
    assert_eq!(
        link_fixture_sha256(text.as_bytes()),
        recorded,
        "the object-owners fixture digest changed: regenerate with \
         cargo xtask object-owners generate"
    );
    assert_eq!(
        include_str!("../../../../../fixtures/object-owners/revision.txt").trim(),
        OWNERS_PIN,
        "the object-owners fixture is not of the pin in docs/REFERENCES.md"
    );
    let cases: serde_json::Value = serde_json::from_str(text).expect("the fixture parses");
    let cases = cases.as_array().expect("the fixture is an array");
    assert_eq!(cases.len(), OWNERS_CASES, "the fixture case count");
    for case in cases {
        replay_case(case);
    }
}

/// One case: the world rebuild, the request, then the reply and the land list
/// against the recording.
fn replay_case(case: &serde_json::Value) {
    let name = case["name"].as_str().unwrap_or("?").to_owned();
    let world = &case["world"];
    let observed = &case["observed"];
    let caller_name = case["caller"]
        .as_str()
        .unwrap_or_else(|| panic!("{name}: caller"));
    let caller = fixture_agent(world, &name, caller_name);

    let mut agents: HashMap<String, Uuid> = HashMap::new();
    for (key, value) in world["agents"]
        .as_object()
        .unwrap_or_else(|| panic!("{name}: the world's agents"))
    {
        agents.insert(key.clone(), fixture_uuid(value, &name, key));
    }
    for key in [
        "parcel_owner",
        "resident",
        "estate_owner",
        "estate_manager",
        "group",
    ] {
        assert!(
            agents.contains_key(key),
            "{name}: the fixture's agent table holds no {key}"
        );
    }

    // The parcels, in the order the oracle added them: `AddLandObject`
    // (LandManagementModule.cs 746-828) hands out the local ids 1 up in that
    // order, and `test_parcel_rects` does the same.
    let mut rects = Vec::new();
    for row in world["parcels"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the world's parcels"))
    {
        let rect = row["rect"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: a rect"));
        assert_eq!(rect.len(), 4, "{name}: a rect is four metres");
        rects.push(crate::parcels::ParcelRect {
            min_x: fixture_i64(&rect[0], &name, "x0") as i32,
            min_y: fixture_i64(&rect[1], &name, "y0") as i32,
            max_x: fixture_i64(&rect[2], &name, "x1") as i32,
            max_y: fixture_i64(&rect[3], &name, "y1") as i32,
            owner: fixture_named(&agents, row, &name, "owner"),
            group: match row["group"].as_str() {
                Some(group) => agents[group],
                None => Uuid::nil(),
            },
            group_owned: row["group_owned"]
                .as_bool()
                .unwrap_or_else(|| panic!("{name}: a group-owned flag")),
            name: row["name"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: a parcel name"))
                .to_owned(),
        });
    }
    assert!(!rects.is_empty(), "{name}: the world holds no parcel");
    let parcels = crate::parcels::test_parcel_rects(&rects);
    // `region_owner_is_god` (PermissionsModule.cs 164, read at 622-624) makes
    // the estate owner the region's administrator, and
    // `region_manager_is_god` stays at its false default (165, 625-627), so
    // the estate manager is not one. Ferroan's administrator is the closure
    // the region installs (`crates/ferroan-region/src/main.rs` 894), and the
    // fixture's two keys are what it answers here.
    let estate_owner = agents["estate_owner"];
    parcels.set_estate(Some(estate_owner), vec![agents["estate_manager"]], false);
    parcels.set_administrator(Arc::new(move |agent| agent == estate_owner));

    // The objects, in the order the oracle added them: the pin's recount walks
    // `m_scene.Entities.GetEntities()` (1202), and the reply's blocks follow
    // the `Dictionary<UUID, int>` it fills (LandObject.cs 1796-1830), so both
    // sides meet the objects in the order they were created.
    let mut groups: Vec<crate::ObjectGroup> = Vec::new();
    let mut root_of: HashMap<String, Uuid> = HashMap::new();
    let mut attached: Vec<String> = Vec::new();
    let mut tail: u128 = 0x655000;
    for row in world["objects"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the world's objects"))
    {
        let owner = fixture_named(&agents, row, &name, "owner");
        let deeded = match row["group"].as_str() {
            Some(group) => agents[group],
            None => Uuid::nil(),
        };
        let count = fixture_i64(&row["parts"], &name, "parts");
        assert!(count > 0, "{name}: an object holds no part");
        let at = row["at"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: an object position"));
        assert_eq!(at.len(), 2, "{name}: a position is two metres");
        let position = [
            fixture_f32(&at[0], &name, "x"),
            fixture_f32(&at[1], &name, "y"),
            25.0,
        ];
        let object = row["name"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: an object name"))
            .to_owned();
        // The oracle's own tails (`tools/object-owners-oracle/Program.cs`,
        // `0x655000 + stored` with `stored += parts + 1`), so a part here and
        // a part there are the same object.
        let base = tail;
        tail += count as u128 + 1;
        let root = Uuid::from_u128(base);
        let mut parts = Vec::new();
        for index in 0..count {
            let mut part = crate::xml::blank_part();
            part.uuid = Uuid::from_u128(base + index as u128);
            part.link_num = if index == 0 {
                if count > 1 { 1 } else { 0 }
            } else {
                index as i32 + 1
            };
            part.name = if index == 0 {
                object.clone()
            } else {
                format!("{object}-{index}")
            };
            part.owner_id = owner;
            part.group_id = deeded;
            // The oracle sets `AbsolutePosition` before the group joins the
            // scene (SceneObjectGroup.cs 931-955), so the root part holds the
            // vector and `AbsolutePosition` reads it back.
            part.group_position = position;
            parts.push(part);
        }
        if row["temporary"].as_bool().unwrap_or(false) {
            parts[0].flags |= OWNERS_TEMPORARY;
        }
        if row["attachment"].as_bool().unwrap_or(false) {
            attached.push(object.clone());
        }
        root_of.insert(object, root);
        groups.push(crate::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        });
    }

    let frame = link_test_frame(parcels, groups);

    // The fixture's uuid to the frame's local id, by root.
    let mut local_of: HashMap<Uuid, u32> = HashMap::new();
    for group in frame.stored_groups().iter() {
        for part in &group.parts {
            local_of.insert(part.uuid, part.local_id);
        }
    }
    let mut root_local: HashMap<&str, u32> = HashMap::new();
    for (object, root) in &root_of {
        let local = *local_of.get(root).unwrap_or_else(|| {
            panic!("{name}: the frame did not admit {object}");
        });
        root_local.insert(object.as_str(), local);
    }
    // `IsAttachment` (SceneObjectGroup.cs 319-331) is the group-side flag, and
    // the registry the frame's readers query is its Ferroan half; the seat path
    // that writes it in production is P2.13c's, so the replay writes it the
    // way `ossl_info_replay.rs` does.
    for object in &attached {
        let local = *root_local
            .get(object.as_str())
            .unwrap_or_else(|| panic!("{name}: {object} was not admitted"));
        frame.objects.set_attachment(local, 1);
    }

    // One viewer, logged in, holding the case's memberships: Ferroan's
    // membership map is the login rights, the way every other parcel gate test
    // sets it (docs/found/Q647.md).
    let (_id, feed, _seeds) = attach(&frame, caller);
    login(&frame, caller, pose_at([128.0, 64.0, 25.0]));
    wait_frames(&frame, 6);
    let mut rights = DeleteRights::default();
    for row in world["members"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the world's members"))
    {
        if row["member"].as_str().unwrap_or("?") != caller_name {
            continue;
        }
        let group = agents[row["group"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: a member's group"))];
        let powers = row["powers"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: a member's powers"))
            .parse::<u64>()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        rights.groups.insert(group, powers);
    }
    frame.set_delete_rights(caller, rights).unwrap();
    // The case's deletes, in the table's order, through the door the region's
    // `DeRezObject` arm reaches. Trash off, so the group is removed at once and
    // not queued for the copy worker (`Scene.m_useTrashOnDelete`, `Scene.cs`
    // 1069, which the region reads once at startup); every deleted object of
    // these cases is the caller's own, which is what `CanDeleteObject`'s owner
    // rule admits. The pin's own delete is `Scene.DeleteSceneObject`
    // (2923-2983), whose `UnlinkSceneObject` (2992-3015) leaves the scene graph
    // and sets `IsDeleted` (3009) — the state `StoredScene::remove_group` marks
    // here and the recount's `!IsDeleted` (1205) reads.
    let deleted: Vec<&serde_json::Value> = world["objects"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the world's objects"))
        .iter()
        .filter(|row| row["deleted"].as_bool().unwrap_or(false))
        .collect();
    if !deleted.is_empty() {
        frame.set_use_trash_on_delete(false).unwrap();
        wait_frames(&frame, 3);
        for row in &deleted {
            let object = row["name"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: an object name"));
            let local = *root_local
                .get(object)
                .unwrap_or_else(|| panic!("{name}: {object} was not admitted"));
            frame
                .derez_delete(caller, Uuid::nil(), vec![local])
                .unwrap();
            wait_frames(&frame, 3);
            assert!(
                frame.objects.view(local).is_none(),
                "{name}: the delete left {object} in the scene"
            );
            assert!(
                frame.objects.is_removed(local),
                "{name}: {object} carries no IsDeleted mark"
            );
        }
    }
    // The login's and the deletes' own traffic is not this case's subject.
    let _ = feed.take_avatar_packets(usize::MAX);

    let local_id = case["requested_local_id"]
        .as_i64()
        .unwrap_or_else(|| panic!("{name}: the requested local id")) as i32;
    frame.parcel_object_owners(caller, local_id).unwrap();
    wait_frames(&frame, 3);

    let replies: Vec<_> = feed
        .take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ParcelObjectOwners(reply) => Some(reply),
            _ => None,
        })
        .collect();
    let sent = observed["sent"]
        .as_bool()
        .unwrap_or_else(|| panic!("{name}: sent"));
    assert_eq!(
        replies.len(),
        usize::from(sent),
        "{name}: the pin sent {} and the frame sent {}",
        if sent { "a reply" } else { "nothing" },
        replies.len()
    );
    assert!(
        observed["stray"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: the stray calls"))
            .is_empty(),
        "{name}: the gate asked the groups module for more than a membership"
    );

    // The packets the pin's circuit was sent: one, the owners reply, on the
    // task category. The category itself is the circuit's outbox and is
    // asserted in `crates/ferroan-client/src/circuit_tests.rs`.
    let packets = observed["packets"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the packets"))
        .clone();
    assert_eq!(packets.len(), replies.len(), "{name}: the packet count");
    for packet in &packets {
        assert_eq!(
            packet["kind"].as_str().unwrap_or("?"),
            "ParcelObjectOwnersReply",
            "{name}: the pin sent another packet"
        );
        assert_eq!(
            packet["category"].as_str().unwrap_or("?"),
            "Task",
            "{name}: the pin's category"
        );
    }

    let Some(reply) = replies.first() else {
        // A refusal: nothing else to compare, and the land list below still
        // has to be the world's.
        assert!(
            observed["blocks"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the blocks"))
                .is_empty(),
            "{name}: a refused caller was given blocks"
        );
        assert_land_list(&frame, observed, &name);
        return;
    };

    let blocks = observed["blocks"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the blocks"))
        .clone();
    assert_eq!(
        blocks.len(),
        reply.data.len(),
        "{name}: the reply holds another number of blocks"
    );
    for (row, block) in blocks.iter().zip(&reply.data) {
        assert_eq!(
            row["owner"].as_str().unwrap_or("?"),
            block.owner_id.to_string(),
            "{name}: a block's owner, in order"
        );
        assert_eq!(
            row["is_group_owned"].as_bool(),
            Some(block.is_group_owned),
            "{name}: a block's IsGroupOwned bit"
        );
        assert_eq!(
            fixture_i64(&row["count"], &name, "count") as i32,
            block.count,
            "{name}: a block's summed prim count"
        );
        assert_eq!(
            row["online_status"].as_bool(),
            Some(block.online_status),
            "{name}: a block's OnlineStatus, the pin's own true at 6991"
        );
    }
    assert_land_list(&frame, observed, &name);
}

/// The land list after the request: the pin's `land.AllParcels()` (327-333)
/// against the frame's own map. The recount writes no parcel field this row
/// owns — `FinalizeLandPrimCountUpdate`'s two simwide fields are P5.12f's
/// (Q656) — so a request leaves the list exactly as the world built it.
///
/// Compared as a set keyed by the local id: `m_landList` is a
/// `Dictionary<int, ILandObject>` (LandManagementModule.cs 86) and its
/// enumeration order is the runtime's, not the recording's.
fn assert_land_list(frame: &TerrainFrame, observed: &serde_json::Value, name: &str) {
    let map = frame
        .parcels()
        .unwrap_or_else(|| panic!("{name}: the frame holds no parcels"));
    let mut stored: Vec<(i32, String, Uuid, Uuid, bool)> = map
        .parcels()
        .iter()
        .map(|parcel| {
            (
                parcel.local_id,
                parcel.name.clone(),
                parcel.owner,
                parcel.group,
                parcel.group_owned,
            )
        })
        .collect();
    stored.sort_unstable();

    let recorded = observed["parcels"]
        .as_array()
        .unwrap_or_else(|| panic!("{name}: the recorded land list"))
        .clone();
    let mut expected: Vec<(i32, String, Uuid, Uuid, bool)> = recorded
        .iter()
        .map(|row| {
            (
                fixture_i64(&row["local_id"], name, "local_id") as i32,
                row["name"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: a recorded parcel name"))
                    .to_owned(),
                Uuid::parse_str(
                    row["owner"]
                        .as_str()
                        .unwrap_or_else(|| panic!("{name}: owner")),
                )
                .unwrap_or_else(|error| panic!("{name}: {error}")),
                match row["group"].as_str() {
                    Some(group) => {
                        Uuid::parse_str(group).unwrap_or_else(|error| panic!("{name}: {error}"))
                    }
                    None => Uuid::nil(),
                },
                row["group_owned"]
                    .as_bool()
                    .unwrap_or_else(|| panic!("{name}: a recorded group-owned flag")),
            )
        })
        .collect();
    expected.sort_unstable();
    assert_eq!(stored, expected, "{name}: the request moved the land list");
}

fn fixture_agent(world: &serde_json::Value, name: &str, key: &str) -> Uuid {
    fixture_uuid(&world["agents"][key], name, key)
}

fn fixture_uuid(value: &serde_json::Value, name: &str, key: &str) -> Uuid {
    Uuid::parse_str(
        value
            .as_str()
            .unwrap_or_else(|| panic!("{name}: {key} is not a uuid")),
    )
    .unwrap_or_else(|error| panic!("{name}: {key} is not a uuid: {error}"))
}

fn fixture_named(
    agents: &HashMap<String, Uuid>,
    row: &serde_json::Value,
    name: &str,
    key: &str,
) -> Uuid {
    let who = row[key].as_str().unwrap_or_else(|| panic!("{name}: {key}"));
    *agents
        .get(who)
        .unwrap_or_else(|| panic!("{name}: the agent table holds no {who}"))
}

fn fixture_i64(value: &serde_json::Value, name: &str, key: &str) -> i64 {
    value
        .as_i64()
        .unwrap_or_else(|| panic!("{name}: {key} is not a number"))
}

fn fixture_f32(value: &serde_json::Value, name: &str, key: &str) -> f32 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{name}: {key} is not a number")) as f32
}
