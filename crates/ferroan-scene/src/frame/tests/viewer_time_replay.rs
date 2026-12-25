// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q569e's fixture replay (P5.80e): the 2.5 s viewer-time delivery, read off a
//! recording of the pinned C# module and run here against
//! [`crate::viewer_time`]'s arithmetic and [`crate::light_share`]'s caps word.
//!
//! `tools/viewer-time-oracle` set up seven regions at
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, froze each viewer's day length at
//! [`i32::MAX`] so the fraction the module computes is the fraction the case
//! named, walked seven viewers through every early return the pin has, and
//! recorded both the packet fields and the packet's own bytes. Nothing here
//! decodes an input to work out what the answer should be: every expectation is
//! a number the recording carries, and the only arithmetic this file does is the
//! pin's, run through the two functions under test.
//!
//! **What the recording cannot repeat.** `walk.json` carries two readings off a
//! clock — `framets_before` and `framets_after`, which come off the monotonic
//! clock `Util.GetTimeStamp()` reads (`Util.cs` 3678-3681), and `day_offset`,
//! which the rig solves against the wall clock so 1016's quotient lands on the
//! target fraction — and the packets' `usec_since_start`, which `SendViewerTime`
//! takes per call (3354). So there is no `digest.txt` beside this fixture: a
//! hash of the file would fail on the second run. `cargo xtask viewer-time
//! verify` is the reproducibility witness instead, comparing the projection that
//! drops exactly those fields, and the `wire` section keeps its bytes because it
//! pins `UsecSinceStart` to zero. What this file guards against instead is a
//! fixture that stopped being the one it claims to be:
//! [`the_recording_is_the_pinned_module_at_the_size_it_claims`] checks the
//! revision and every count below.
//!
//! **One leg of the walk is not reproduced, and it is measured.** 954-955 reads
//! `sp.Environment` before it asks the region for one. That field has four
//! writers in the tree, `MakeChildAgent` (`ScenePresence.cs` 1778) and
//! `osReplaceAgentEnvironment` (`OSSL_Api.cs` 6209, 6228, 6233), and three of
//! the four write `null`: the only one that can make the test pass is 6228, a
//! script call this port does not have, and `MakeChildAgent` is a region path
//! that only clears. Two of the seven rigs
//! freeze an environment onto a presence instead of onto a cell, so the pin
//! answers from the presence and the walk's `source` reads `presence`; those
//! legs are excluded from the arithmetic comparison and their size is pinned by
//! [`the_presence_s_own_environment_is_a_measured_gap_not_a_silent_one`].
//! [docs/found/Q569e.md](../../../../../docs/found/Q569e.md) records it.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::light_share::{VIEWER_ADV_ENV, ViewerCapsState, viewer_caps_word};
use crate::viewer_environment::TWO_PI;
use crate::viewer_time::{
    GATE_SECONDS, PI, SEC_PER_DAY, SEC_PER_YEAR, SUN_ANG_VELOCITY, SUN_DIRECTION,
    advanced_sun_phase, gate_clock, legacy_sun_phase, viewer_time_message,
};

use ferroan_protocol::msgs::SimulatorViewerTimeMessage;
use ferroan_protocol::{Msg, PacketFlags, build_packet};

const FIXTURE_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/viewer-time/walk.json"
));

const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The region the whole recording was taken in. A test region's own id is not
/// addressable from a packet, so the rig pins one.
const REGION_ID: &str = "11111111-1111-1111-1111-111111111111";

/// `ThrottleOutPacketType.Task` (`ThrottleOutPacketType.cs` 30-48), the category
/// `OutPacket(viewertime, ThrottleOutPacketType.Task)` (3364) passes and the one
/// `TestLLUDPServer.SendPacket` records beside the packet. Not a Ferroan
/// constant: the task outbox is chosen by the circuit's arm, which has no enum
/// to compare against.
const CATEGORY_TASK: i64 = 4;

/// `SendViewerTime`'s `GetPacket` (3352) answer's name, and the length `ToBytes`
/// gives it: 6 bytes of transport header, 4 for the `Low 150` message number and
/// 44 for the six `TimeInfo` fields (`message_template.msg` 3409-3414 — `U64`,
/// `U32`, `U32`, an `LLVector3`, an `F32` and an `LLVector3`).
const MESSAGE_TYPE: &str = "SimulatorViewerTimeMessage";
const PACKET_LENGTH: usize = 54;

/// `Low 150`'s wire form (`message_template.msg` 3406, `MsgId::Low`'s encoder at
/// `ferroan-protocol/src/lib.rs` 77-80): `FF FF` and a big-endian `u16`.
const MESSAGE_NUMBER: [u8; 4] = [0xFF, 0xFF, 0x00, 0x96];

/// The rig names, in the order the oracle set them up. Every test below reads at
/// least one of them by name, and a rig that stopped being recorded fails here
/// rather than as an empty comparison.
const RIG_NAMES: [&str; 7] = [
    "branches",
    "skips",
    "lookup-land",
    "lookup-region",
    "no-viewer-cache",
    "reset",
    "entry",
];

/// The vacuity guards. Every one of these is a count the fixture's own structure
/// fixes, so a parse that quietly yielded nothing, a rig that stopped being
/// walked or a step whose packets were dropped all fail here rather than passing
/// on an empty comparison.
const RIGS: usize = 7;
const STEPS: usize = 15;
const PACKETS: usize = 23;
const WIRE_ROWS: usize = 15;
const VIEWER_STEPS: usize = 58;
const DISTINCT_PHASES: usize = 11;

// ------------------------------------------------------------------ the fixture

fn fixture() -> Value {
    serde_json::from_str(FIXTURE_JSON)
        .unwrap_or_else(|error| panic!("fixtures/viewer-time/walk.json is not JSON: {error}"))
}

fn rig<'a>(fixture: &'a Value, name: &str) -> &'a Value {
    let rigs = fixture["rigs"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries no rigs"));
    rigs.iter()
        .find(|candidate| candidate["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture carries no rig {name}"))
}

