// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q746 (P5.6): the parcel ownership handlers end to end through the frame's
//! real dispatch — the three `Inbound` posts the circuit makes, the gates and
//! stored fields [`crate::parcels::ownership`] decides, and the pin's two send
//! audiences after them (`LandManagementModule.cs` 1769, 1796, 1899: the
//! overlay to every client, then `SendLandUpdateToAvatars` over the presences,
//! `LandObject.cs` 1028-1052).
//!
//! Every case of `fixtures/parcel-ownership/observations.json` — written by
//! `tools/parcel-ownership-oracle` from the pin's real
//! `ClientOnParcelAbandonRequest`, `ClientOnParcelReclaim` and
//! `ClientOnParcelDeedToGroup` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — is replayed here through the
//! inbound door, with the stored parcel and every audience's sends compared
//! against the recording. The hand-written cases beside it cover what the
//! recording's four audiences cannot separate: the send audiences and the
//! sequence clock's reuse of a -10000 send, the estate-manager and
//! estate-owner pair the two gates' `allowEstateManager` argument turns, the
//! bypass mode and the unknown-parcel refusal.

use super::*;

use crate::parcels::ownership::tests::{
    Fixture, Row, actor_of, context_from, deed_group_of, fixture, parcel_from, uuid as fixture_uuid,
};

/// The four sale bits the ownership operations clear
/// (`LandManagementModule.cs` 1766, 1794, `LandObject.cs` 780).
fn ownership_sale_mask() -> u32 {
    use crate::parcels::ownership::flags::{
        FOR_SALE, FOR_SALE_OBJECTS, SELL_PARCEL_OBJECTS, SHOW_DIRECTORY,
    };
    FOR_SALE | FOR_SALE_OBJECTS | SELL_PARCEL_OBJECTS | SHOW_DIRECTORY
}

/// West's owner in `fixtures/regionstore/parcels.sql`, a parcel the
/// ownership tests act on: a group it belongs to, a sale price, an
/// authorised buyer and the four sale bits set.
fn west_owner() -> Uuid {
    uuid::uuid!("00000000-0000-0000-0000-000000000001")
}

/// West's group (`00000000-0000-0000-0000-000000000003`) and West's
/// authorised buyer (`00000000-0000-0000-0000-000000000006`).
fn west_group() -> Uuid {
    uuid::uuid!("00000000-0000-0000-0000-000000000003")
}

fn west_auth_buyer() -> Uuid {
    uuid::uuid!("00000000-0000-0000-0000-000000000006")
}

