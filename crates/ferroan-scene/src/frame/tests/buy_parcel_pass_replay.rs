// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q712's (P5.5) parcel pass purchase through the frame's real dispatch:
//! `fixtures/access-list/observations.json`'s `buy_pass` rows, written by
//! `tools/access-list-oracle` from the pin's real `ClientParcelBuyPass`
//! (`LandManagementModule.cs` 556-669) at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, replayed here through
//! `Inbound::ParcelBuyPass` — the post the region's `SceneCall` arm queues —
//! onto a scene carrying exactly what the recorded input describes, and the
//! buyer's feed and the parcel map read back against the recording.
//!
//! What the replay proves that the pure one in `parcels::buy_pass` cannot:
//! the dispatch reaches the handler, the handler reads the parcel's own pass
//! fields, flags, owner and group-owned bit, the estate row's `TaxFree`, the
//! frame's wall clock as its `now` (599), and the money module's registration
//! (634); and the answers land where the pin's do — the alerts on the
//! buyer's own feed with the pin's modal flag, the grant in the map's stored
//! list with the row moved to the end, and the money exchange's every
//! argument (642, 650) read back through the recording module's log.
//!
//! Two rows the frame cannot drive: `not-covered-alert` and
//! `move-failed-alert`. Their recorders answer the money module a false the
//! shipped module never gives — `AmountCovered` (792-795) and `MoveMoney`
//! (868-871) are always true under Ferroan's `MoneyModule`, as under the
//! pin's — so the frame's money path always reaches the grant. The pure
//! replay carries those two rows' alert texts through `money_step_outcome`.
//!
//! The recording's money call log — `ObservePass` records every call the
//! probe took — is read back through `MoneyModule::recording`, the test-only
//! capture the shipped stubs keep no trace of in production: the
//! `amount_covered` place and the `move_money` arguments the frame's
//! exchange passed (642, 650), field for field. One thing the recording
//! carries that the frame still does not observe: the land-stored event
//! count (659, 668 — the frame's map replace stands in for the pin's event,
//! as the access update's does for its `UpdateLandObject`, so there is no
//! counter to read).

use std::sync::Arc;

use super::{
    Config, Heightmap, Inbound, PhysicsScaleLimits, TerrainFrame, apply, attach,
    loaded_region_parcels, open_viewer_flags, scene_with, wait_frames,
};
use crate::avatars::AvatarPacket;
use crate::money::{MoneyCall, MoneyModule, MoneyModuleConfig};
use crate::parcels::LandAccess;
use crate::parcels::buy_pass::fixture::{
    BASE_FLAGS, PIN, PassFixture, PassRow, actor_id, load, name_of, uuid,
};
use uuid::Uuid;

/// The fixed instant the wall-clock getters read (Q510's seam), the fixture's
/// reference second: the oracle's retry loop fixes the handler's own reading
/// (599) to it, and the seeds' offsets read from it.
const REF: i64 = 1_700_000_000;

/// Every recorded case through the real dispatch: the scene the case's input
/// describes, the call on the buyer's behalf, the feed and the map read back
/// against the recording.
#[tokio::test]
async fn every_recorded_pass_case_lands_on_the_buyers_feed_and_the_map() {
    let fixture = load();
    assert_eq!(fixture.revision, PIN, "the fixture records the row's pin");
    assert_eq!(
        fixture.buy_pass.len(),
        30,
        "the fixture carries every pass case"
    );
    let parcels = loaded_region_parcels().await;
    let local_id = parcels.at_metres(128.0, 128.0).unwrap().local_id;
    let mut skipped = Vec::new();
    for row in &fixture.buy_pass {
        // The two failure recorders answer the money module a false the
        // shipped module never gives, so the frame cannot drive them; the
        // pure replay in `parcels::buy_pass` carries their rows.
        if matches!(row.input.money.as_str(), "not-covered" | "move-failed") {
            skipped.push(row.input.id.clone());
            continue;
        }
        run_case(&parcels, local_id, &fixture, row);
    }
    assert_eq!(
        skipped,
        ["not-covered-alert", "move-failed-alert"],
        "exactly the two recorder-only rows stay out"
    );
}

