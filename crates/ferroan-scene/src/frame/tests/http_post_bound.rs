// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The fan-out's bound check `over_post_bound` (`frame/run.rs`), against the two
//! caps `docs/LIMITS.md`'s `script.http-response-post-bytes` row names and the
//! thread's `post_http_response` enforces per post (`thread.rs` 4662-4686).
//!
//! The check exists so one over-bound answer reports once for the prim and not
//! once per script, the shape `script.dataserver-post-bytes`' row states for
//! the notecard fan-out. **This run does not reach that shape**, and the
//! self-review's check 4 named what followed from the gap: with the once-per-prim
//! property argued from the loop's shape and the notecard fan-out's precedent and
//! measured nowhere, a mutant that moved the `refuse` inside the per-item loop or
//! dropped the check passed the workspace. `http_post_fanout.rs` is the
//! measurement now — it drives the fan-out through the frame's own pump with a
//! part whose inventory carries two LSL items, one of them running a script that
//! says it heard, and counts the readouts: one for the over-bound post, and the
//! script's say for the post under both caps, which is what keeps the over-bound
//! post's silence a measurement rather than a rig that never delivers. The two
//! caps' own readings are covered at
//! `crates/ferroan-scripting/src/thread.rs`'s tests, which post an id and a
//! body one byte past each.

use super::super::run::over_post_bound;
use ferroan_scripting::HttpResponsePost;

/// One post with the given request id's text and body length.
fn post(request_id: &[u8], body_len: usize) -> HttpResponsePost {
    HttpResponsePost {
        request_id: request_id.to_vec(),
        status: 200,
        body: vec![b'x'; body_len],
    }
}

/// The module's own 36-character request id text and a body under the cap ride;
/// each cap's exact byte rides and its byte past reports the thread's pair; and
/// a post over both reports the id's pair, the id being read first.
///
/// The two figures are written as literals — 64 and 16,384, the numbers
/// `docs/LIMITS.md`'s row states — and not read off `POST_KEY_BYTES` and
/// `POST_HTTP_BODY_BYTES`, so a change to either constant reddens here and not
/// only in the row.
#[test]
fn a_post_under_both_caps_rides_and_each_cap_past_it_reports() {
    // The module's `UUID.Random()` text and a body well under the cap.
    let id = vec![b'a'; 36];
    assert_eq!(over_post_bound(&post(&id, 100)), None);

    // Both at their cap exactly: the thread's own checks are `>`, so these
    // ride and no readout is raised.
    assert_eq!(over_post_bound(&post(&[b'a'; 64], 0)), None);
    assert_eq!(over_post_bound(&post(&id, 16_384)), None);

    // The request id's byte past the cap, with a body that would ride.
    assert_eq!(over_post_bound(&post(&[b'a'; 65], 0)), Some((64, 65)));
    // The body's byte past its own cap, with an id that rides.
    assert_eq!(over_post_bound(&post(&id, 16_385)), Some((16_384, 16_385)));

    // Over both: the id is read first, in the thread's own order, so the
    // readout carries the id's pair and not the body's.
    assert_eq!(over_post_bound(&post(&[b'a'; 65], 16_385)), Some((64, 65)));
}