/// The abandon's audience (Q746): the overlay reaches every viewer —
/// `ForEachClient(SendParcelOverlay)` (1769) walks clients, not
/// presences, so even the root over no parcel hears it — and then
/// `SendLandUpdateToAvatars` (`LandObject.cs` 1028-1052) sends the
/// stored parcel: the root over it hears the stored sequence with the
/// pin's hardcoded snap flag, and the child, the root over another
/// parcel and the root over no parcel all hear -10000 with no snap. The
/// last is where this audience differs from the edit wrapper's
/// (`a_root_over_no_parcel_hears_the_overlay_but_no_parcel_element`),
/// and the element carries the stored change on the wire.
#[tokio::test]
async fn an_abandon_returns_the_parcel_to_the_estate_owner_and_sends_the_pin_s_way() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let owner = west_owner();
    let estate = default_parcel_owner();
    let stranger = Uuid::from_u128(51);
    let ghost = Uuid::from_u128(52);
    let child = Uuid::from_u128(53);
    let (owner_feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    let (stranger_feed, _) = open_viewer_flags(&mut scene, stranger, true, 1 << 7);
    let (ghost_feed, _) = open_viewer_flags(&mut scene, ghost, true, 1 << 7);
    let (child_feed, _) = open_viewer_flags(&mut scene, child, true, 0);
    arrive_in(&mut scene, owner, [6.0, 2.0, 30.0]);
    arrive_in(&mut scene, stranger, [128.0, 128.0, 25.0]);
    // Out of the region: `at_metres` answers nothing there and
    // `contains_point` answers false for every parcel.
    arrive_in(&mut scene, ghost, [-56.0, 128.0, 25.0]);
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ViewChild {
            agent: child,
            pose: pose_at([6.0, 2.0, 30.0]),
            owner,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;

    // A request first, so West's sequence clock holds 8: the abandon's
    // over-parcel send is a snap send at sequence 0, which reuses the
    // stored sequence instead of writing 0 (`LandObject.cs` 509-519).
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ParcelProperties {
            agent: owner,
            query: crate::parcels::PropertiesRequest {
                west: 0.0,
                south: 0.0,
                east: 8.0,
                north: 4.0,
                sequence_id: 8,
                snap_selection: false,
            },
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    sent.lock().unwrap().clear();
    for feed in [&owner_feed, &stranger_feed, &ghost_feed, &child_feed] {
        let _ = feed.take_avatar_packets(usize::MAX);
    }

    apply(
        Inbound::ParcelRelease {
            agent: owner,
            local_id,
        },
        &mut scene,
    );

    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(stored.owner, estate, "the estate owner takes it");
    assert!(stored.group.is_nil(), "the group goes");
    assert!(!stored.group_owned, "and it is no longer group-owned");
    assert_eq!(stored.sale_price, 0, "the sale price clears");
    assert!(stored.auth_buyer.is_nil(), "the authorised buyer clears");
    assert_eq!(
        stored.flags & ownership_sale_mask(),
        0,
        "the four sale bits come off"
    );
    assert_ne!(
        stored.flags & crate::parcels::edit::flags::SOUND_LOCAL,
        0,
        "SoundLocal stays"
    );

    let queued = sent.lock().unwrap();
    let elements = |agent: Uuid| -> Vec<String> {
        queued
            .iter()
            .filter(|(to, _)| *to == agent)
            .map(|(_, element)| String::from_utf8(element.clone()).unwrap())
            .collect()
    };
    let owner_elements = elements(owner);
    assert_eq!(owner_elements.len(), 1, "the acting root hears one send");
    assert!(
        owner_elements[0].contains("<key>SequenceID</key><integer>8</integer>")
            && owner_elements[0].contains("<key>SnapSelection</key><boolean>1</boolean>"),
        "{}",
        owner_elements[0]
    );
    // The stored change rides the wire: the estate owner, the zero group
    // and the cleared sale fields.
    assert!(
        owner_elements[0].contains(&format!("<key>OwnerID</key><uuid>{estate}</uuid>")),
        "{}",
        owner_elements[0]
    );
    assert!(
        owner_elements[0].contains("<key>GroupID</key><uuid />")
            && owner_elements[0].contains("<key>SalePrice</key><integer />")
            && owner_elements[0].contains("<key>AuthBuyerID</key><uuid />"),
        "{}",
        owner_elements[0]
    );
    // The root over another parcel, the child and the root over no
    // parcel all hear the abandoned parcel at -10000, no snap.
    for listener in [stranger, ghost, child] {
        let heard = elements(listener);
        assert_eq!(heard.len(), 1, "{listener} hears one send");
        assert!(
            heard[0].contains("<key>SequenceID</key><integer>-10000</integer>")
                && heard[0].contains("<key>SnapSelection</key><boolean>0</boolean>"),
            "{listener}: {}",
            heard[0]
        );
    }
    drop(queued);

    // The overlay reaches every client — the root over no parcel
    // included — four 1024-cell chunks for a 256 m region.
    for feed in [&owner_feed, &stranger_feed, &ghost_feed, &child_feed] {
        assert_eq!(
            chunk_sequences(&overlays(feed)),
            (0..4).collect::<Vec<_>>(),
            "the overlay reaches every client"
        );
    }
}

/// The two walks are two audiences (Q746's first-pass review): the pin's
/// overlay fan-out is `m_scene.ForEachClient(SendParcelOverlay)`
/// (`LandManagementModule.cs` 1769), and `Scene.ForEachClient` walks the
/// client manager (`Scene.cs` 5957-5960) — every connected client — while
/// `SendLandUpdateToAvatars` (`LandObject.cs` 1028-1052) walks the scene
/// graph's presences through `ForEachScenePresence` (`Scene.cs` 5800).
/// Every other test in this file seats each viewer it opens before the
/// operation, so only this case separates the two walks: the owner's
/// viewer attaches and never arrives — in `viewer_order()`, out of
/// `presences` — and its admitted abandon must reach it with the four
/// overlay chunks and no parcel element, while the seated root over the
/// parcel hears the same four chunks and the stored sequence with the
/// pin's snap flag. A walk over presences in place of the clients, or a
/// presence walk dropped or merged into the client walk, reddens one of
/// the assertions below.
#[tokio::test]
async fn an_unseated_viewer_hears_the_overlay_and_no_parcel_element() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let owner = west_owner();
    let witness = Uuid::from_u128(67);
    // The acting owner attaches as a client and never arrives: the client
    // walk reaches it, the presence walk cannot.
    let (owner_feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    let (witness_feed, _) = open_viewer_flags(&mut scene, witness, true, 1 << 7);
    arrive_in(&mut scene, witness, [6.0, 2.0, 30.0]);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    // Drain what the attaches and the arrival sent, so the assertions read
    // only the abandon's sends.
    let _ = owner_feed.take_avatar_packets(usize::MAX);
    let _ = witness_feed.take_avatar_packets(usize::MAX);
    sent.lock().unwrap().clear();

    apply(
        Inbound::ParcelRelease {
            agent: owner,
            local_id,
        },
        &mut scene,
    );

    // The abandon was admitted and stored — the estate owner takes West —
    // so what the feeds and the recorder hold is the walks' doing, not a
    // refused gate's silence.
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(
        stored.owner,
        default_parcel_owner(),
        "the abandon is admitted"
    );

    let queued = sent.lock().unwrap();
    let owner_elements = queued.iter().filter(|(to, _)| *to == owner).count();
    assert_eq!(
        owner_elements, 0,
        "the unseated viewer hears no parcel element"
    );
    let witness_elements: Vec<(i32, bool)> = queued
        .iter()
        .filter(|(to, _)| *to == witness)
        .map(|(_, element)| element_seq_snap(element))
        .collect();
    assert_eq!(
        witness_elements,
        [(0, true)],
        "the seated root over the parcel hears the stored sequence with the snap flag"
    );
    drop(queued);

    // Both walks are alive in the same run: the client walk reaches the
    // viewer whose presence is not seated, and the presence walk reaches
    // the seated root.
    assert_eq!(
        chunk_sequences(&overlays(&owner_feed)),
        (0..4).collect::<Vec<_>>(),
        "the overlay reaches the viewer whose presence is not seated"
    );
    assert_eq!(
        chunk_sequences(&overlays(&witness_feed)),
        (0..4).collect::<Vec<_>>(),
        "the overlay reaches the seated root too"
    );
}

/// A refused gate is the pin's silent return (1759): a stranger's abandon
/// of West stores nothing and sends nothing — no element and no overlay —
/// even standing over the parcel.
#[tokio::test]
async fn a_stranger_s_abandon_stores_and_sends_nothing() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let stranger = Uuid::from_u128(54);
    let (feed, _) = open_viewer(&mut scene, stranger, true);
    arrive_in(&mut scene, stranger, [6.0, 2.0, 30.0]);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    let _ = feed.take_avatar_packets(usize::MAX);
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();

    apply(
        Inbound::ParcelRelease {
            agent: stranger,
            local_id,
        },
        &mut scene,
    );

    let after = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(after, before, "the parcel is untouched");
    assert!(sent.lock().unwrap().is_empty(), "no element goes out");
    assert!(overlays(&feed).is_empty(), "no overlay goes out");
}

/// The refusal is subtler than the abandon's: `CanReclaimParcel`
/// (1165-1171) opens the estate branch with `allowEstateManager` true,
/// and the branch admits the estate's manager and owner — the stranger
/// is neither, so the reclaim is the pin's silent return: nothing stored,
/// no element and no overlay sent. The test is the release handler's
/// `estate_staff` context entry made observable: a handler that read every
/// actor as estate staff would admit this reclaim and go red here.
#[tokio::test]
async fn a_stranger_s_reclaim_stores_and_sends_nothing() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let stranger = Uuid::from_u128(57);
    let (feed, _) = open_viewer(&mut scene, stranger, true);
    arrive_in(&mut scene, stranger, [6.0, 2.0, 30.0]);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    let _ = feed.take_avatar_packets(usize::MAX);
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();

    apply(
        Inbound::ParcelReclaim {
            agent: stranger,
            local_id,
        },
        &mut scene,
    );

    let after = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(after, before, "the parcel is untouched");
    assert!(sent.lock().unwrap().is_empty(), "no element goes out");
    assert!(overlays(&feed).is_empty(), "no overlay goes out");
}