/// One recorded case: the scene built from its input, the call driven on the
/// buyer's behalf, and the feed and the map against its observed half.
fn run_case(
    parcels: &Arc<crate::parcels::ParcelMap>,
    local_id: i32,
    fixture: &PassFixture,
    row: &PassRow,
) {
    let case = &row.input.id;
    let users = &fixture.users;
    let actor = actor_id(users, &row.input.actor);
    let mut scene = scene_with(parcels);
    // The description's region name (648), as the oracle's scene carries it.
    scene.region_info.sim_name = "Fixture".to_owned();
    let (feed, _) = open_viewer_flags(&mut scene, actor, true, 1 << 7);
    // Whatever the attach queued, the call's own packets come after.
    feed.take_avatar_packets(usize::MAX);
    *scene.wall_override.lock().unwrap() = Some(REF * 1_000_000_000);

    // The parcel the case describes: the pass fields, the flags, the owner
    // and the group-owned bit, and the seed rows under the frozen instant.
    let mut seeded = parcels.by_local_id(local_id).cloned().unwrap();
    seeded.owner = match &row.input.owner_id {
        Some(text) => Uuid::parse_str(text)
            .unwrap_or_else(|error| panic!("{case}: the case's owner id parses: {error}")),
        None => uuid(users, "parcelOwner"),
    };
    seeded.group_owned = row.input.group_owned;
    seeded.flags = row.input.seed_flags.unwrap_or(BASE_FLAGS);
    seeded.pass_hours = row.input.pass_hours.unwrap_or(0.0);
    seeded.pass_price = row.input.pass_price.unwrap_or(0);
    seeded.access = row
        .input
        .seed
        .iter()
        .flatten()
        .map(|seed| LandAccess {
            agent: uuid(users, &seed.agent),
            flags: seed.flags,
            expires: seed.expires_offset.map_or(0, |offset| REF as i32 + offset),
        })
        .collect();
    scene.parcels = Some(Arc::new(parcels.replaced(local_id, seeded).unwrap()));
    // The estate's `TaxFree` (577), on the shared estate row the map reads.
    parcels.set_estate(None, Vec::new(), row.input.tax_free);
    // The registration the mode stands for: the shipped module, or nothing
    // under `none` and the disabled module's section. The shipped mode
    // installs the recording module — the same answers (always true,
    // enabled), and the log is the only place the frame's call site is
    // observable, since the stubs discard every argument in production.
    let mut money_log = None;
    scene.money = match row.input.money.as_str() {
        "none" | "disabled-module" => MoneyModule::new(MoneyModuleConfig {
            enabled: false,
            ..Default::default()
        }),
        "shipped" => {
            let (module, log) = MoneyModule::recording();
            money_log = Some(log);
            module
        }
        other => panic!("{case}: unknown money mode {other}"),
    };

    let drive_id = row.input.land_local_id.unwrap_or(local_id);
    apply(
        Inbound::ParcelBuyPass {
            agent: actor,
            local_id: drive_id,
        },
        &mut scene,
    );

    // Every packet the feed carries is an alert the buyer receives, with the
    // pin's own modal flag; the path sends nothing else.
    let alerts: Vec<(String, bool)> = feed
        .take_avatar_packets(usize::MAX)
        .iter()
        .map(|packet| match packet {
            AvatarPacket::AgentAlertModal(text, modal) => (text.clone(), *modal),
            other => panic!("{case}: the buy pass path sends nothing else, got {other:?}"),
        })
        .collect();
    let expected: Vec<(String, bool)> = row
        .observed
        .alerts
        .iter()
        .map(|alert| (alert.text.clone(), alert.modal))
        .collect();
    assert_eq!(
        alerts, expected,
        "{case}: the alerts the buyer's feed carries"
    );

    // The stored list: the grant's remove-then-append in stored order, the
    // offsets read from the frozen instant, the never-expiring row as null.
    let stored = scene
        .parcels
        .as_ref()
        .unwrap()
        .by_local_id(local_id)
        .cloned()
        .unwrap();
    let stored_rows: Vec<(String, Option<i32>, u32)> = stored
        .access
        .iter()
        .map(|entry| {
            (
                name_of(users, entry.agent),
                if entry.expires == 0 {
                    None
                } else {
                    Some(entry.expires - REF as i32)
                },
                entry.flags,
            )
        })
        .collect();
    let expected_rows: Vec<(String, Option<i32>, u32)> = row
        .observed
        .access
        .iter()
        .map(|entry| (entry.agent.clone(), entry.expires_offset, entry.flags))
        .collect();
    assert_eq!(
        stored_rows, expected_rows,
        "{case}: the stored list after the call"
    );

    // The money calls the frame's exchange made, against the recording's
    // money rows (642, 650): the coverage question first, then the transfer
    // with every argument the pin's caller passed — the buyer, the parcel's
    // owner, the cost, the `LandPassSale` type and the description (648).
    // Ferroan's `amount_covered` reads no arguments (792–795), so that call
    // is pinned by its place in the log; the transfer is pinned field for
    // field. Rows without a money step expect an empty log.
    let recorded: Vec<MoneyCall> = match &money_log {
        Some(log) => log.lock().unwrap().iter().cloned().collect(),
        None => Vec::new(),
    };
    let expected_calls: Vec<MoneyCall> = row
        .observed
        .money
        .iter()
        .flatten()
        .map(|call| match call.method.as_str() {
            "amount_covered" => MoneyCall::AmountCovered,
            "move_money" => MoneyCall::MoveMoney {
                from: uuid(users, &call.agent),
                to: uuid(
                    users,
                    call.to.as_deref().unwrap_or_else(|| {
                        panic!("{case}: the recording's transfer names a receiver")
                    }),
                ),
                amount: call.amount,
                transaction_type: call
                    .transaction_type
                    .unwrap_or_else(|| panic!("{case}: the recording's transfer names a type")),
                text: call
                    .text
                    .clone()
                    .unwrap_or_else(|| panic!("{case}: the recording's transfer names a text")),
            },
            other => panic!("{case}: unknown money call {other}"),
        })
        .collect();
    assert_eq!(
        recorded, expected_calls,
        "{case}: the money calls the frame made"
    );

    // The registration the handler's RequestModuleInterface (634) finds, and
    // the shipped module's balance staying 0 (780-783) — with no module
    // there is no balance to read, and the row records none.
    assert_eq!(
        scene.money.enabled(),
        row.observed.module_registered,
        "{case}: the module registration"
    );
    if let Some(balance) = row.observed.balance_after {
        assert_eq!(
            scene.money.get_balance(),
            balance,
            "{case}: the balance after the call"
        );
    }
}