fn step<'a>(fixture: &'a Value, rig_name: &str, name: &str) -> &'a Value {
    let steps = rig(fixture, rig_name)["steps"]
        .as_array()
        .unwrap_or_else(|| panic!("rig {rig_name} carries no steps"));
    steps
        .iter()
        .find(|candidate| candidate["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("rig {rig_name} carries no step {name}"))
}

/// A rig's viewer row, by the name the rig gave it.
fn spec_of<'a>(rig: &'a Value, name: &str) -> &'a Value {
    let viewers = rig["viewers"]
        .as_array()
        .unwrap_or_else(|| panic!("a rig carries no viewers"));
    viewers
        .iter()
        .find(|candidate| candidate["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the rig carries no viewer {name}"))
}

fn array<'a>(value: &'a Value, field: &str, where_: &str) -> Vec<&'a Value> {
    value[field]
        .as_array()
        .unwrap_or_else(|| panic!("{where_} carries no {field}"))
        .iter()
        .collect()
}

fn text<'a>(value: &'a Value, field: &str, where_: &str) -> &'a str {
    value[field]
        .as_str()
        .unwrap_or_else(|| panic!("{where_} carries no {field} string"))
}

fn flag(value: &Value, field: &str, where_: &str) -> bool {
    value[field]
        .as_bool()
        .unwrap_or_else(|| panic!("{where_} carries no {field} boolean"))
}

fn number(value: &Value, field: &str, where_: &str) -> f64 {
    value[field]
        .as_f64()
        .unwrap_or_else(|| panic!("{where_} carries no {field} number"))
}

fn integer(value: &Value, field: &str, where_: &str) -> i64 {
    value[field]
        .as_i64()
        .unwrap_or_else(|| panic!("{where_} carries no {field} integer"))
}

/// One viewer's leg of one step: the rig's viewer row and the step's per-viewer
/// row, joined on the name the rig gave it.
struct Leg<'a> {
    name: &'a str,
    /// Whether the walk reaches this presence. 950's three skips (`IsDeleted`,
    /// `IsInTransit`, `IsNPC`) and the child filter inside `ForEachRootScenePresence`
    /// (`SceneGraph.cs` 1454) are the four things that keep a presence out of the
    /// delegate at 948.
    walked: bool,
    /// Which of the pin's environment answers this leg took: the land channel
    /// (987-994), the region's own (1006-1010), a presence's own (954-955's left
    /// side) or the default preset, which is what `GetEnvironment` falls through
    /// to when neither has one.
    source: &'a str,
    /// The fraction 1016 answered for the environment 953-957 chose, read twice
    /// around the step by the oracle and required to agree.
    fraction: f32,
    /// 964's `(vflags & 0x8000) != 0`, on the word `client.GetViewerCaps()` (962)
    /// answers: the rig's handshake flags over the rig's viewer-cache setting,
    /// with no caps registration, which is all the rigs install.
    advanced: bool,
}

fn legs<'a>(fixture: &'a Value, rig_name: &str, step_name: &str) -> Vec<Leg<'a>> {
    let rig = rig(fixture, rig_name);
    let cache = flag(rig, "viewer_cache", rig_name);
    let where_ = format!("rig {rig_name} step {step_name}");
    let step = step(fixture, rig_name, step_name);
    array(step, "viewers", &where_)
        .into_iter()
        .map(|row| {
            let name = text(row, "viewer", &where_);
            let spec = spec_of(rig, name);
            let marked = |key: &str| flag(spec, key, &format!("rig {rig_name} viewer {name}"));
            let handshake = spec["handshake"]
                .as_u64()
                .unwrap_or_else(|| panic!("rig {rig_name} viewer {name}: handshake"))
                as u32;
            let source = text(row, "source", &where_);
            Leg {
                name,
                walked: !marked("deleted")
                    && !marked("in_transit")
                    && !marked("npc")
                    && !marked("child_agent"),
                source,
                fraction: number(row, "day_fraction_after", &where_) as f32,
                advanced: viewer_caps_word(handshake, cache, &ViewerCapsState::none())
                    & VIEWER_ADV_ENV
                    != 0,
            }
        })
        .collect()
}

/// The phase 964-982 computes for one leg: the advanced form's single multiply,
/// or the legacy form's remap, clamp and π.
fn phase(leg: &Leg) -> f32 {
    if leg.advanced {
        advanced_sun_phase(leg.fraction)
    } else {
        legacy_sun_phase(leg.fraction)
    }
}

/// The phases the pin put on the wire for one step, sorted. A packet carries no
/// agent id, so a step's packets are compared as a multiset and not by position:
/// the recording's own order is the order the walk reached them in, which is the
/// order `viewer_order` answers and not something a packet witness can show.
fn sent_bits(step: &Value) -> Vec<u32> {
    let mut bits: Vec<u32> = array(step, "sent", "a step")
        .into_iter()
        .map(|packet| {
            packet["sun_phase_bits"]
                .as_u64()
                .unwrap_or_else(|| panic!("a sent packet carries no sun_phase_bits"))
                as u32
        })
        .collect();
    bits.sort_unstable();
    bits
}

fn unhex(record: &str) -> Vec<u8> {
    assert!(
        record.len() % 2 == 0,
        "the recorded bytes {record} are not hex pairs"
    );
    record
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let two = std::str::from_utf8(pair).unwrap_or_else(|error| panic!("{error}"));
            u8::from_str_radix(two, 16)
                .unwrap_or_else(|error| panic!("the hex pair {two}: {error}"))
        })
        .collect()
}

/// The gate's answer for one step, derived and not read off a name: 934 compares
/// `now - m_framets` against 2.5, and the rig wrote `m_framets = now - delta`
/// before the step ran, so the comparison is `delta >= 2.5` — except on a step
/// that ran `RegionLoaded`, where 205 wrote 0 and the comparison is the clock's
/// own origin. `framets_before` and `framets_after` cannot witness this: they
/// straddle the write, so they differ on a closed gate too.
fn gate_opened(step: &Value) -> bool {
    match text(step, "raised", "a step") {
        "region-loaded" => true,
        "on-frame" => step["framets_delta"]
            .as_f64()
            .is_some_and(|delta| delta >= GATE_SECONDS),
        other => panic!("a step raised {other}, which is neither walk nor load nor entry"),
    }
}

/// Which of 948's filters kept a presence out of the walk, in the pin's order:
/// the delegate's own filter at `SceneGraph.cs` 1454 first and 950's three skips
/// after, because the delegate never runs the body for a presence it dropped.
fn skip_reason(spec: &Value, where_: &str) -> &'static str {
    if spec["deleted"].as_bool().unwrap_or(false) {
        "IsDeleted (950)"
    } else if spec["in_transit"].as_bool().unwrap_or(false) {
        "IsInTransit (950)"
    } else if spec["npc"].as_bool().unwrap_or(false) {
        "IsNPC (950)"
    } else if spec["child_agent"].as_bool().unwrap_or(false) {
        "ForEachRootScenePresence's child filter (SceneGraph.cs 1454)"
    } else {
        panic!("{where_} is marked unreachable but carries no flag");
    }
}