/// The reclaim's stored fields (1785-1794): the estate owner, this
/// instant's claim time, the group gone, the sale fields cleared and the
/// three avatar fields back on. West stores SeeAVs and GroupAVSounds false
/// out of the region fixture, and this case seeds AnyAVSounds false through
/// the store's own replace path before the scene is built, so all three
/// writes at 1791-1793 are turns from false to true — in the stored parcel
/// and in the element the acting root hears. The stock fixture carries
/// AnyAVSounds true, where the pin's write moves nothing and a port that
/// drops it is indistinguishable from one that makes it. The audience is the
/// abandon's: the acting root at the stored sequence with snap, the root
/// over no parcel at -10000.
#[tokio::test]
async fn a_reclaim_stamps_the_claim_time_and_the_three_avatar_fields() {
    let loaded = loaded_region_parcels().await;
    let local_id = loaded.at_metres(6.0, 2.0).unwrap().local_id;
    // The seed: `replaced` is the store's own write path for a changed
    // parcel, so the scene is built over a West whose AnyAVSounds is already
    // off rather than over a map the handler swaps out from under it.
    let mut west = loaded
        .by_local_id(local_id)
        .cloned()
        .expect("West is in the region fixture");
    west.any_av_sounds = false;
    let parcels = Arc::new(
        loaded
            .replaced(local_id, west)
            .expect("the parcel the accessor answered"),
    );
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let owner = west_owner();
    let estate = default_parcel_owner();
    let ghost = Uuid::from_u128(55);
    let (owner_feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    let (ghost_feed, _) = open_viewer_flags(&mut scene, ghost, true, 1 << 7);
    arrive_in(&mut scene, owner, [6.0, 2.0, 30.0]);
    arrive_in(&mut scene, ghost, [-56.0, 128.0, 25.0]);
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert!(
        !before.see_avs && !before.any_av_sounds && !before.group_av_sounds,
        "all three avatar fields start off: {}, {}, {}",
        before.see_avs,
        before.any_av_sounds,
        before.group_av_sounds
    );
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32;
    let _ = owner_feed.take_avatar_packets(usize::MAX);
    let _ = ghost_feed.take_avatar_packets(usize::MAX);

    apply(
        Inbound::ParcelReclaim {
            agent: owner,
            local_id,
        },
        &mut scene,
    );

    let end = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i32;
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(stored.owner, estate, "the estate owner takes it");
    assert!(
        stored.claim_date >= start && stored.claim_date <= end,
        "the claim time is this instant: {}",
        stored.claim_date
    );
    assert!(stored.group.is_nil(), "the group goes");
    assert_eq!(stored.sale_price, 0, "the sale price clears");
    assert!(stored.auth_buyer.is_nil(), "the authorised buyer clears");
    assert!(stored.see_avs, "SeeAVs comes back");
    assert!(stored.any_av_sounds, "AnyAVSounds comes back");
    assert!(stored.group_av_sounds, "GroupAVSounds comes back");
    assert_eq!(
        stored.flags & ownership_sale_mask(),
        0,
        "the four bits come off"
    );

    let queued = sent.lock().unwrap();
    let heard = |agent: Uuid| -> Vec<String> {
        queued
            .iter()
            .filter(|(to, _)| *to == agent)
            .map(|(_, element)| String::from_utf8(element.clone()).unwrap())
            .collect()
    };
    // No request primed the clock, so the acting root's snap send reads
    // the clock's zero (`LandObject.cs` 511-513).
    let owner_elements = heard(owner);
    assert_eq!(owner_elements.len(), 1, "the acting root hears one send");
    assert!(
        owner_elements[0].contains("<key>SequenceID</key><integer />")
            && owner_elements[0].contains("<key>SnapSelection</key><boolean>1</boolean>"),
        "{}",
        owner_elements[0]
    );
    // The element carries the same three turns the store made, read off the
    // wire text. All three started off in this case, so a `1` is the flip
    // the pin's 1791-1793 writes and not a value the fixture already held.
    for key in ["SeeAVs", "AnyAVSounds", "GroupAVSounds"] {
        assert_eq!(
            keyed_boolean(&owner_elements[0], key),
            Some(true),
            "the acting root's element carries {key} on: {}",
            owner_elements[0]
        );
    }
    let ghost_elements = heard(ghost);
    assert_eq!(
        ghost_elements.len(),
        1,
        "the root over no parcel hears one send"
    );
    assert!(
        ghost_elements[0].contains("<key>SequenceID</key><integer>-10000</integer>"),
        "{}",
        ghost_elements[0]
    );
    drop(queued);
    assert_eq!(
        chunk_sequences(&overlays(&owner_feed)),
        (0..4).collect::<Vec<_>>()
    );
    assert_eq!(
        chunk_sequences(&overlays(&ghost_feed)),
        (0..4).collect::<Vec<_>>(),
        "the overlay reaches the root over no parcel"
    );
}

/// The two gates disagree about the estate manager (`PermissionsModule.cs`
/// 1162, 1170): `CanAbandonParcel` passes `allowEstateManager` false, so
/// the manager's abandon of West is the pin's silent return, while
/// `CanReclaimParcel` passes true and the manager's reclaim stores and
/// sends.
#[tokio::test]
async fn an_estate_manager_may_reclaim_but_not_abandon() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let manager = Uuid::from_u128(56);
    scene
        .parcels
        .as_ref()
        .unwrap()
        .set_estate(Some(default_parcel_owner()), vec![manager], false);
    let _ = open_viewer(&mut scene, manager, true);
    arrive_in(&mut scene, manager, [6.0, 2.0, 30.0]);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();

    apply(
        Inbound::ParcelRelease {
            agent: manager,
            local_id,
        },
        &mut scene,
    );
    let after = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(after, before, "the manager's abandon is refused");
    assert!(sent.lock().unwrap().is_empty(), "and sends nothing");

    apply(
        Inbound::ParcelReclaim {
            agent: manager,
            local_id,
        },
        &mut scene,
    );
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(stored.owner, default_parcel_owner(), "the reclaim stores");
    assert_eq!(
        sent.lock().unwrap().len(),
        1,
        "and the acting root hears it"
    );
}