/// The alert rides the buyer's own feed and nowhere else: two viewers open,
/// the group-owned parcel's one pre-flag alert (581-585, spelling and all)
/// to the buyer, and the bystander's feed empty.
#[tokio::test]
async fn the_alert_rides_the_buyers_own_feed() {
    let parcels = loaded_region_parcels().await;
    let mut scene = scene_with(&parcels);
    let local_id = parcels.at_metres(128.0, 128.0).unwrap().local_id;
    let buyer = Uuid::from_u128(0x61);
    let bystander = Uuid::from_u128(0x62);
    let (buyer_feed, _) = open_viewer_flags(&mut scene, buyer, true, 1 << 7);
    let (bystander_feed, _) = open_viewer_flags(&mut scene, bystander, true, 1 << 7);
    buyer_feed.take_avatar_packets(usize::MAX);
    bystander_feed.take_avatar_packets(usize::MAX);
    *scene.wall_override.lock().unwrap() = Some(REF * 1_000_000_000);
    // A group-owned parcel with the pass list on and an hour for sale: the
    // alert fires before the flag check and the money path never runs.
    let mut seeded = parcels.by_local_id(local_id).cloned().unwrap();
    seeded.group_owned = true;
    seeded.flags |= crate::parcels::edit::flags::USE_PASS_LIST;
    seeded.pass_hours = 1.0;
    seeded.pass_price = 500;
    scene.parcels = Some(Arc::new(parcels.replaced(local_id, seeded).unwrap()));
    apply(
        Inbound::ParcelBuyPass {
            agent: buyer,
            local_id,
        },
        &mut scene,
    );
    assert_eq!(
        buyer_feed.take_avatar_packets(usize::MAX),
        vec![AvatarPacket::AgentAlertModal(
            // The fixture's `group-owned-alert` row records this exact text;
            // the literal, not the module's constant, pins the spelling.
            "pass to group owned parcel not suported".to_owned(),
            false
        )],
        "the buyer hears the pin's own spelling, modal false"
    );
    assert!(
        bystander_feed.take_avatar_packets(usize::MAX).is_empty(),
        "the bystander hears nothing"
    );
}

/// The frame's own post reaches the scene: `TerrainFrame::parcel_buy_pass`
/// queues the inbound slot, the drain applies it, and the alert rides the
/// caller's feed — the whole chain from the post down, on a frame built over
/// a seeded parcel map. The push's one-slot shape is the sibling posts'; what
/// is new here is that a packet-shaped call arrives with no answer to wait
/// on, so the feed is the only place the result can land.
#[test]
fn the_frames_post_carries_the_call_to_the_scene_and_the_feed() {
    let estate = Uuid::from_u128(0x624_0011);
    let stranger = Uuid::from_u128(0x624_0012);
    let mut map = crate::parcels::test_parcel_cover(estate, 0);
    let local_id = map.at_metres(128.0, 128.0).unwrap().local_id;
    let mut seeded = map.by_local_id(local_id).cloned().unwrap();
    seeded.group_owned = true;
    seeded.flags |= crate::parcels::edit::flags::USE_PASS_LIST;
    seeded.pass_hours = 1.0;
    seeded.pass_price = 500;
    map = map.replaced(local_id, seeded).unwrap();
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let frame = TerrainFrame::with_object_settings(
        Some(Heightmap::from_cells(256, 256, vec![21.0; 256 * 256])),
        Some(map),
        Arc::default(),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .unwrap();
    let (_viewer_local_id, feed, _seeds) = attach(&frame, stranger);
    feed.take_avatar_packets(usize::MAX);
    frame.parcel_buy_pass(stranger, local_id).unwrap();
    wait_frames(&frame, 5);
    assert_eq!(
        feed.take_avatar_packets(usize::MAX),
        vec![AvatarPacket::AgentAlertModal(
            // The fixture's `group-owned-alert` row records this exact text;
            // the literal, not the module's constant, pins the spelling.
            "pass to group owned parcel not suported".to_owned(),
            false
        )],
        "the post reaches the scene and the alert rides the caller's feed"
    );
}
