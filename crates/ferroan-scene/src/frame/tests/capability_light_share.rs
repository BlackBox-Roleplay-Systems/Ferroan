// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569d's refresh walks (P5.80d): `WindlightRefresh` (EnvironmentModule.cs
//! 259-288) and `WindlightRefreshForced` (290-316) against the scene, and the
//! frame door that carries the spec. The three branches on the caps word are
//! read where they land: the `0x4000` one on the event sink the region's
//! queue sits behind, the else one on the `GenericMessage` the viewer's feed
//! holds — `Windlight` with the 249-byte block and `WindlightReset` with
//! none, the two observables the row's closing list names — and the `0x8000`
//! one on the report's `estate_pending`, the `HandleRegionInfoRequest` the row
//! records as pending under P5.13b and does not call.
//!
//! The caps registration and the event sink arrive as the spec's closures
//! because the scene crate does not depend on `ferroan-client`: the region's
//! push (Q569d's seam) closes over the caps registry and the viewer's own
//! queue, and what these tests read is the walk's side of that contract —
//! which viewer reached which branch, with what argument, and what the walk
//! skipped. The word itself is unit-tested in `crate::light_share`, the entry
//! the sink carries in `ferroan_client`'s queue tests, and the packet's wire
//! shape in the circuit's.

use super::*;
use crate::light_share::{
    RefreshReport, RefreshSpec, RegionLightShareData, ViewerCapsBits, ViewerCapsState,
    light_share_block,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const WL_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0001);
const ADV_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0002);
const LEGACY_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0003);
const CHILD_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0004);
const CLOSED_AGENT: Uuid = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0005);

/// What the recording event sink was asked to carry, in call order.
type EventSeen = Arc<Mutex<Vec<(Uuid, i32)>>>;

/// What the recording land sender was asked to carry, in call order.
type LandSeen = Arc<Mutex<Vec<(Uuid, Vec<u8>)>>>;

/// The `0x4000` registration: `CapsFlags.WLEnv`, the bit the
/// `EnvironmentSettings` seed name sets.
fn wl_caps() -> ViewerCapsState {
    ViewerCapsState {
        caps: Some(ViewerCapsBits {
            wl_env: true,
            ..ViewerCapsBits::default()
        }),
        sent_tpbr: false,
    }
}

/// The `0x8000` registration: `CapsFlags.AdvEnv`, the bit the
/// `ExtEnvironment` seed name sets.
fn adv_caps() -> ViewerCapsState {
    ViewerCapsState {
        caps: Some(ViewerCapsBits {
            adv_env: true,
            ..ViewerCapsBits::default()
        }),
        sent_tpbr: false,
    }
}

/// The light-share parameter list: `MakeLightShareData`'s one 249-byte block
/// of the default word.
fn block() -> Option<Vec<Vec<u8>>> {
    Some(vec![
        light_share_block(&RegionLightShareData::default()).to_vec(),
    ])
}

/// The sink that records every ask and answers the enqueue the queue would
/// take; `accept` false answers the refusal the report counts.
fn recording_sink(seen: EventSeen, accept: bool) -> Arc<dyn Fn(Uuid, i32) -> bool + Send + Sync> {
    Arc::new(move |agent, interpolate| {
        seen.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((agent, interpolate));
        accept
    })
}

/// A spec for one walk: the caps map answers from `caps`, the sink records
/// into `seen`.
fn spec(
    caps: impl Fn(Uuid) -> ViewerCapsState + Send + Sync + 'static,
    seen: EventSeen,
    accept: bool,
    forced: Option<Uuid>,
    interpolate: i32,
    for_region: bool,
    light_share: Option<Vec<Vec<u8>>>,
) -> RefreshSpec {
    RefreshSpec {
        forced,
        interpolate,
        for_region,
        caps: Arc::new(caps),
        event_sink: recording_sink(seen, accept),
        light_share,
    }
}

/// Seat a root presence at the region's middle and open its circuit, the way
/// the walk's doors reach one: a presence the delegate runs for and a client
/// that is active.
fn seated(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    arrive_in(scene, agent, [128.0, 128.0, 25.0]);
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    feed
}