/// The deed (1894-1898 into `LandObject.DeedToGroup` 772-784): a zero or
/// foreign group is the silent return before the gate, and the owner's
/// deed to the parcel's own group puts the group as owner, marks the
/// parcel group-owned and clears the four bits — while the sale price,
/// the authorised buyer and the claim date stay, because `DeedToGroup`
/// writes none of them.
#[tokio::test]
async fn a_deed_moves_the_parcel_to_its_own_group_and_keeps_the_sale() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let owner = west_owner();
    let group = west_group();
    let (feed, _) = open_viewer(&mut scene, owner, true);
    arrive_in(&mut scene, owner, [6.0, 2.0, 30.0]);
    // The deeding agent's own group powers (`LLClientView.GetGroupPowers`
    // 8474-8481), the viewer's rights carrying them: `LandDeed`.
    scene
        .viewers
        .get_mut(&owner)
        .unwrap()
        .link
        .rights
        .groups
        .insert(group, crate::parcels::ownership::powers::LAND_DEED);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    let _ = feed.take_avatar_packets(usize::MAX);

    let foreign = Uuid::from_u128(60);
    apply(
        Inbound::ParcelDeedToGroup {
            agent: owner,
            local_id,
            group_id: foreign,
        },
        &mut scene,
    );
    assert_eq!(
        scene
            .parcels
            .as_ref()
            .unwrap()
            .by_local_id(local_id)
            .cloned()
            .unwrap(),
        before,
        "a foreign group is refused"
    );
    apply(
        Inbound::ParcelDeedToGroup {
            agent: owner,
            local_id,
            group_id: Uuid::nil(),
        },
        &mut scene,
    );
    assert_eq!(
        scene
            .parcels
            .as_ref()
            .unwrap()
            .by_local_id(local_id)
            .cloned()
            .unwrap(),
        before,
        "the zero group is refused"
    );
    assert!(sent.lock().unwrap().is_empty(), "neither refusal sends");

    apply(
        Inbound::ParcelDeedToGroup {
            agent: owner,
            local_id,
            group_id: group,
        },
        &mut scene,
    );
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(stored.owner, group, "the group owns it");
    assert_eq!(stored.group, group, "and it names its group");
    assert!(stored.group_owned, "group-owned");
    assert_eq!(stored.sale_price, 41, "the sale price stays");
    assert_eq!(
        stored.auth_buyer,
        west_auth_buyer(),
        "the authorised buyer stays"
    );
    assert_eq!(stored.claim_date, before.claim_date, "the claim date stays");
    assert_eq!(
        stored.flags & ownership_sale_mask(),
        0,
        "the four bits come off"
    );

    let queued = sent.lock().unwrap();
    let owner_elements: Vec<String> = queued
        .iter()
        .filter(|(to, _)| *to == owner)
        .map(|(_, element)| String::from_utf8(element.clone()).unwrap())
        .collect();
    assert_eq!(owner_elements.len(), 1, "the acting root hears one send");
    assert!(
        owner_elements[0].contains(&format!("<key>OwnerID</key><uuid>{group}</uuid>"))
            && owner_elements[0].contains("<key>SalePrice</key><integer>41</integer>"),
        "{}",
        owner_elements[0]
    );
    drop(queued);
    assert_eq!(
        chunk_sequences(&overlays(&feed)),
        (0..4).collect::<Vec<_>>(),
        "the overlay reaches the client"
    );
}