// ------------------------------------------------------------------- the tests

/// The fixture is the pin's, at the size it claims, with nothing thrown and
/// nothing logged. Every count in [`RIGS`] to [`DISTINCT_PHASES`] is measured
/// here so the comparisons below cannot pass on an empty set.
#[test]
fn the_recording_is_the_pinned_module_at_the_size_it_claims() {
    let fixture = fixture();
    assert_eq!(text(&fixture, "revision", "the fixture"), PIN, "the pin");
    assert_eq!(
        text(&fixture, "module", "the fixture"),
        "OpenSim.Region.CoreModules.World.LightShare.EnvironmentModule",
        "the fixture is not the environment module's"
    );
    assert_eq!(
        text(&fixture, "region_id", "the fixture"),
        REGION_ID,
        "the region"
    );
    assert_eq!(
        number(&fixture, "gate_seconds", "the fixture"),
        GATE_SECONDS,
        "the rig did not read 934's literal as the constant does"
    );
    assert_eq!(
        number(&fixture, "frozen_day_length", "the fixture"),
        i32::MAX as f64,
        "the day length the fraction was frozen at"
    );

    let rigs = array(&fixture, "rigs", "the fixture");
    assert_eq!(rigs.len(), RIGS, "the rig count");
    let names: Vec<&str> = rigs
        .iter()
        .map(|candidate| text(candidate, "name", "a rig"))
        .collect();
    assert_eq!(
        names, RIG_NAMES,
        "the rig names, in the order the oracle set them up"
    );

    let steps: Vec<&Value> = rigs
        .iter()
        .flat_map(|candidate| array(candidate, "steps", "a rig"))
        .collect();
    assert_eq!(steps.len(), STEPS, "the step count");

    let packets: Vec<&Value> = steps
        .iter()
        .flat_map(|candidate| array(candidate, "sent", "a step"))
        .collect();
    assert_eq!(packets.len(), PACKETS, "the packet count");

    let wire: Vec<&Value> = rigs
        .iter()
        .flat_map(|candidate| array(candidate, "wire", "a rig"))
        .collect();
    assert_eq!(wire.len(), WIRE_ROWS, "the wire row count");

    let viewer_steps: usize = steps
        .iter()
        .map(|candidate| array(candidate, "viewers", "a step").len())
        .sum();
    assert_eq!(viewer_steps, VIEWER_STEPS, "the viewer-step count");

    let mut phases: Vec<u32> = packets
        .iter()
        .map(|packet| packet["sun_phase_bits"].as_u64().expect("sun_phase_bits") as u32)
        .collect();
    phases.sort_unstable();
    phases.dedup();
    assert_eq!(
        phases.len(),
        DISTINCT_PHASES,
        "the distinct phases the walk reached"
    );

    for candidate in &steps {
        let where_ = format!("step {}", text(candidate, "name", "a step"));
        assert!(candidate["thrown"].is_null(), "{where_} threw");
        assert!(
            flag(candidate, "enabled", &where_),
            "{where_} ran with the module disabled"
        );
        assert!(
            array(candidate, "logs", &where_).is_empty(),
            "{where_} logged something the replay has to account for"
        );
        for row in array(candidate, "viewers", &where_) {
            let viewer = format!("{where_}, viewer {}", text(row, "viewer", &where_));
            assert!(
                flag(row, "frozen", &viewer),
                "{viewer}: the day length was not frozen"
            );
            assert_eq!(
                number(row, "day_fraction_before", &viewer),
                number(row, "day_fraction_after", &viewer),
                "{viewer}: the fraction moved across the step, so the packet it rode was \
                 computed from a fraction this file cannot name"
            );
        }
    }
}

/// The gate is the pin's and it is the only thing that decides whether a frame
/// delivers: 934's `now - m_framets < 2.5` against 935's return and 937's write.
/// The two steps either side of the boundary are 2.4 s and 2.6 s and both
/// answers are recorded, so the comparison is witnessed at the boundary and not
/// only derived from it.
#[test]
fn the_two_and_a_half_second_gate_opens_only_past_its_own_literal() {
    assert_eq!(GATE_SECONDS, 2.5, "934's literal");
    let fixture = fixture();
    for rig_name in RIG_NAMES {
        for candidate in array(rig(&fixture, rig_name), "steps", rig_name) {
            let where_ = format!("{rig_name}/{}", text(candidate, "name", "a step"));
            let sent = sent_bits(candidate);
            if text(candidate, "raised", &where_) == "parcel-entry" {
                assert!(
                    sent.is_empty(),
                    "{where_}: the parcel-entry handler queues an event and sends nothing, so \
                     a packet here would be the walk's"
                );
                continue;
            }
            assert_eq!(
                sent.is_empty(),
                !gate_opened(candidate),
                "{where_}: the gate's answer and the packets disagree"
            );
        }
    }

    // The boundary itself, read off the two steps that sit either side of it.
    let below = step(&fixture, "branches", "gate-below");
    assert_eq!(
        number(below, "framets_delta", "gate-below"),
        2.4,
        "just under"
    );
    assert!(
        sent_bits(below).is_empty(),
        "gate-below: 2.4 s is under 934's literal, so 935 returns and 937 never writes"
    );
    let above = step(&fixture, "branches", "gate-above");
    assert_eq!(
        number(above, "framets_delta", "gate-above"),
        2.6,
        "just over"
    );
    assert_eq!(
        sent_bits(above).len(),
        7,
        "gate-above: 2.6 s is past the gate, so all seven viewers are walked"
    );
    // A delta the rig never wrote leaves the clock where the last step put it.
    let again = step(&fixture, "branches", "gate-again");
    assert!(
        again["framets_delta"].is_null(),
        "gate-again wrote no delta"
    );
    assert!(sent_bits(again).is_empty(), "gate-again: nothing elapsed");
    // And 937's write is what the next frame reads: the two opening steps leave
    // `m_framets` at the frame they ran in, which is why `gate-again` is closed.
    assert_eq!(
        number(below, "framets_after", "gate-below"),
        number(above, "framets_before", "gate-above"),
        "a closed gate leaves the clock where 935 found it"
    );
    assert_ne!(
        number(
            step(&fixture, "branches", "gate-open"),
            "framets_after",
            "gate-open"
        ),
        number(below, "framets_before", "gate-below"),
        "an open gate writes 937's `now`"
    );
}

