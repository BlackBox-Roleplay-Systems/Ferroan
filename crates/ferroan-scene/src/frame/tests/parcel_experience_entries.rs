// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q662 (P5.4b) through the real dispatcher: the experience allow entry
//! (flag 8) and the experience block entry (flag `0x10`) of
//! `ClientOnParcelAccessListUpdateRequest` (LandManagementModule.cs
//! 683-733). The pin asks `LandManageAllowed` for bit 8 (708-709) and
//! `LandManageBanned` for bit `0x10` (710-711), folds them through
//! `CanEditParcelProperties` (716-717, whose group rule requires every asked
//! bit: `IsGroupMember` 530-544's `(gmd.GroupPowers & powers) == powers` at
//! 539), and stores the rows under the packet's masked word
//! (`UpdateAccessList` 1115-1172: the mask at 1117, the clear's mask test at
//! 1132-1139, the stored word at 1155-1165). No `ParcelFlags` bit belongs to
//! the two experience bits — 1145-1148 and 1168-1171 test only the access and
//! ban bits — and `SendAccessList` buckets 8 and `0x10` into the allowed and
//! blocked lists it never sends (LandObject.cs 1091-1094), so a stored
//! experience row reaches no viewer.
//!
//! The fixture replay covers the same dimensions at the function
//! (`fixtures/access-list`, the `experience-*` and `clear-all-experience`
//! cases); these drive the production path — the circuit's decoded packet
//! shape through `Inbound::ParcelAccessUpdate` into `apply_access_list_update`
//! and the group powers a viewer's `DeleteRights` carries — so a gate the
//! circuit or the frame composes wrong fails here too.

use super::*;