/// The deed's folded region answers: a member holding `LandDeed` who is
/// not the owner is refused ("Only the owner can deed!", 1184-1185), and
/// the administrator the region installs deeds anyone's grouped parcel
/// (1181-1182).
#[tokio::test]
async fn a_deed_folds_the_regions_answers_into_the_gate() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let group = west_group();
    let member = Uuid::from_u128(61);
    let admin = Uuid::from_u128(62);
    let _ = open_viewer(&mut scene, member, true);
    let _ = open_viewer(&mut scene, admin, true);
    arrive_in(&mut scene, member, [6.0, 2.0, 30.0]);
    arrive_in(&mut scene, admin, [16.0, 2.0, 30.0]);
    scene
        .viewers
        .get_mut(&member)
        .unwrap()
        .link
        .rights
        .groups
        .insert(group, crate::parcels::ownership::powers::LAND_DEED);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;
    let before = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();

    apply(
        Inbound::ParcelDeedToGroup {
            agent: member,
            local_id,
            group_id: group,
        },
        &mut scene,
    );
    assert_eq!(
        scene
            .parcels
            .as_ref()
            .unwrap()
            .by_local_id(local_id)
            .cloned()
            .unwrap(),
        before,
        "a member is not the owner"
    );
    assert!(sent.lock().unwrap().is_empty(), "and nothing is sent");

    scene
        .parcels
        .as_ref()
        .unwrap()
        .set_administrator(Arc::new(move |agent| agent == admin));
    apply(
        Inbound::ParcelDeedToGroup {
            agent: admin,
            local_id,
            group_id: group,
        },
        &mut scene,
    );
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(stored.owner, group, "the administrator's deed stores");
    assert!(!sent.lock().unwrap().is_empty(), "and sends");
}

/// An unknown local id stores and sends nothing for all three handlers,
/// as `m_landList.TryGetValue`'s false branch does (1755-1756, 1779-1780,
/// 1889-1890). The actor is an administrator — the rule all three gates
/// admit (1149, 1181-1183) — so the gate's refusal cannot stand in for the
/// lookup's: the only thing that answers nothing here is the unknown id.
#[tokio::test]
async fn the_ownership_handlers_ignore_an_unknown_parcel_id() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let agent = Uuid::from_u128(63);
    scene
        .parcels
        .as_ref()
        .unwrap()
        .set_administrator(Arc::new(move |who| who == agent));
    let _ = open_viewer(&mut scene, agent, true);
    arrive_in(&mut scene, agent, [6.0, 2.0, 30.0]);
    let count = scene.parcels.as_ref().unwrap().parcels().len();

    apply(
        Inbound::ParcelRelease {
            agent,
            local_id: 999,
        },
        &mut scene,
    );
    apply(
        Inbound::ParcelReclaim {
            agent,
            local_id: 999,
        },
        &mut scene,
    );
    apply(
        Inbound::ParcelDeedToGroup {
            agent,
            local_id: 999,
            group_id: west_group(),
        },
        &mut scene,
    );

    assert_eq!(
        scene.parcels.as_ref().unwrap().parcels().len(),
        count,
        "no parcel is stored"
    );
    assert!(sent.lock().unwrap().is_empty(), "and nothing is sent");
}