/// The walk's per-presence skips, on the rig built to exercise them: five
/// presences, four of them unreachable and one packet out. 943-944's
/// empty-region return did not fire, because all five are clients.
#[test]
fn the_walk_reaches_only_the_presence_that_is_root_live_and_not_an_npc() {
    let fixture = fixture();
    let rig = rig(&fixture, "skips");
    let where_ = "skips/gate-open";
    let step = step(&fixture, "skips", "gate-open");
    assert_eq!(
        integer(step, "clients", where_),
        5,
        "943 reads the client count"
    );
    assert_eq!(
        integer(rig, "presences", "the skips rig"),
        5,
        "the rig admitted five"
    );

    let legs = legs(&fixture, "skips", "gate-open");
    let walked: Vec<&Leg> = legs.iter().filter(|leg| leg.walked).collect();
    assert_eq!(
        walked.len(),
        1,
        "four of the five are skipped, so one leg survives 948"
    );
    assert_eq!(walked[0].name, "root", "the survivor is the plain presence");
    assert_eq!(
        walked[0].source, "default",
        "the survivor reads the preset, as the rig has no land objects"
    );

    let skipped: Vec<String> = legs
        .iter()
        .filter(|leg| !leg.walked)
        .map(|leg| {
            format!(
                "{}: {}",
                leg.name,
                skip_reason(spec_of(rig, leg.name), &format!("viewer {}", leg.name))
            )
        })
        .collect();
    assert_eq!(
        skipped,
        vec![
            "deleted: IsDeleted (950)",
            "in-transit: IsInTransit (950)",
            "npc: IsNPC (950)",
            "child: ForEachRootScenePresence's child filter (SceneGraph.cs 1454)",
        ],
        "the four presences the delegate at 948 never reaches, in the rig's order"
    );

    assert_eq!(
        sent_bits(step),
        vec![phase(walked[0]).to_bits()],
        "the one packet the rig recorded is the one survivor's phase"
    );
    assert_eq!(
        phase(walked[0]).to_bits(),
        1_079_057_082,
        "the phase 970-982 computes from the preset's 0.68"
    );
}

/// Every walked viewer of every step gets the phase its recorded fraction and
/// its recorded word predict, and every packet the step recorded is accounted
/// for. This is the whole arithmetic of 959-982 over all seven rigs: the four
/// remap branches, both forms, the three lookup sources and the caps masking.
#[test]
fn every_walked_viewer_gets_the_phase_its_fraction_and_word_predict() {
    let fixture = fixture();
    let mut compared = 0usize;
    let mut shut = 0usize;
    for rig in array(&fixture, "rigs", "the fixture") {
        let rig_name = text(rig, "name", "a rig");
        for candidate in array(rig, "steps", rig_name) {
            let step_name = text(candidate, "name", rig_name);
            let where_ = format!("{rig_name}/{step_name}");
            if text(candidate, "raised", &where_) == "parcel-entry" {
                continue;
            }
            let legs = legs(&fixture, rig_name, &step_name);
            let reached: Vec<&Leg> = legs.iter().filter(|leg| leg.walked).collect();
            let sent = sent_bits(candidate);
            if !gate_opened(candidate) {
                // 934-936: the gate was shut, the walk at 948 never ran and the
                // rig recorded nothing. The legs are read here anyway, so a
                // packet on a shut gate fails as an unexpected phase instead of
                // passing unexamined.
                assert!(
                    sent.is_empty(),
                    "{where_}: the gate was shut and the pin sent {} packets",
                    sent.len()
                );
                shut += 1;
                continue;
            }
            assert_eq!(
                sent.len(),
                reached.len(),
                "{where_}: {} walked legs and {} packets",
                reached.len(),
                sent.len()
            );
            let mut expected: Vec<u32> = reached.iter().map(|leg| phase(leg).to_bits()).collect();
            expected.sort_unstable();
            assert_eq!(
                expected, sent,
                "{where_}: the phases the arithmetic predicts and the phases the pin sent"
            );
            compared += sent.len();
        }
    }
    assert_eq!(
        shut, 5,
        "the five steps the gate refused: branches/gate-closed, gate-below and \
         gate-again and the reset rig's closed and after-reset"
    );
    assert_eq!(
        compared, PACKETS,
        "every recorded packet was compared against the arithmetic"
    );
}