/// The `GenericMessage` packets a feed holds, in queue order.
fn generic_messages(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::GenericMessage> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::GenericMessage(message) => Some(*message),
            _ => None,
        })
        .collect()
}

/// The walk's three branches (274-286): `0x4000` to the sink, the else to the
/// block on the feed, `0x8000` to the pending estate call with nothing on any
/// wire. The WLEnv viewer's packet feed stays empty — the event rides the
/// queue, not the feed — and the AdvEnv viewer's does too.
#[test]
fn the_walk_reaches_the_three_branches() {
    let mut scene = bare_scene();
    let wl_feed = seated(&mut scene, WL_AGENT);
    let legacy_feed = seated(&mut scene, LEGACY_AGENT);
    let adv_feed = seated(&mut scene, ADV_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |agent| match agent {
            WL_AGENT => wl_caps(),
            ADV_AGENT => adv_caps(),
            _ => ViewerCapsState::none(),
        },
        Arc::clone(&seen),
        true,
        None,
        1,
        true,
        block(),
    );
    let report = scene.windlight_refresh(&spec);
    assert_eq!(
        report,
        RefreshReport {
            walked: 3,
            events: 1,
            events_refused: 0,
            light_share: 1,
            light_share_reset: 0,
            estate_pending: 1,
            land_updates: 0,
        }
    );
    // The sink was asked to carry the event for the WLEnv viewer at the
    // walk's own interpolate.
    assert_eq!(
        *seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        vec![(WL_AGENT, 1)]
    );
    // The legacy branch: the block rides as the pin's `Windlight` message —
    // the method field under the terminating NUL the pin's own writer
    // appends (`LLClientView.cs` 1351 through `Util.cs` 3063-3067, which
    // counts the 0 in the length it returns, so a length of 10), one
    // 249-byte parameter that gains no NUL of its own (1374-1399), the ids
    // the circuit stamps left nil, and the invoice the pin's `UUID.Random()`
    // answers.
    let messages = generic_messages(&legacy_feed);
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message.method_data.method, b"Windlight\0".to_vec());
    assert_eq!(message.param_list.len(), 1);
    assert_eq!(message.param_list[0].parameter.len(), 249);
    assert_ne!(message.method_data.invoice, Uuid::nil());
    assert_eq!(
        message.agent_data,
        Default::default(),
        "the agent and session ids are the circuit's to stamp"
    );
    assert_eq!(message.omitted_trailing_blocks, 0);
    // The other two branches leave their feeds empty.
    assert!(wl_feed.take_avatar_packets(usize::MAX).is_empty());
    assert!(adv_feed.take_avatar_packets(usize::MAX).is_empty());
}

/// `WindlightReset` for the null environment (908-914): the walk's `None`
/// block answers the empty-list send, and the report counts it as the reset
/// observable beside the `Windlight` one.
#[test]
fn the_legacy_branch_answers_windlight_reset_for_a_null_environment() {
    let mut scene = bare_scene();
    let feed = seated(&mut scene, LEGACY_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |_| ViewerCapsState::none(),
        Arc::clone(&seen),
        true,
        None,
        0,
        true,
        None,
    );
    let report = scene.windlight_refresh(&spec);
    assert_eq!(report.walked, 1);
    assert_eq!(report.light_share, 1);
    assert_eq!(report.light_share_reset, 1);
    assert_eq!(report.events, 0);
    let messages = generic_messages(&feed);
    assert_eq!(messages.len(), 1);
    // The reset arm's method carries its own NUL under a length of 15
    // (`Util.cs` 3063-3067), and the empty list leaves 1359-1365 writing a
    // single zero where the parameter count goes.
    assert_eq!(messages[0].method_data.method, b"WindlightReset\0".to_vec());
    assert!(
        messages[0].param_list.is_empty(),
        "the reset send carries no parameter"
    );
}

