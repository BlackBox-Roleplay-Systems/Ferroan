// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The queue-pressure park `llHTTPRequest` puts in front of a call, against the
//! three figures the pin's own recording carries.
//!
//! `fixtures/script-oracle/sleeps.txt`'s `http-pressure` section (Q271, P4.19o)
//! fills a script's posted queue from the harness side — 64, 40 and 39 posted
//! touches (`Sleeps.cs` 767-769) — and reads the park the pin's body puts in
//! front of the call: 48 ms at 63 queued, 1 ms at 39 and none at 38, the 0.4
//! threshold's edge either side. Those three are this test's three, and they are
//! read out of the recording under its digest and its pin header rather than
//! transcribed here, the shape `http_refusal_pauses.rs` and `http_throttle.rs`
//! set and this file did not meet until the 18 December merge round. What the
//! recording carries no line for — the full queue's whole park, an empty queue's
//! none and a missing publication's none — is tied to the pin's own stated
//! arithmetic below, named as such rather than passed off as a recording.
//!
//! What this file does not reach is the handler's own read of a published
//! depth: the arithmetic above is the pure function's, and the read that
//! feeds it — the session's publication in the runtime the region start
//! installs — is `http_queue_pressure.rs`'s, which publishes the recording's
//! figures through `SharedRuntime::note_queue_depth` and drives the calls.
//! The old note here carried the blocker for that gap ("Ferroan's frame
//! exposes no public post, and a script cannot fill its own queue past the
//! per-object ten in flight"); the seam the adjacent run uses is public, and
//! the thread's own publication at the drive's start — what the seam carries
//! in production — is covered at
//! `crates/ferroan-scripting/src/runtime.rs` 722, which carries 63 as one of
//! its figures. `docs/found/Q372.md` records the round.

use super::super::queue_pressure_sleep;
use sha2::{Digest, Sha256};

/// The pin the `sleeps` recording is of, the literal `sleeps.rs` binds to
/// REFERENCES.md's OpenSim-Tranquillity row.
const SLEEPS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The recording's pressure figures — each `queued` line's depth and the wake
/// the pin's engine left in front of the call on its frozen clock — read off
/// `sleeps.txt`'s `http-pressure` section rather than written here. Returning
/// them is what anchors the park to the pin: an implementation that dropped the
/// threshold, moved it, or changed the park that fraction costs reads different
/// milliseconds than the ones this run produces, and no figure in this file is
/// the expected value anywhere in it.
///
/// The digest is checked first, so the figures are the pinned recording's and
/// not an edited copy's, and the pin header is checked beside it for the same
/// reason `http_refusal_pauses.rs` checks it. The section's own lines are taken
/// in the recording's order and stop at the next section's heading, so no
/// figure can be read off a neighbouring one.
pub(super) fn the_pin_s_pressure_figures() -> Vec<(usize, Option<u32>)> {
    let text = include_str!("../../../../../fixtures/script-oracle/sleeps.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/sleeps.sha256");
    let measured: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        measured,
        digest.trim(),
        "the digest does not cover sleeps.txt, so the figures read below are not the \
         pinned recording's"
    );
    let all: Vec<&str> = text.lines().collect();
    let pin_line = format!("pin {SLEEPS_PIN}");
    assert!(
        all.iter().any(|line| *line == pin_line),
        "sleeps.txt is not the recording at {SLEEPS_PIN}"
    );
    let mut section: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in &all {
        if *line == "section http-pressure" {
            inside = true;
            section.push(line);
            continue;
        }
        if inside {
            if line.starts_with("section ") {
                break;
            }
            section.push(line);
        }
    }
    assert_eq!(
        section.first().copied(),
        Some("section http-pressure"),
        "the recording holds no http-pressure section"
    );
    let mut figures: Vec<(usize, Option<u32>)> = Vec::new();
    for line in &section[1..] {
        let words: Vec<&str> = line.split(' ').collect();
        // The section's `fill` and `queue drained` lines are the harness's own
        // bookkeeping, not figures the park answers, so they are skipped rather
        // than parsed; every other line must be a `queued` one.
        if words.first().copied() != Some("queued") {
            continue;
        }
        assert_eq!(
            words.len(),
            6,
            "a queued line is the depth, its wake and its state: {line}"
        );
        assert_eq!(words[2], "wake", "a queued line carries its wake: {line}");
        assert_eq!(words[4], "state", "a queued line carries its state: {line}");
        let depth = words[1].parse::<usize>().unwrap_or_else(|error| {
            panic!("the queued depth is a figure: {line}: {error}");
        });
        let wake =
            if words[3] == "none" {
                None
            } else {
                Some(words[3].parse::<u32>().unwrap_or_else(|error| {
                    panic!("the wake is a figure or none: {line}: {error}")
                }))
            };
        assert!(
            figures.iter().all(|(seen, _)| *seen != depth),
            "the recording repeats a depth: {line}"
        );
        figures.push((depth, wake));
    }
    // Non-empty first: a section that lost its `queued` lines would otherwise
    // loop zero times and pass having asserted nothing.
    assert!(
        !figures.is_empty(),
        "the recording's http-pressure section carries no queued figure"
    );
    figures
}

/// The park at zero free space: `HttpQueuePressureSleep`
/// (`LSLSystemAPI.cs` 15225-15236) grows the park as the queue fills, to 50 ms
/// at the top, and the pin's free-space reading answers 0.0 free for a depth of
/// `RuntimeState.MAX_EVENT_QUEUE_SIZE` 64 or more (`PhloxEngine.cs` 235-243),
/// so `(1.0 - 0.0 / 0.4) * 50` is the whole 50. This is the pin's stated
/// arithmetic, not a recorded figure: the recording's fills are 64, 40 and 39
/// posted touches read one under the head the drive delivers, so it carries no
/// full-queue line for the run below to read instead, and the figure is named
/// here rather than left a bare literal so the two claims stay apart.
const PIN_WHOLE_PARK_MS: u32 = 50;

/// The recording's three figures through the park's own arithmetic, and the
/// three readings the pin answers where the recording carries no line.
#[test]
fn the_pressure_park_matches_the_sleeps_recording() {
    let figures = the_pin_s_pressure_figures();
    // The park at each depth the recording left: the harness posted 64 and the
    // drive delivered the head, so the handler reads one under the fill and the
    // park is the recording's 48 ms; 39 queues the recording's 1 ms; and 38 is
    // the threshold's own edge — 38 of 64 leaves 0.40625 free and 39 of 64
    // leaves 0.390625, either side of 0.4 — and the recording's none.
    for (queued, wake) in &figures {
        assert_eq!(
            queue_pressure_sleep(Some(*queued)),
            *wake,
            "the park at {queued} queued is not the {wake:?} the pin's recording carries"
        );
    }
    // A full queue reads 0.0 free and costs the pin's whole park, and so does
    // any depth past the cap.
    assert_eq!(queue_pressure_sleep(Some(64)), Some(PIN_WHOLE_PARK_MS));
    assert_eq!(queue_pressure_sleep(Some(200)), Some(PIN_WHOLE_PARK_MS));
    // An empty queue costs nothing: 1.0 free is over the threshold.
    assert_eq!(queue_pressure_sleep(Some(0)), None);
    // A script the thread published no depth for reads 1.0 free, the same
    // reading the pin answers for one the engine does not run
    // (`PhloxEngine.cs` 235-243).
    assert_eq!(queue_pressure_sleep(None), None);
}