/// The packet's own fields, on all 23 recordings: the six `TimeInfo` fields in
/// the template's order, the three legacy constants `SendViewerTime` writes as
/// literals, the two zero vectors both call sites pass, and the two header bits
/// 3362 and 3363 set by hand over a template that marks the packet `Trusted
/// Unencoded`. The Ferroan side is compared against the same rows through
/// [`viewer_time_message`], so the constants under test are the ones the code
/// sends and not only the ones the recording shows.
#[test]
fn the_packet_carries_the_six_fields_and_the_three_legacy_constants() {
    let built = viewer_time_message(0, 0.0);
    assert_eq!(built.time_info.sec_per_day, SEC_PER_DAY, "3359's literal");
    assert_eq!(built.time_info.sec_per_year, SEC_PER_YEAR, "3360's literal");
    assert_eq!(built.time_info.sun_direction, SUN_DIRECTION, "966 and 982");
    assert_eq!(built.time_info.sun_ang_velocity, SUN_ANG_VELOCITY, "3358");
    assert_eq!(SEC_PER_DAY, 14_400, "the four-hour SL day in seconds");
    assert_eq!(SEC_PER_YEAR, 158_400, "11 × the day");
    assert_eq!(
        (SUN_DIRECTION.x, SUN_DIRECTION.y, SUN_DIRECTION.z),
        (0.0, 0.0, 0.0),
        "the direction both call sites pass"
    );
    assert_eq!(
        (SUN_ANG_VELOCITY.x, SUN_ANG_VELOCITY.y, SUN_ANG_VELOCITY.z),
        (0.0, 0.0, 0.0),
        "3358's own zero"
    );

    let fixture = fixture();
    let mut seen = 0usize;
    for rig in array(&fixture, "rigs", "the fixture") {
        let rig_name = text(rig, "name", "a rig");
        for candidate in array(rig, "steps", rig_name) {
            let step_name = text(candidate, "name", rig_name);
            let where_ = format!("{rig_name}/{step_name}");
            for packet in array(candidate, "sent", &where_) {
                assert_eq!(
                    text(packet, "type", &where_),
                    MESSAGE_TYPE,
                    "{where_}: the class"
                );
                assert_eq!(
                    integer(packet, "category", &where_),
                    CATEGORY_TASK,
                    "{where_}: 3364"
                );
                assert_eq!(
                    packet["length"]
                        .as_u64()
                        .unwrap_or_else(|| panic!("{where_}: length")),
                    PACKET_LENGTH as u64,
                    "{where_}: ToBytes' length"
                );
                assert!(
                    !flag(packet, "reliable", &where_),
                    "{where_}: 3362 is false"
                );
                assert!(flag(packet, "zerocoded", &where_), "{where_}: 3363 is true");
                assert_eq!(
                    packet["sec_per_day"]
                        .as_u64()
                        .unwrap_or_else(|| panic!("{where_}")),
                    SEC_PER_DAY as u64,
                    "{where_}: the recorded day constant"
                );
                assert_eq!(
                    packet["sec_per_year"]
                        .as_u64()
                        .unwrap_or_else(|| panic!("{where_}")),
                    SEC_PER_YEAR as u64,
                    "{where_}: the recorded year constant"
                );
                for field in ["sun_direction", "sun_ang_velocity"] {
                    let vector = packet[field]
                        .as_array()
                        .unwrap_or_else(|| panic!("{where_}: {field}"));
                    assert_eq!(vector.len(), 3, "{where_}: {field} is an LLVector3");
                    for (axis, component) in vector.iter().enumerate() {
                        assert_eq!(
                            component.as_f64().unwrap_or_else(|| panic!("{where_}")),
                            0.0,
                            "{where_}: {field}[{axis}] is not zero"
                        );
                    }
                }
                seen += 1;
            }
        }
    }
    assert_eq!(seen, PACKETS, "every recorded packet was read");
}

/// The bytes. `ToBytes` is the pin's framing — a 6-byte transport header, the
/// `Low 150` number and the 44-byte body — and Ferroan's `build_packet` writes
/// the same header at the same offset, so the comparison starts at byte 6. The
/// one bit that differs is byte 0's `ZEROCODED`, and it differs for a reason the
/// recording states: 3363 sets it by hand over a template that marks the packet
/// `Unencoded`, and the circuit's arm makes the same override. `RELIABLE` is
/// clear in both, which is 3362 over the template's `Trusted`.
#[test]
fn the_bytes_the_pin_recorded_are_the_bytes_ferroan_builds() {
    let fixture = fixture();
    let mut id = Vec::new();
    SimulatorViewerTimeMessage::ID.encode(&mut id);
    assert_eq!(id, MESSAGE_NUMBER, "the template's `Low 150`");

    let mut rows = 0usize;
    for rig in array(&fixture, "rigs", "the fixture") {
        let rig_name = text(rig, "name", "a rig");
        for row in array(rig, "wire", rig_name) {
            let where_ = format!("{rig_name}/wire");
            let bits = row["sun_phase_bits"]
                .as_u64()
                .unwrap_or_else(|| panic!("{where_}: sun_phase_bits"))
                as u32;
            let recorded = unhex(text(row, "bytes_hex", &where_));
            assert_eq!(recorded.len(), PACKET_LENGTH, "{where_}: the packet length");
            assert_eq!(
                row["length"].as_u64().unwrap_or_else(|| panic!("{where_}")),
                PACKET_LENGTH as u64,
                "{where_}: the length the row claims"
            );
            assert_eq!(
                recorded[6..10],
                MESSAGE_NUMBER,
                "{where_}: the message number at byte 6"
            );
            assert_eq!(recorded[0] & PacketFlags::RELIABLE, 0, "{where_}: 3362");
            assert_ne!(
                recorded[0] & PacketFlags::ZEROCODED,
                0,
                "{where_}: 3363 sets Zerocoded"
            );

            let mut built = Vec::new();
            let acks = build_packet(
                &viewer_time_message(0, f32::from_bits(bits)),
                0,
                false,
                false,
                &[],
                &mut built,
            );
            assert_eq!(acks, 0, "{where_}: no acks were appended");
            assert_eq!(built.len(), recorded.len(), "{where_}: the datagram length");
            assert_eq!(
                built[6..],
                recorded[6..],
                "{where_}: the message number and the six TimeInfo fields"
            );
            assert_eq!(
                built[0] | PacketFlags::ZEROCODED,
                recorded[0],
                "{where_}: the header, which is the template's flags with 3363's bit added"
            );
            assert_eq!(
                built[0] & PacketFlags::ZEROCODED,
                0,
                "{where_}: the template marks 150 Unencoded, so Ferroan's own framing leaves \
                 the bit clear and the circuit's arm is what sets it"
            );
            rows += 1;
        }
    }
    assert_eq!(rows, WIRE_ROWS, "every wire row was rebuilt");

    // The two phase sets are the same set: every phase the walk reached has its
    // bytes recorded, and no bytes exist for a phase no walk reached.
    let mut walked: BTreeSet<u32> = BTreeSet::new();
    for rig in array(&fixture, "rigs", "the fixture") {
        for candidate in array(rig, "steps", "a rig") {
            walked.extend(sent_bits(candidate));
        }
    }
    let recorded: BTreeSet<u32> = array(&fixture, "rigs", "the fixture")
        .into_iter()
        .flat_map(|candidate| array(candidate, "wire", "a rig"))
        .map(|row| row["sun_phase_bits"].as_u64().expect("sun_phase_bits") as u32)
        .collect();
    assert_eq!(
        walked, recorded,
        "the phases the walk reached and the phases with recorded bytes"
    );
    assert_eq!(walked.len(), DISTINCT_PHASES, "the distinct phases");
}

