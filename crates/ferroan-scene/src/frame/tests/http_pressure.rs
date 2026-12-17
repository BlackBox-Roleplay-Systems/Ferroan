// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The queue-pressure park `llHTTPRequest` puts in front of a call, against the
//! three figures the pin's own recording carries.
//!
//! `fixtures/script-oracle/sleeps.txt`'s `http-pressure` section (Q271, P4.19o)
//! fills a script's posted queue from the harness side — 64, 40 and 39 posted
//! touches (`Sleeps.cs` 767-769) — and reads the park the pin's body puts in
//! front of the call: 48 ms at 63 queued, 1 ms at 39 and none at 38, the 0.4
//! threshold's edge either side. Those three are this test's three, beside the
//! two readings the pin answers for a depth it has none of.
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

/// The recording's three figures, the full queue's whole 50 ms, and the two
/// readings the pin answers for a depth it has none of.
#[test]
fn the_pressure_park_matches_the_sleeps_recording() {
    // 63 queued: the harness posted 64 and the drive delivered the head, so the
    // handler reads one under the fill, and the park is the recording's 48 ms.
    assert_eq!(queue_pressure_sleep(Some(63)), Some(48));
    // 39 queued: the recording's 1 ms.
    assert_eq!(queue_pressure_sleep(Some(39)), Some(1));
    // 38 queued: the recording's none, and the threshold's own edge — 38 of 64
    // leaves 0.40625 free and 39 of 64 leaves 0.390625, either side of 0.4.
    assert_eq!(queue_pressure_sleep(Some(38)), None);
    // A full queue reads 0.0 free and costs the whole 50 ms, and so does any
    // depth past the cap.
    assert_eq!(queue_pressure_sleep(Some(64)), Some(50));
    assert_eq!(queue_pressure_sleep(Some(200)), Some(50));
    // An empty queue costs nothing.
    assert_eq!(queue_pressure_sleep(Some(0)), None);
    // A script the thread published no depth for reads 1.0 free, the same
    // reading the pin answers for one the engine does not run.
    assert_eq!(queue_pressure_sleep(None), None);
}