/// Under bypass the module answers `m_bypassPermissionsValue` (true)
/// before any rule (1160), so a stranger's abandon of West stores and
/// sends: the region's folded mode, as `edit.rs`'s gates fold it.
#[tokio::test]
async fn a_bypass_region_lets_a_stranger_abandon() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let stranger = Uuid::from_u128(64);
    let _ = open_viewer(&mut scene, stranger, true);
    arrive_in(&mut scene, stranger, [6.0, 2.0, 30.0]);
    scene.permission_mode = PermissionMode::Bypass;
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;

    apply(
        Inbound::ParcelRelease {
            agent: stranger,
            local_id,
        },
        &mut scene,
    );

    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    assert_eq!(
        stored.owner,
        default_parcel_owner(),
        "the bypass answer admits the stranger"
    );
    assert_eq!(stored.sale_price, 0, "and the reset stores");
    assert_eq!(
        sent.lock().unwrap().len(),
        1,
        "the acting root over West hears the send"
    );
}

/// The sequence clock's -10000 store (`LandObject.cs` 517): a child's send
/// writes -10000 into the land object's clock, so a root over the parcel
/// the walk reaches afterwards reuses -10000 with the snap selection true —
/// the pin's own quirk, which the fixture's `deed-child-actor` case
/// records. The walk takes viewers by local id, so the child is opened
/// before the witness and the acting root's primed clock is spent by its
/// own send first.
#[tokio::test]
async fn a_child_first_walk_sends_the_next_root_the_stored_clock() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let sent = record_parcels_by_agent(&mut scene);
    let owner = west_owner();
    let child = Uuid::from_u128(65);
    let witness = Uuid::from_u128(66);
    let (owner_feed, _) = open_viewer_flags(&mut scene, owner, true, 1 << 7);
    let (child_feed, _) = open_viewer_flags(&mut scene, child, true, 0);
    let (witness_feed, _) = open_viewer_flags(&mut scene, witness, true, 1 << 7);
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ViewChild {
            agent: child,
            pose: pose_at([6.0, 2.0, 30.0]),
            owner,
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    arrive_in(&mut scene, owner, [6.0, 2.0, 30.0]);
    arrive_in(&mut scene, witness, [6.0, 2.0, 30.0]);
    let local_id = parcels.at_metres(6.0, 2.0).unwrap().local_id;

    // A request first, so West's sequence clock holds 8: the acting root's
    // over-parcel send is a snap send at sequence 0, which reuses the
    // stored sequence instead of writing 0 (`LandObject.cs` 509-519).
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ParcelProperties {
            agent: owner,
            query: crate::parcels::PropertiesRequest {
                west: 0.0,
                south: 0.0,
                east: 8.0,
                north: 4.0,
                sequence_id: 8,
                snap_selection: false,
            },
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    for feed in [&owner_feed, &child_feed, &witness_feed] {
        let _ = feed.take_avatar_packets(usize::MAX);
    }
    sent.lock().unwrap().clear();

    apply(
        Inbound::ParcelRelease {
            agent: owner,
            local_id,
        },
        &mut scene,
    );

    let queued = sent.lock().unwrap();
    let elements = |agent: Uuid| -> Vec<String> {
        queued
            .iter()
            .filter(|(to, _)| *to == agent)
            .map(|(_, element)| String::from_utf8(element.clone()).unwrap())
            .collect()
    };
    // The acting root, walked first, reuses the primed clock.
    let owner_elements = elements(owner);
    assert_eq!(owner_elements.len(), 1, "the acting root hears one send");
    assert!(
        owner_elements[0].contains("<key>SequenceID</key><integer>8</integer>")
            && owner_elements[0].contains("<key>SnapSelection</key><boolean>1</boolean>"),
        "{}",
        owner_elements[0]
    );
    // The child, walked second, hears -10000 with no snap — and its send
    // stores -10000 into West's clock.
    let child_elements = elements(child);
    assert_eq!(child_elements.len(), 1, "the child hears one send");
    assert!(
        child_elements[0].contains("<key>SequenceID</key><integer>-10000</integer>")
            && child_elements[0].contains("<key>SnapSelection</key><boolean>0</boolean>"),
        "{}",
        child_elements[0]
    );
    // The witness root over the parcel, walked last, reuses the stored
    // clock: -10000 with the snap selection true (509-519).
    let witness_elements = elements(witness);
    assert_eq!(witness_elements.len(), 1, "the witness root hears one send");
    assert!(
        witness_elements[0].contains("<key>SequenceID</key><integer>-10000</integer>")
            && witness_elements[0].contains("<key>SnapSelection</key><boolean>1</boolean>"),
        "{}",
        witness_elements[0]
    );
    drop(queued);
    for feed in [&owner_feed, &child_feed, &witness_feed] {
        assert_eq!(
            chunk_sequences(&overlays(feed)),
            (0..4).collect::<Vec<_>>(),
            "the overlay reaches every client"
        );
    }
}

/// The keyed `<integer>` a parcel element carries; the encoder writes a
/// zero as the empty `<integer />` (`properties.rs`).
fn keyed_integer(text: &str, key: &str) -> Option<i32> {
    let marker = format!("<key>{key}</key>");
    let rest = text.find(&marker)? + marker.len();
    let rest = &text[rest..];
    if rest.starts_with("<integer />") {
        return Some(0);
    }
    let rest = rest.strip_prefix("<integer>")?;
    let end = rest.find("</integer>")?;
    rest[..end].parse().ok()
}

/// The keyed `<boolean>` a parcel element carries, `1` or `0`.
fn keyed_boolean(text: &str, key: &str) -> Option<bool> {
    let marker = format!("<key>{key}</key>");
    let rest = text.find(&marker)? + marker.len();
    let rest = &text[rest..];
    let rest = rest.strip_prefix("<boolean>")?;
    let end = rest.find("</boolean>")?;
    match &rest[..end] {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// The (sequence, snap-selection) pair one ownership element carries.
fn element_seq_snap(element: &[u8]) -> (i32, bool) {
    let text = String::from_utf8(element.to_vec()).expect("the element is XML text");
    let sequence = keyed_integer(&text, "SequenceID")
        .unwrap_or_else(|| panic!("the element carries SequenceID: {text}"));
    let snap = keyed_boolean(&text, "SnapSelection")
        .unwrap_or_else(|| panic!("the element carries SnapSelection: {text}"));
    (sequence, snap)
}

/// Seat a child under a seated root, the way `Request::ViewChild` does.
fn seat_child(scene: &mut Scene, child: Uuid, owner: Uuid) {
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ViewChild {
            agent: child,
            pose: pose_at([6.0, 2.0, 30.0]),
            owner,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
}

/// Every recorded audience walk (Q746): the fixture's cases replayed
/// through the real handlers, with what `send_ownership_update` emits
/// compared against `fixtures/parcel-ownership/observations.json` instead
/// of against sequences the test seeded. Each case gets a fresh scene: the
/// case's stored parcel on a cover map at the fixture's local id, the
/// estate and the administrator rule the case's input derives, the
/// actor's group powers in the viewer's rights, and the four audience
/// members opened in the walk's order — actor, witness, ghost, child —
/// with the actor seated per `actorPresence`: a root over the parcel, a
/// child under the ghost, or nobody at all. The parcel's clock is primed
/// to the fixture's `primedSequence` the way the oracle primed
/// `m_lastSeqId`, then the operation runs through `apply` and every
/// audience's properties pairs and overlay sequences are compared.
///
/// The stored-parcel facts and the gate answers stay
/// `every_case_matches_the_pin`'s; this test owns the send path. The
/// recording's `currentParcelUuid` is compared against nothing — the
/// re-stamp is the gap `docs/found/Q746.md` records.
#[tokio::test]
async fn every_recorded_audience_walk_matches_the_pin() {
    let fx = fixture();
    assert!(
        fx.cases.len() >= 38,
        "the fixture carries {} cases",
        fx.cases.len()
    );
    for row in &fx.cases {
        replay_case(&fx, row);
    }
}

/// One case: materialize the scene, seat the walk, prime the clock,
/// apply the operation and compare what every audience member heard.
fn replay_case(fx: &Fixture, row: &Row) {
    let case = &row.observed.id;
    assert_eq!(case, &row.input.id, "the row's two halves agree");
    let users = &fx.users;
    let before = &row.observed.before;
    let actor = actor_of(users, &row.input);
    let derived = context_from(users, &row.input, before, actor);

    // The map: the case's stored parcel at the fixture's local id over
    // the whole 256 m region the fixture's region size names, with the
    // estate and the administrator rule the case derives. The cover
    // map's single parcel is at local id 1, the fixture's, and the
    // replaced map keeps the estate row shared.
    let map = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    let parcel = parcel_from(before, fx.seeded_claim);
    let updated = map
        .replaced(parcel.local_id, parcel)
        .expect("the cover parcel");
    let managers = if row.input.estate_managers {
        vec![fixture_uuid(&users.manager)]
    } else {
        Vec::new()
    };
    updated.set_estate(Some(fixture_uuid(&users.estate_owner)), managers, false);
    let administrator = derived.administrator;
    let acting = actor;
    updated.set_administrator(Arc::new(move |agent| administrator && agent == acting));
    let mut scene = scene_with(&Arc::new(updated));
    scene.permission_mode = derived.permissions;

    let witness = fixture_uuid(&users.witness);
    let ghost = fixture_uuid(&users.ghost);
    let child = fixture_uuid(&users.child_agent);
    let sent = record_parcels_by_agent(&mut scene);
    let mut feeds: HashMap<Uuid, Arc<ViewerFeed>> = HashMap::new();
    // The audience opens in the walk's order. The actor with no presence
    // is no client at all and opens nothing.
    if row.input.actor_presence != "none" {
        let teleport = if row.input.actor_presence == "child" {
            0
        } else {
            1 << 7
        };
        let (feed, _) = open_viewer_flags(&mut scene, actor, true, teleport);
        feeds.insert(actor, feed);
    }
    let (feed, _) = open_viewer_flags(&mut scene, witness, true, 1 << 7);
    feeds.insert(witness, feed);
    let (feed, _) = open_viewer_flags(&mut scene, ghost, true, 1 << 7);
    feeds.insert(ghost, feed);
    let (feed, _) = open_viewer_flags(&mut scene, child, true, 0);
    feeds.insert(child, feed);

    // The seating: the ghost first, the children's owner — the root over
    // no parcel the recording names, out of the region, where
    // `contains_point` answers false for every parcel. The actor per the
    // case, and the witness a root over the parcel.
    arrive_in(&mut scene, ghost, [-56.0, 128.0, 25.0]);
    match row.input.actor_presence.as_str() {
        "root" => arrive_in(&mut scene, actor, [6.0, 2.0, 30.0]),
        "child" => seat_child(&mut scene, actor, ghost),
        "none" => {}
        other => panic!("{case}: unknown actor presence {other}"),
    }
    arrive_in(&mut scene, witness, [10.0, 6.0, 30.0]);
    seat_child(&mut scene, child, ghost);

    // The groups proxy answers the actor's membership in the parcel's own
    // group and nothing else, and no groups module registered answers no
    // membership at all; the handler reads the rights its viewer carries.
    if row.input.member
        && !row.input.no_groups_module
        && let Some(viewer) = scene.viewers.get_mut(&actor)
    {
        viewer
            .link
            .rights
            .groups
            .insert(fixture_uuid(&before.group_id), row.input.powers);
    }

    // The pin's clock: the oracle primed `m_lastSeqId` to the fixture's
    // `primedSequence` before every case; the frame's land clock takes
    // the same first value through a properties request over the parcel.
    let (reply, _answer) = oneshot::channel();
    assert!(answer(
        Request::ParcelProperties {
            agent: witness,
            query: crate::parcels::PropertiesRequest {
                west: 0.0,
                south: 0.0,
                east: 8.0,
                north: 4.0,
                sequence_id: fx.primed_sequence,
                snap_selection: false,
            },
            reply,
        },
        &mut scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    sent.lock().unwrap().clear();
    for feed in feeds.values() {
        let _ = feed.take_avatar_packets(usize::MAX);
    }

    let local_id = before.local_id;
    match row.input.op.as_str() {
        "abandon" => apply(
            Inbound::ParcelRelease {
                agent: actor,
                local_id,
            },
            &mut scene,
        ),
        "reclaim" => apply(
            Inbound::ParcelReclaim {
                agent: actor,
                local_id,
            },
            &mut scene,
        ),
        "deed" => apply(
            Inbound::ParcelDeedToGroup {
                agent: actor,
                local_id,
                group_id: deed_group_of(users, &row.input, before),
            },
            &mut scene,
        ),
        other => panic!("{case}: unknown op {other}"),
    }

    let mut tags: Vec<&str> = row
        .observed
        .audiences
        .iter()
        .map(|audience| audience.tag.as_str())
        .collect();
    tags.sort_unstable();
    assert_eq!(
        tags,
        ["actor", "child", "ghost", "witness"],
        "{case}: the walk recorded four audience members"
    );

    let queued = sent.lock().unwrap();
    for audience in &row.observed.audiences {
        let expected = match audience.tag.as_str() {
            "actor" => actor,
            "witness" => witness,
            "ghost" => ghost,
            // The tag set is pinned above, so only the child remains.
            _ => child,
        };
        let agent = fixture_uuid(&audience.agent_id);
        assert_eq!(
            agent, expected,
            "{case}: the {} audience member",
            audience.tag
        );
        // The properties pairs the elements carried, in the walk's order.
        let heard: Vec<(i32, bool)> = queued
            .iter()
            .filter(|(to, _)| *to == agent)
            .map(|(_, element)| element_seq_snap(element))
            .collect();
        let recorded: Vec<(i32, bool)> = audience
            .properties
            .iter()
            .map(|entry| (entry.sequence_id, entry.snap_selection))
            .collect();
        assert_eq!(
            heard, recorded,
            "{case}: the {} heard the recorded properties",
            audience.tag
        );
        // The overlay chunks the feed received.
        match feeds.get(&agent) {
            Some(feed) => {
                let chunks = overlays(feed);
                assert_eq!(
                    chunks.len(),
                    audience.overlays,
                    "{case}: the {} overlay count",
                    audience.tag
                );
                assert_eq!(
                    chunk_sequences(&chunks),
                    audience.overlay_sequences,
                    "{case}: the {} overlay sequences",
                    audience.tag
                );
            }
            // The actor with no presence is no client — the oracle's
            // audience setup records that an actor with no presence is
            // neither seated nor connected — and a refused case reaches
            // neither walk, so the recorded zero is the model's; the
            // frame's real proof for this recipient is the properties
            // comparison above, against the actual capture.
            None => {
                assert_eq!(
                    audience.overlays, 0,
                    "{case}: the presence-less {} recorded an overlay",
                    audience.tag
                );
                assert!(
                    audience.overlay_sequences.is_empty(),
                    "{case}: the presence-less {} recorded overlay sequences",
                    audience.tag
                );
            }
        }
    }
}