/// The four branches of 970-977 and the advanced form, each witnessed by a
/// fraction that lands in it, and the `<=` at 970 witnessed at its own boundary.
/// The clamp at 979 cannot bite on any fraction 1013-1018 answers, so it is
/// transcribed and not exercised; what is exercised here is that every step of
/// the arithmetic is the pin's, in the pin's order and in single precision.
#[test]
fn all_four_remap_branches_and_the_advanced_form_are_witnessed() {
    let fixture = fixture();
    let cases: &[(f32, &str, u32)] = &[
        (0.1, "day_frac <= 0.25 (970-971)", 1_084_283_260),
        // 970's `<=` at its own boundary: 0.25 takes the first branch and not the
        // `>= 0.333333` one, so the four branches are not a partition of `[0, 1]`.
        (
            0.25,
            "day_frac <= 0.25 at the boundary (970)",
            1_085_271_520,
        ),
        (0.9, "day_frac > 0.75 (972-973)", 1_082_965_580),
        (0.5, "day_frac >= 0.333333 (974-975)", 1_070_141_403),
        (0.7, "day_frac >= 0.333333 (974-975)", 1_079_847_689),
        // 0.3 is over 0.25 and under 0.333333, so it reaches the fourth branch and
        // not the third: the two multiplies differ by 2.0 before the π.
        (
            0.3,
            "the rest, 3f * dayFrac + 1.0f (976-977)",
            1_086_259_780,
        ),
    ];
    let sent: BTreeSet<u32> = array(&fixture, "rigs", "the fixture")
        .into_iter()
        .flat_map(|candidate| array(candidate, "steps", "a rig"))
        .flat_map(|candidate| sent_bits(candidate))
        .collect();
    for (fraction, branch, bits) in cases {
        assert_eq!(
            legacy_sun_phase(*fraction).to_bits(),
            *bits,
            "{branch} at {fraction}: the phase 980 multiplies by π"
        );
        assert!(
            sent.contains(bits),
            "{branch} at {fraction} is not on the wire"
        );
    }

    // The advanced form: 966's single multiply by TWO_PI, with no remap and no
    // clamp, at the same fraction the third legacy branch takes.
    let advanced = advanced_sun_phase(0.5);
    assert_eq!(advanced.to_bits(), 1_078_530_011, "966 at the fraction 0.5");
    // 966 is `dayFrac * Utils.TWO_PI` and nothing else, so the phase is that
    // product exactly: `0.5 * TWO_PI` only changes the exponent of
    // `0x40c90fdb`, and lands on π's own bits.
    assert_eq!(
        advanced,
        0.5 * TWO_PI,
        "966's multiply, at the fraction 0.5"
    );
    assert_eq!(advanced, PI, "0.5 × TWO_PI is π exactly");
    assert_eq!(
        legacy_sun_phase(0.5),
        0.5 * PI,
        "980 multiplies by π and not by TWO_PI: the same fraction lands a turn apart"
    );
    assert_ne!(
        advanced.to_bits(),
        legacy_sun_phase(0.5).to_bits(),
        "the two forms are distinguishable at 0.5, so the recording's advanced \
         packet is the advanced branch's and not the legacy one's"
    );
    assert!(sent.contains(&advanced.to_bits()), "966 is on the wire");

    // And the viewer that took it: `branches`' `advanced` carries 0x8000 over a
    // viewer cache, so 964 is true and 966 answers.
    let rig = rig(&fixture, "branches");
    let spec = spec_of(rig, "advanced");
    assert_eq!(
        spec["handshake"].as_u64().expect("handshake"),
        VIEWER_ADV_ENV as u64,
        "the handshake bit 964 tests"
    );
    assert!(
        flag(rig, "viewer_cache", "the branches rig"),
        "13750 keeps the stored flags"
    );
    let gate_open = sent_bits(step(&fixture, "branches", "gate-open"));
    assert_eq!(
        gate_open
            .iter()
            .filter(|&&bits| bits == advanced.to_bits())
            .count(),
        1,
        "exactly one of the seven viewers took 966"
    );
}

/// The caps masking, on the rig built for it: `GetViewerCaps` with
/// `m_supportViewerCache` off starts the word at `(flags & 4) | 2` (13750-13753),
/// which drops 0x8000, so a viewer the handshake marked advanced is told the
/// legacy form. The same viewer with the cache on takes 966, so the two rigs
/// together witness that 964 is decided by the word and not by the handshake.
#[test]
fn the_viewer_cache_off_rig_masks_the_advanced_word_to_the_legacy_form() {
    let fixture = fixture();
    let rig = rig(&fixture, "no-viewer-cache");
    assert!(
        !flag(rig, "viewer_cache", "the rig"),
        "the server-wide setting is off"
    );
    let masked = spec_of(rig, "advanced-masked");
    assert_eq!(
        masked["handshake"].as_u64().expect("handshake"),
        VIEWER_ADV_ENV as u64,
        "the handshake still carries 0x8000"
    );

    let word = viewer_caps_word(VIEWER_ADV_ENV, false, &ViewerCapsState::none());
    assert_eq!(
        word, 2,
        "13750-13753's disable-probes arm: bit 1 dropped, bit 2 kept"
    );
    assert_eq!(
        word & VIEWER_ADV_ENV,
        0,
        "964's test is false, so 970 answers"
    );
    assert_eq!(
        viewer_caps_word(VIEWER_ADV_ENV, true, &ViewerCapsState::none()) & VIEWER_ADV_ENV,
        VIEWER_ADV_ENV,
        "13750's cache-on arm keeps the stored flags"
    );

    let where_ = "no-viewer-cache/gate-open";
    let step = step(&fixture, "no-viewer-cache", "gate-open");
    let sent = sent_bits(step);
    let leg = legs(&fixture, "no-viewer-cache", "gate-open")
        .into_iter()
        .find(|leg| leg.name == "advanced-masked")
        .unwrap_or_else(|| panic!("{where_}: the masked viewer is not a leg"));
    assert!(!leg.advanced, "the leg's word has no 0x8000");
    assert_eq!(
        leg.fraction, 0.5,
        "the fraction both forms would be computed from"
    );
    assert_eq!(
        legacy_sun_phase(leg.fraction).to_bits(),
        1_070_141_403,
        "the legacy phase the pin sent"
    );
    assert_ne!(
        advanced_sun_phase(leg.fraction).to_bits(),
        1_070_141_403,
        "the advanced phase it did not send"
    );
    assert!(
        sent.contains(&1_070_141_403),
        "the recorded packet is the legacy form's"
    );
    assert!(
        !sent.contains(&advanced_sun_phase(0.5).to_bits()),
        "no viewer on this rig took 966, so the advanced phase is not on the wire"
    );
}