/// The walk's `0x8000` branch reaches the estate call only for the region
/// (274-277): `forRegion` false leaves the AdvEnv viewer nothing, and the
/// other two branches still run.
#[test]
fn the_advenv_walk_branch_needs_for_region() {
    let mut scene = bare_scene();
    seated(&mut scene, ADV_AGENT);
    let legacy_feed = seated(&mut scene, LEGACY_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |agent| {
            if agent == ADV_AGENT {
                adv_caps()
            } else {
                ViewerCapsState::none()
            }
        },
        Arc::clone(&seen),
        true,
        None,
        0,
        false,
        block(),
    );
    let report = scene.windlight_refresh(&spec);
    assert_eq!(report.walked, 2);
    assert_eq!(report.estate_pending, 0);
    assert_eq!(report.light_share, 1);
    assert_eq!(report.events, 0);
    assert!(!generic_messages(&legacy_feed).is_empty());
}

/// The walk's skips, structurally: a closed circuit is the delegate's
/// `!client.IsActive` (269-270), a child presence is
/// `ForEachRootScenePresence`'s own filter (SceneGraph.cs 1449-1466), and a
/// presence with no viewer has no client for the pin to throw on and none for
/// the walk to reach. None is walked, none is served.
#[test]
fn the_walk_skips_closed_child_and_viewerless_presences() {
    let mut scene = bare_scene();
    // A closed circuit.
    open_viewer_flags(&mut scene, CLOSED_AGENT, false, 1 << 7);
    arrive_in(&mut scene, CLOSED_AGENT, [128.0, 128.0, 25.0]);
    // A child agent: the seat is a root's, the body a child's.
    arrive_in(&mut scene, CHILD_AGENT, [128.0, 128.0, 25.0]);
    scene
        .presences
        .get_mut(&CHILD_AGENT)
        .unwrap()
        .body
        .set_child(true);
    open_viewer_flags(&mut scene, CHILD_AGENT, true, 1 << 7);
    // A presence with no viewer at all.
    let viewerless = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0006);
    arrive_in(&mut scene, viewerless, [128.0, 128.0, 25.0]);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |_| ViewerCapsState::none(),
        Arc::clone(&seen),
        true,
        None,
        0,
        true,
        block(),
    );
    let report = scene.windlight_refresh(&spec);
    assert_eq!(report.walked, 0, "nothing the pin skips is walked");
    assert_eq!(report.light_share, 0);
    assert!(
        seen.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_empty()
    );
}

/// The forced form (290-316): one presence, the `0x8000` branch's land update
/// first (301-306) when the parcel at its position carries an environment,
/// then the estate call — unconditional here, the walk's `forRegion` gate
/// (274-277) having no counterpart in this form. The land update is the
/// parcel's sequence-zero element on the parcel door, and the guard is the
/// cell's parse: the pin's `LandData.Environment` is null for a cell its load
/// could not parse, and so is the per-lookup `None` here.
#[tokio::test]
async fn the_forced_form_sends_the_land_update_and_counts_the_estate_call() {
    let parcels = loaded_region_parcels().await;
    let local_id = parcels.at_metres(128.0, 128.0).unwrap().local_id;
    let agent = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0007);

    // The three cells the guard reads: one it parses, the fixture's null and
    // one it cannot.
    let with_environment = {
        let mut parcel = parcels.by_local_id(local_id).cloned().unwrap();
        parcel.environment = Some("{}".to_owned());
        Arc::new(parcels.replaced(local_id, parcel).unwrap())
    };
    let broken = {
        let mut parcel = parcels.by_local_id(local_id).cloned().unwrap();
        parcel.environment = Some("not llsd at all".to_owned());
        Arc::new(parcels.replaced(local_id, parcel).unwrap())
    };

    for (name, map, want_update) in [
        ("parsed cell", with_environment, true),
        ("null cell", Arc::clone(&parcels), false),
        ("unparseable cell", broken, false),
    ] {
        let mut scene = scene_with(&map);
        let sent: LandSeen = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&sent);
        scene.parcel_out = Some(Arc::new(move |owner, element| {
            recording
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((owner, element.to_vec()));
        }));
        seated(&mut scene, agent);
        let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
        let spec = spec(
            |_| adv_caps(),
            Arc::clone(&seen),
            true,
            Some(agent),
            0,
            true,
            block(),
        );
        let report = scene.windlight_refresh(&spec);
        assert_eq!(report.walked, 1, "{name}");
        assert_eq!(report.land_updates, usize::from(want_update), "{name}");
        assert_eq!(report.estate_pending, 1, "{name}: the forced form always");
        assert_eq!(report.events, 0, "{name}");
        assert_eq!(report.light_share, 0, "{name}");
        let sent = sent.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(sent.len(), if want_update { 1 } else { 0 }, "{name}");
        if want_update {
            assert_eq!(sent[0].0, agent, "{name}");
            assert!(!sent[0].1.is_empty(), "{name}: the parcel element");
        }
    }
}