/// The experience bits store under their own word, ask their own powers and
/// move no `ParcelFlags` bit; the clear they run masks by flags, takes the
/// mixed word with them and leaves the Use bits a flag-9 store turned on.
#[tokio::test]
async fn the_experience_entries_store_under_their_word_and_ask_their_powers() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let local_id = parcels.at_metres(128.0, 128.0).unwrap().local_id;
    let owner = default_parcel_owner();
    let member = Uuid::from_u128(72);
    let other_member = Uuid::from_u128(73);
    let group = Uuid::from_u128(0x77);
    let agent_a = Uuid::from_u128(0x61);
    let agent_d = Uuid::from_u128(0x64);
    let agent_e = Uuid::from_u128(0x65);
    let agent_f = Uuid::from_u128(0x66);
    let zero = Uuid::nil();
    let t1 = Uuid::from_u128(0x7a1);
    let t2 = Uuid::from_u128(0x7a2);
    let t3 = Uuid::from_u128(0x7a3);
    let t4 = Uuid::from_u128(0x7a4);
    let t5 = Uuid::from_u128(0x7a5);
    let t6 = Uuid::from_u128(0x7a6);

    // The parcel is group-owned, so the members ride the group rule
    // (GenericParcelOwnerPermission 1143-1144) and the powers are the only
    // thing that differs between the two.
    let mut grouped = parcels.by_local_id(local_id).cloned().unwrap();
    grouped.group = group;
    grouped.group_owned = true;
    let next = parcels.replaced(local_id, grouped).unwrap();
    scene.parcels = Some(Arc::new(next));
    let flags_before = stored_parcel(&scene, local_id).flags;

    // One member holds LandManageAllowed only, the other LandManageBanned
    // only: neither holds the other's power, and neither is an administrator
    // under the stock settings.
    let (feed, _) = open_viewer_flags(&mut scene, member, true, 1 << 7);
    feed.take_avatar_packets(usize::MAX);
    let mut allowed_rights = DeleteRights::default();
    allowed_rights
        .groups
        .insert(group, crate::parcels::edit::powers::LAND_MANAGE_ALLOWED);
    apply(
        Inbound::DeleteRights {
            agent: member,
            rights: allowed_rights,
        },
        &mut scene,
    );
    let (other_feed, _) = open_viewer_flags(&mut scene, other_member, true, 1 << 7);
    other_feed.take_avatar_packets(usize::MAX);
    let mut banned_rights = DeleteRights::default();
    banned_rights
        .groups
        .insert(group, crate::parcels::edit::powers::LAND_MANAGE_BANNED);
    apply(
        Inbound::DeleteRights {
            agent: other_member,
            rights: banned_rights,
        },
        &mut scene,
    );

    let update = |scene: &mut Scene,
                  agent: Uuid,
                  flags: u32,
                  transaction: Uuid,
                  entries: Vec<(Uuid, i32)>| {
        apply(
            Inbound::ParcelAccessUpdate {
                agent,
                flags,
                transaction_id: transaction,
                local_id,
                entries,
            },
            scene,
        );
    };

    // The allow entry: the member holding LandManageAllowed stores under 8
    // (708-709 asks that power), and no Use bit moves — 1168-1171 test only
    // the access and ban bits.
    update(&mut scene, member, 8, t1, vec![(agent_d, 0)]);
    let stored = stored_parcel(&scene, local_id);
    assert_eq!(
        stored.access,
        vec![LandAccess {
            agent: agent_d,
            flags: 8,
            expires: 0
        }],
        "the allow entry stores under the packet's word"
    );
    assert_eq!(
        stored.flags, flags_before,
        "no ParcelFlags bit belongs to the experience bits (1168-1171)"
    );

    // The block bit asks LandManageBanned (710-711), which this member does
    // not hold: refused, and the stored list stands (716-717).
    update(&mut scene, member, 0x10, t2, vec![(agent_e, 0)]);
    assert_eq!(
        stored_parcel(&scene, local_id).access,
        vec![LandAccess {
            agent: agent_d,
            flags: 8,
            expires: 0
        }],
        "the allowed power does not carry the banned power (539)"
    );

    // The other member is the mirror: refused at 8, stored at 0x10. The
    // refused packet names an agent the list does not hold, so a store a row
    // count cannot see shows up here: a row count reads one whether the pin
    // refuses the packet or admits it and its first-packet clear on word 8
    // (1132-1139) drops the allow row only to append this same agent back.
    // Were flag 8 admitted without its LandManageAllowed ask (708-709), the
    // clear would take the allow row and append `agent_f` under it, and the
    // full list would read `[agent_f(8)]` where the refusal (716-717, whose
    // group fold at 539 needs every asked bit) leaves `[agent_d(8)]`
    // untouched. Its first packet on the 0x10 word clears the rows whose
    // flags touch 0x10 (1132-1139) — none — so the allow row stands beside
    // the new one.
    update(&mut scene, other_member, 8, t3, vec![(agent_f, 0)]);
    assert_eq!(
        stored_parcel(&scene, local_id).access,
        vec![LandAccess {
            agent: agent_d,
            flags: 8,
            expires: 0
        }],
        "the banned power does not carry the allowed power, and the refusal leaves the stored list untouched"
    );
    update(&mut scene, other_member, 0x10, t4, vec![(agent_e, 0)]);
    assert_eq!(
        stored_parcel(&scene, local_id).access,
        vec![
            LandAccess {
                agent: agent_d,
                flags: 8,
                expires: 0
            },
            LandAccess {
                agent: agent_e,
                flags: 0x10,
                expires: 0
            },
        ],
        "the block entry stores under 0x10 beside the allow entry"
    );

    // The owner's flag 9 (access and experience allow) asks one power — both
    // bits map to LandManageAllowed — and stores under the masked word 9. Its
    // first packet clears the rows touching 9: the allow row (8 & 9), not the
    // block row (0x10 & 9 is 0), and the access bit's UseAccessList turns on.
    update(&mut scene, owner, 9, t5, vec![(agent_a, 0)]);
    let stored = stored_parcel(&scene, local_id);
    assert_eq!(
        stored.access,
        vec![
            LandAccess {
                agent: agent_e,
                flags: 0x10,
                expires: 0
            },
            LandAccess {
                agent: agent_a,
                flags: 9,
                expires: 0
            },
        ],
        "the clear masks by flags (1132-1139) and the mixed word stores as 9"
    );
    assert_ne!(
        stored.flags & crate::parcels::edit::flags::USE_ACCESS_LIST,
        0,
        "the access bit of the word turns UseAccessList on (1168-1169)"
    );
    assert_eq!(
        stored.flags & crate::parcels::edit::flags::USE_BAN_LIST,
        0,
        "the ban bit is not in the word"
    );

    // The lone zero agent on flag 8 (1141-1151): the rows touching 8 go — the
    // mixed word 9 with them (9 & 8 is 8) — the block row stands, and neither
    // Use bit moves: 1145-1148 test only the access and ban bits, so the
    // UseAccessList the flag-9 store turned on stays on.
    update(&mut scene, owner, 8, t6, vec![(zero, 0)]);
    let stored = stored_parcel(&scene, local_id);
    assert_eq!(
        stored.access,
        vec![LandAccess {
            agent: agent_e,
            flags: 0x10,
            expires: 0
        }],
        "the delete-all takes the rows touching 8 and keeps the block row"
    );
    assert_ne!(
        stored.flags & crate::parcels::edit::flags::USE_ACCESS_LIST,
        0,
        "a flag-8 clear moves no Use bit (1145-1148)"
    );

    // The pin's update path sends no packet.
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "an update answers nothing"
    );
    assert!(
        other_feed.take_avatar_packets(usize::MAX).is_empty(),
        "and neither does the second member's"
    );
}