/// The three environment answers 953-957 can reach, each on a rig built to reach
/// it, and each producing a different phase. The land channel (987-994) and the
/// region's own (1006-1010) are both recorded, and the default preset is what
/// `GetEnvironment` answers where neither has one.
#[test]
fn the_three_lookup_sources_each_answer_their_own_environment() {
    let fixture = fixture();

    // The land channel: two cells with different environments and one viewer on
    // the bare ground between them, so the answer is per position and not per
    // region.
    let land = rig(&fixture, "lookup-land");
    assert!(
        flag(land, "land_objects", "lookup-land"),
        "the rig places land objects"
    );
    assert!(
        !flag(land, "region_environment", "lookup-land"),
        "the region has no environment of its own here"
    );
    let land_legs = legs(&fixture, "lookup-land", "gate-open");
    let answers: Vec<(&str, f32)> = land_legs
        .iter()
        .map(|leg| (leg.source, leg.fraction))
        .collect();
    assert_eq!(
        answers,
        vec![("land", 0.42), ("default", 0.68), ("presence", 0.4)],
        "the three legs and the three answers 953-957 chose between"
    );
    // The three fractions are distinct as bit patterns, which is the stronger
    // statement `BTreeSet<f32>` could not make: `f32` is not `Ord`, and the
    // equality the lookup has to produce is bitwise anyway (970-982 is single
    // precision throughout).
    let distinct: BTreeSet<u32> = land_legs.iter().map(|leg| leg.fraction.to_bits()).collect();
    assert_eq!(
        distinct.len(),
        3,
        "the three legs answered three different fractions, so the lookup is per viewer \
         and not one answer for the region"
    );
    // `sent_bits` sorts, so this compares the three phases as a multiset and not
    // in the order the pin walked them. The recording's packet order is
    // `ForEachRootScenePresence`'s — the scene graph's entity order — and
    // Ferroan's `viewer_order` is its own, so that order is not a thing this port
    // reproduces and is not compared here. The order the rig recorded is still
    // witnessed above: `answers` is built in the order of the step's own viewer
    // rows, and a permutation of the three would fail it.
    assert_eq!(
        sent_bits(step(&fixture, "lookup-land", "gate-open")),
        vec![1_059_117_439, 1_062_279_866, 1_079_057_082],
        "the three phases 970-982 computes from them"
    );

    // The region's own: this rig turns the preset off and gives the region an
    // environment, so 987-994 and the preset both miss and 1006-1010 answers.
    let region = rig(&fixture, "lookup-region");
    assert!(
        flag(region, "region_environment", "lookup-region"),
        "the rig gives one"
    );
    assert!(
        !flag(region, "default_preset", "lookup-region"),
        "and turns the preset off, so the region's own is the only answer"
    );
    let region_leg = &legs(&fixture, "lookup-region", "gate-open")[0];
    assert_eq!(region_leg.source, "region", "1006-1010 answered");
    assert_eq!(
        phase(region_leg).to_bits(),
        1_073_918_134,
        "the phase the region's environment produces"
    );
    assert_eq!(
        sent_bits(step(&fixture, "lookup-region", "gate-open")),
        vec![1_073_918_134],
        "and it is the packet the pin sent"
    );

    // Neither has an environment: the default preset answers, which is what the
    // `skips` and `reset` rigs are built on.
    for rig_name in ["skips", "reset"] {
        let rig = rig(&fixture, rig_name);
        assert!(
            !flag(rig, "land_objects", rig_name),
            "{rig_name}: 987-994 misses"
        );
        assert!(
            !flag(rig, "region_environment", rig_name),
            "{rig_name}: 1006-1010 misses"
        );
        assert!(
            flag(rig, "default_preset", rig_name),
            "{rig_name}: the preset is left"
        );
    }
    assert!(
        legs(&fixture, "skips", "gate-open")
            .iter()
            .all(|leg| leg.source == "default"),
        "every leg of the skips rig read the preset"
    );
}

/// The one leg the port cannot reproduce, measured rather than assumed. 954-955
/// reads `sp.Environment` before the lookup. The field's four writers in the tree
/// are `MakeChildAgent` (`ScenePresence.cs` 1778) and `osReplaceAgentEnvironment`
/// (`OSSL_Api.cs` 6209, 6228, 6233), and three of the four write `null`, so the
/// walk here always takes the lookup: the only writer that can leave a value is a
/// script call this port does not have, and `MakeChildAgent` clears. Three viewer-steps in the recording took
/// the presence's own environment instead, and in each of those rigs the preset
/// answers a different fraction — so the pin's left branch really changed the
/// answer, and excluding those legs is not excluding legs that would have matched
/// anyway.
#[test]
fn the_presence_s_own_environment_is_a_measured_gap_not_a_silent_one() {
    let fixture = fixture();
    let mut found = 0usize;
    for rig in array(&fixture, "rigs", "the fixture") {
        let rig_name = text(rig, "name", "a rig");
        for candidate in array(rig, "steps", rig_name) {
            let step_name = text(candidate, "name", rig_name);
            let where_ = format!("{rig_name}/{step_name}");
            let legs = legs(&fixture, rig_name, &step_name);
            let own: Vec<&Leg> = legs.iter().filter(|leg| leg.source == "presence").collect();
            if own.is_empty() {
                continue;
            }
            found += own.len();
            let preset: Vec<f32> = legs
                .iter()
                .filter(|leg| leg.source == "default")
                .map(|leg| leg.fraction)
                .collect();
            assert!(
                !preset.is_empty(),
                "{where_}: a presence leg with no preset leg to compare it against, so the gap \
                 cannot be measured"
            );
            for leg in &own {
                assert!(
                    preset.iter().all(|fraction| *fraction != leg.fraction),
                    "{where_}: viewer {} read the presence's own environment but the preset \
                     answers the same fraction, so 954-955's left side would be \
                     indistinguishable from the lookup",
                    leg.name
                );
                assert!(
                    leg.walked,
                    "{where_}: viewer {} carries a presence environment and is not walked, so \
                     this case witnesses nothing about the walk",
                    leg.name
                );
            }
        }
    }
    assert_eq!(
        found, 3,
        "the three legs whose environment came off the presence: one in the \
         lookup-land rig's walk and two in the entry rig's steps, which send no \
         packet. docs/found/Q569e.md records that the port reads neither."
    );
}