/// A refused enqueue counts and the walk runs on (286's caller ignores the
/// refusal): the sink's `false` answers the queue-closed and full cases the
/// region's closure sees, and the next viewer's branch still runs. The
/// interpolate reaches the sink raw — the entry's `> 0 ? 1 : 0` fold is the
/// builder's, not the walk's.
#[test]
fn a_refused_enqueue_counts_and_the_walk_runs_on() {
    let mut scene = bare_scene();
    seated(&mut scene, WL_AGENT);
    let legacy_feed = seated(&mut scene, LEGACY_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |agent| {
            if agent == WL_AGENT {
                wl_caps()
            } else {
                ViewerCapsState::none()
            }
        },
        Arc::clone(&seen),
        false,
        None,
        -3,
        true,
        block(),
    );
    let report = scene.windlight_refresh(&spec);
    assert_eq!(report.events, 0);
    assert_eq!(report.events_refused, 1);
    assert_eq!(report.light_share, 1);
    assert_eq!(
        *seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        vec![(WL_AGENT, -3)]
    );
    assert!(!generic_messages(&legacy_feed).is_empty());
}

/// The frame door: `TerrainFrame::windlight_refresh` posts the spec and the
/// frame thread answers the walk's report, the way the region's push awaits
/// it after the environment store. The viewer here is seated and logged in
/// through the frame's own doors, so the walk runs against the live scene.
#[test]
fn the_frame_door_carries_the_spec_and_answers_the_report() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = frame.new_feed();
    let agent = Uuid::from_u128(0x569d_0000_0000_4000_8000_0000_0000_0008);
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    frame.handshake_reply(agent, 0x7).unwrap();
    login(&frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(&frame, agent);
    wait_frames(&frame, 2);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let spec = spec(
        |_| wl_caps(),
        Arc::clone(&seen),
        true,
        None,
        2,
        true,
        block(),
    );
    // The login flow's own packets leave the feed; what the walk must not
    // add is a generic message — the WLEnv branch rides the queue.
    feed.take_avatar_packets(usize::MAX);
    let report = frame
        .windlight_refresh(spec)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(report.walked, 1);
    assert_eq!(report.events, 1);
    assert_eq!(
        *seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        vec![(agent, 2)]
    );
    assert!(generic_messages(&feed).is_empty());
}

/// The oracle's `Convert.ToHexString` read back to bytes, for the one field
/// the recording carries as hex.
fn hex_bytes(hex: &str) -> Vec<u8> {
    assert!(
        hex.len().is_multiple_of(2),
        "the recorded field is whole bytes"
    );
    (0..hex.len() / 2)
        .map(|index| {
            u8::from_str_radix(&hex[2 * index..2 * index + 2], 16)
                .unwrap_or_else(|error| panic!("the recorded field is hex: {error}"))
        })
        .collect()
}

/// One arm's port field against the bytes the pin's writer recorded: the
/// length byte the pin stores at `LLClientView.cs` 1352 is the length of the
/// field the port builds, and the bytes after it are the method under its
/// terminator.
fn compare_recorded_field(name: &str, ported: &[u8], recorded: &BTreeMap<String, Vec<u8>>) {
    let field = recorded
        .get(name)
        .unwrap_or_else(|| panic!("the fixture recorded no {name} send"));
    assert_eq!(
        field[0] as usize,
        ported.len(),
        "{name}: the wire's length byte is the field's own length"
    );
    assert_eq!(
        &field[1..],
        ported,
        "{name}: the field is not the bytes the pin's writer recorded"
    );
}