/// A stored experience row reaches no viewer: `SendAccessList` buckets 8 and
/// `0x10` into the allowed and blocked lists and sends neither
/// (LandObject.cs 1087-1094, the two sends at 1098-1112), so the reply
/// carries only the access and ban buckets. The experience row here entered
/// through the real update path, and the request answers through the real
/// dispatcher.
#[tokio::test]
async fn the_experience_entries_never_reach_the_reply_buckets() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let local_id = parcels.at_metres(128.0, 128.0).unwrap().local_id;
    let owner = default_parcel_owner();
    let viewer = Uuid::from_u128(61);
    let (feed, _) = open_viewer_flags(&mut scene, viewer, true, 1 << 7);
    feed.take_avatar_packets(usize::MAX);
    // The fixed instant the wall-clock getters read (Q510's seam), the
    // fixture's reference second, and rows that outlive it.
    const REF: i64 = 1_700_000_000;
    *scene.wall_override.lock().unwrap() = Some(REF * 1_000_000_000);

    // The access and ban rows seeded straight onto the parcel; the experience
    // row then enters through the production path, so the reply's silence for
    // it is the stored row's, not a fixture's.
    let mut seeded = parcels.by_local_id(local_id).cloned().unwrap();
    seeded.access = vec![
        LandAccess {
            agent: Uuid::from_u128(0x61),
            flags: 1,
            expires: (REF + 3600) as i32,
        },
        LandAccess {
            agent: Uuid::from_u128(0x62),
            flags: 2,
            expires: (REF + 3600) as i32,
        },
    ];
    let next = parcels.replaced(local_id, seeded).unwrap();
    scene.parcels = Some(Arc::new(next));
    apply(
        Inbound::ParcelAccessUpdate {
            agent: owner,
            flags: 8,
            transaction_id: Uuid::from_u128(0x7a1),
            local_id,
            entries: vec![(Uuid::from_u128(0x64), (REF + 3600) as i32)],
        },
        &mut scene,
    );
    let stored = stored_parcel(&scene, local_id);
    assert_eq!(
        stored
            .access
            .iter()
            .map(|row| row.flags)
            .collect::<Vec<_>>(),
        vec![1, 2, 8],
        "the allow entry stores beside the seeded rows (1155-1165)"
    );

    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ParcelAccessList {
            agent: viewer,
            local_id,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let blocks = |packet: &ferroan_protocol::msgs::ParcelAccessListReply| {
        packet
            .list
            .iter()
            .map(|block| (block.id, block.time, block.flags))
            .collect::<Vec<_>>()
    };
    let packets = feed.take_avatar_packets(usize::MAX);
    assert_eq!(packets.len(), 2, "the two replies and nothing else");
    let access = match &packets[0] {
        AvatarPacket::AccessListReply(packet) => packet,
        other => panic!("the access packet came first, got {other:?}"),
    };
    assert_eq!(
        blocks(access),
        vec![(Uuid::from_u128(0x61), (REF + 3600) as i32, 1)],
        "the access bucket carries its row and no experience row (1087-1094)"
    );
    let ban = match &packets[1] {
        AvatarPacket::AccessListReply(packet) => packet,
        other => panic!("the ban packet came second, got {other:?}"),
    };
    assert_eq!(
        blocks(ban),
        vec![(Uuid::from_u128(0x62), (REF + 3600) as i32, 2)],
        "the ban bucket carries its row and no experience row"
    );
}

/// The parcel's stored state as the map holds it.
fn stored_parcel(scene: &Scene, local_id: i32) -> crate::parcels::Parcel {
    scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap()
}