/// The parcel-entry handler's gates, in the pin's order. 918's NPC half and 926's
/// `0x8000` half take three of the four viewers out whatever the estate settings
/// say, and 921 takes the fourth out when the override is off — so with the
/// override off the rig records no refresh at all, and with it on exactly one,
/// for the viewer that is not an NPC, does not carry a presence's own
/// environment and does not carry 0x8000. The handler sends no packet, so the
/// walk's gate is not involved and both steps record the same framets.
#[test]
fn the_parcel_entry_handler_queues_the_refresh_only_where_the_pin_queues_it() {
    let fixture = fixture();
    let rig = rig(&fixture, "entry");
    assert!(
        !flag(rig, "estate_override", "entry"),
        "the rig starts with 921 false"
    );

    let off = step(&fixture, "entry", "estate-off");
    let on = step(&fixture, "entry", "estate-on");
    for candidate in [off, on] {
        let where_ = format!("entry/{}", text(candidate, "name", "a step"));
        assert_eq!(
            text(candidate, "raised", &where_),
            "parcel-entry",
            "{where_}: the step raised the trigger and not the frame"
        );
        assert!(
            sent_bits(candidate).is_empty(),
            "{where_}: 916-929 queues an event and sends nothing"
        );
        assert_eq!(
            number(candidate, "framets_before", &where_),
            number(candidate, "framets_after", &where_),
            "{where_}: the gate's clock moved, which a parcel entry does not touch"
        );
    }
    assert!(
        array(rig, "wire", "entry").is_empty(),
        "the entry rig never walked, so it recorded no bytes"
    );

    assert!(
        !flag(off, "estate_override", "estate-off"),
        "921 reads false"
    );
    assert!(
        array(off, "refresh", "estate-off").is_empty(),
        "estate-off: 922 returns before 924, so no viewer is told anything"
    );
    assert!(
        flag(on, "estate_override", "estate-on"),
        "the step writes 921 true"
    );

    let legs = legs(&fixture, "entry", "estate-on");
    let standing: Vec<&str> = legs
        .iter()
        .filter(|leg| leg.walked && leg.source != "presence" && !leg.advanced)
        .map(|leg| leg.name)
        .collect();
    assert_eq!(
        standing,
        vec!["legacy"],
        "the one viewer 918, 921 and 926 all leave"
    );

    let refresh = array(on, "refresh", "estate-on");
    assert_eq!(refresh.len(), 1, "928 queues one event");
    let row = refresh[0];
    assert_eq!(
        integer(row, "interpolate", "the refresh row"),
        1,
        "928's first argument"
    );
    assert_eq!(
        text(row, "viewer", "the refresh row"),
        standing[0],
        "the event's viewer"
    );
    assert_eq!(
        text(row, "agent", "the refresh row"),
        text(spec_of(rig, standing[0]), "agent", "the rig"),
        "928 passes `client.AgentId`, the viewer's own"
    );

    // The three that were left out, and which gate took each.
    let excluded: Vec<(&str, bool, bool)> = legs
        .iter()
        .filter(|leg| leg.name != standing[0])
        .map(|leg| (leg.name, leg.walked, leg.advanced))
        .collect();
    assert_eq!(
        excluded,
        vec![
            ("advanced", true, true),
            ("npc", false, false),
            ("own", true, false)
        ],
        "926 takes the advanced viewer, 918's NPC half the NPC and 918's own \
         environment half the viewer carrying one"
    );
}

/// The two resets, and the one that is observable. `RegionLoaded` (205) and
/// `StoreOnRegion` (241) both write `m_framets = 0` and then call `UpdateEnvTime`
/// inline, so the pin fires on the spot: `now - 0` is the clock's own origin and
/// is far past 2.5. The rig records a step that ran `RegionLoaded` with no delta
/// written, in a window far too short for the gate to have opened on its own, and
/// the packet went out anyway — which is 205 and not 934. The step after it is
/// closed again, which is 937 having written `now`.
#[test]
fn a_region_load_resets_the_gate_and_fires_the_delivery_on_the_spot() {
    let fixture = fixture();
    let loaded = step(&fixture, "reset", "reset-on-load");
    assert_eq!(
        text(loaded, "raised", "reset-on-load"),
        "region-loaded",
        "the step ran RegionLoaded and not the frame"
    );
    assert!(
        loaded["framets_delta"].is_null(),
        "reset-on-load wrote no delta, so the gate's input is whatever 205 left"
    );
    let window = number(loaded, "framets_after", "reset-on-load")
        - number(loaded, "framets_before", "reset-on-load");
    assert!(
        window < GATE_SECONDS,
        "reset-on-load: the whole step took {window} s, under 934's literal, so 934 alone \
         could not have opened the gate"
    );
    assert_eq!(
        sent_bits(loaded),
        vec![1_079_057_082],
        "reset-on-load: 205's write of 0 made `now - m_framets` the clock's origin"
    );

    let after = step(&fixture, "reset", "after-reset");
    assert!(
        after["framets_delta"].is_null(),
        "after-reset wrote no delta"
    );
    assert!(
        sent_bits(after).is_empty(),
        "after-reset: 937 wrote `now` during the load, so the next frame is under the gate"
    );

    // The other reset's shape: 241 writes the same zero, and the rig's first step
    // is a 100 s delta that stands in for the uptime the write would leave.
    let preset = step(&fixture, "reset", "preset");
    assert_eq!(
        number(preset, "framets_delta", "reset/preset"),
        100.0,
        "the delta that stands in for the uptime a reset leaves behind"
    );
    assert_eq!(sent_bits(preset), vec![1_079_057_082], "the delivery fires");
    let closed = step(&fixture, "reset", "closed");
    assert_eq!(number(closed, "framets_delta", "reset/closed"), 0.0);
    assert!(sent_bits(closed).is_empty(), "reset/closed: 935 returns");

    // And the clock the whole substitution needs: `gate_clock` reads the epoch and
    // not the process's uptime, so `now - 0` is about 1.8 × 10⁹ and the reset's
    // arithmetic fires on the spot on any host. A clock that started at the
    // process would turn both resets into "fire 2.5 s from now".
    let now = gate_clock();
    assert!(
        now > 1_000_000_000.0,
        "gate_clock read {now}, which is not an epoch reading"
    );
    assert!(
        now - 0.0 >= GATE_SECONDS,
        "a reset's `now - 0` is past 934's literal"
    );
}