/// The method field against the bytes the pin's own writer recorded, for both
/// arms of `SendLightShare` (908-914).
///
/// `SendGenericMessage` (`LLClientView.cs` 1335-1408) writes the method with
/// `Util.osUTF8Getbytes(method, data, pos + 1, 255, true)` at 1351 and stores
/// the length that call returns at 1352, and that writer's `NullTerm` arm
/// (`Util.cs` 3063-3067) appends a 0 when the last byte is not already 0 and
/// counts it in the length it returns — so the wire carries `Windlight\0`
/// under a 10 and `WindlightReset\0` under a 15. The oracle now records what
/// that pinned call produces for every send probe; the recording's text half
/// carries the method *name* only, which is why the first port's bare word
/// matched it. This is the case that does not, and it runs the real walk and
/// reads the real packet rather than the builder's input, because the defect
/// was in what the builder handed the packet and not in the name it chose.
///
/// It reads the environment-module fixture and lives in this file because the
/// replay in `crate::environment_module` compares the module's block and word
/// and never builds the packet: this file is where the row's `GenericMessage`
/// is produced.
#[test]
fn the_method_field_is_the_bytes_the_pins_writer_recorded() {
    const FIXTURE: &str = include_str!("../../../../../fixtures/environment-module/module.json");
    let fixture: serde_json::Value =
        serde_json::from_str(FIXTURE).expect("the committed fixture parses");

    // Every recorded send, by the arm's name. The field is the length byte
    // 1352 stores followed by that many bytes, the last of them the NUL.
    let mut recorded: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut sends = 0;
    for case in fixture["cases"].as_array().expect("the fixture's cases") {
        let Some(specs) = case["spec"]["light_share"].as_array() else {
            continue;
        };
        let Some(seen) = case["observed"]["light_share"].as_array() else {
            continue;
        };
        assert_eq!(
            specs.len(),
            seen.len(),
            "the spec and the observation run in step"
        );
        for (index, probe) in specs.iter().enumerate() {
            let kind = probe["kind"].as_str().expect("the probe's kind");
            if !matches!(kind, "send" | "send-null" | "send-empty") {
                continue;
            }
            let hex = seen[index]["method_field_hex"]
                .as_str()
                .unwrap_or_else(|| panic!("{kind} recorded no wire method field"));
            let field = hex_bytes(hex);
            assert_eq!(
                field[0] as usize + 1,
                field.len(),
                "{kind}: the length byte counts the field it prefixes"
            );
            assert_eq!(
                *field.last().expect("the field is not empty"),
                0,
                "{kind}: the writer terminated the method"
            );
            let name = String::from_utf8(field[1..field.len() - 1].to_vec())
                .expect("the recorded method is text");
            match recorded.get(&name) {
                Some(previous) => assert_eq!(
                    *previous, field,
                    "{name}: every recorded send carries one field"
                ),
                None => {
                    recorded.insert(name, field);
                }
            }
            sends += 1;
        }
    }
    assert!(sends > 0, "the fixture recorded no send to compare");
    assert_eq!(
        recorded.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["Windlight", "WindlightReset"],
        "the two arms 908-914 answers"
    );

    // The reset arm: the walk's null block, through the frame's own door.
    let mut scene = bare_scene();
    let feed = seated(&mut scene, LEGACY_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let report = scene.windlight_refresh(&spec(
        |_| ViewerCapsState::none(),
        Arc::clone(&seen),
        true,
        None,
        0,
        true,
        None,
    ));
    assert_eq!(report.light_share_reset, 1);
    let messages = generic_messages(&feed);
    assert_eq!(messages.len(), 1);
    compare_recorded_field("WindlightReset", &messages[0].method_data.method, &recorded);

    // The block arm: the same viewer with the block the store would carry.
    let mut scene = bare_scene();
    let feed = seated(&mut scene, LEGACY_AGENT);
    let seen: EventSeen = Arc::new(Mutex::new(Vec::new()));
    let report = scene.windlight_refresh(&spec(
        |_| ViewerCapsState::none(),
        Arc::clone(&seen),
        true,
        None,
        0,
        true,
        block(),
    ));
    assert_eq!(report.light_share, 1);
    let messages = generic_messages(&feed);
    assert_eq!(messages.len(), 1);
    compare_recorded_field("Windlight", &messages[0].method_data.method, &recorded);
}
