// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The frame health recording replayed (Q805).
//!
//! `fixtures/region-health/health.json` is recorded from the pinned `Scene` by
//! [tools/region-health-oracle](../../../tools/region-health-oracle/README.md),
//! which allocates the object without running its constructor and sets the five
//! fields `Scene.GetHealth` reads — `m_firstHeartbeat`, `m_lastFrameTick`,
//! `m_lastIncoming`, `m_lastOutgoing` and `m_LastLogin` (`Scene.cs` 407, 445,
//! 447, 448, 504 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) — by
//! reflection. That tool's README says what the grid covers, what it cannot, and
//! why no case has a frame age past 4500 ms.
//!
//! This test puts the same five stamps through `FrameHealth::read_at` at the
//! same instant the pin subtracted from, and compares the three values `GetHealth`
//! answers — the health, the flags and the message — per case and not as a
//! total, naming the case in every assertion. A port that moved a window,
//! compared with `<=` where the pin compares with `<`, applied the login bonus
//! without the `flags != 7` gate at 6104–6105, dropped the startup branch at
//! 6064–6070, or kept a signed difference where the pin's
//! `EnvironmentTickCountSubtract` (`Util.cs` 3635–3639) turns a negative one into
//! a large positive one, fails a named case here rather than a count.
//!
//! What the recording does **not** hold, and why, is in
//! [docs/found/Q805.md](../../../docs/found/Q805.md): the stamping *cadence*
//! (the pin re-stamps the two packet directions on every loop iteration of
//! `LLUDPServer`, Ferroan per datagram), `CheckHeartbeat`'s restart, which is
//! inert at this pin, and the pin's two clock scalings for the four stamps.
//! The arithmetic compared here is the arithmetic `GetHealth` performs on the
//! stamps it is given.

use ferroan_scene::{FrameHealth, HealthStamps};

const FIXTURE: &str = include_str!("../../../fixtures/region-health/health.json");

/// The revision the recording was made at. A fixture regenerated against another
/// one cannot be replayed as this file's, so the check is on the bytes the tool
/// wrote and not on a name.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The source the recording names, so a reader of a failure knows which method
/// moved.
const SOURCE: &str = "Source/OpenSim.Region.Framework/Scenes/Scene.cs";

#[test]
fn every_recorded_readout_matches() {
    let document: serde_json::Value = serde_json::from_str(FIXTURE).expect("the recording");
    assert_eq!(document["pin"].as_str(), Some(PIN), "the recording's pin");
    assert_eq!(
        document["source"].as_str(),
        Some(SOURCE),
        "the recording's source"
    );
    assert_eq!(document["method"].as_str(), Some("Scene.GetHealth"));
    assert_eq!(document["lines"].as_str(), Some("6038-6115"));

    let cases = document["cases"].as_array().expect("the cases");
    assert!(!cases.is_empty(), "the recording holds no cases");
    let mut names: Vec<&str> = Vec::new();
    for case in cases {
        let name = case["name"].as_str().expect("a case name");
        assert!(!names.contains(&name), "the recording names {name} twice");
        names.push(name);
        compare(case, name);
    }
    // The three faces of every window, the startup branch and the flag
    // combinations are what tell the branches apart; a recording that lost any
    // of them would still pass the loop above.
    for wanted in [
        "first_heartbeat",
        "both_packet_stamps_unwritten",
        "frame_inside_its_window",
        "frame_at_its_window",
        "frame_past_its_window",
        "incoming_at_its_window",
        "outgoing_at_its_window",
        "login_at_its_window",
        "login_past_its_window",
        "a_future_login_reads_stale",
        "nothing_fresh",
    ] {
        assert!(names.contains(&wanted), "the recording lost {wanted}");
    }
}

/// One recorded case: the stamps the tool set, the instant it subtracted from,
/// and the three values the pin answered.
fn compare(case: &serde_json::Value, name: &str) {
    let tick = case["tick_ms"].as_i64().expect("tick_ms");
    assert!(
        tick >= 300_000,
        "{name}: the tick was recorded at {tick} ms"
    );
    let stamps = HealthStamps {
        first_heartbeat: case["first_heartbeat"].as_bool().expect("first_heartbeat"),
        last_frame_tick: stamp(tick, case, "frame_age_ms", None),
        last_incoming: stamp(tick, case, "incoming_age_ms", Some("incoming_unwritten")),
        last_outgoing: stamp(tick, case, "outgoing_age_ms", Some("outgoing_unwritten")),
        last_login: stamp(tick, case, "login_age_ms", Some("login_unwritten")),
    };
    let health = FrameHealth::new();
    health.set_stamps(stamps);
    let readout = health.read_at(u64::try_from(tick).expect("a positive tick"));

    assert_eq!(
        i64::from(readout.health),
        case["health"].as_i64().expect("health"),
        "{name}: the health"
    );
    assert_eq!(
        i64::from(readout.flags),
        case["flags"].as_i64().expect("flags"),
        "{name}: the flags"
    );
    assert_eq!(
        readout.message,
        case["message"].as_str().expect("message"),
        "{name}: the message"
    );
}

/// The stamp that makes `read_at(tick)` see `age`: a written stamp is the tick
/// less the age, and an unwritten one is 0, which reads as an age of the whole
/// tick. An age may be negative — a stamp in the future — and the subtraction is
/// wrapping on both sides, as the pin's is.
fn stamp(tick: i64, case: &serde_json::Value, age: &str, unwritten: Option<&str>) -> u64 {
    if let Some(field) = unwritten
        && case[field].as_bool().expect("an unwritten flag")
    {
        assert!(
            case[age].as_i64().is_some(),
            "the case carries no age beside its unwritten flag"
        );
        return 0;
    }
    let age = case[age]
        .as_i64()
        .unwrap_or_else(|| panic!("{age} is not a number"));
    u64::try_from(tick - age).expect("the stamp")
}
