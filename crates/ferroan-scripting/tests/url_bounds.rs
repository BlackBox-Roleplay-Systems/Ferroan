// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The engine's URL queue paths under pressure (P4.F3.9, Q373): the
//! queue's depth, the answer buffers' refusal, the state change's clear,
//! the release argument the pin's lookup miss no-ops, the key type the
//! three calls hand the script, and the two suspensions a posted event's
//! handler can suffer - a sleep and the drive's slice cap - each resumed
//! after its queue entry was already popped, and the inbound post a request
//! arriving at a granted URL becomes (Q844a): the three arguments the pin's
//! `UrlModule.HttpRequestHandler` carries (806), the three caps that refuse one
//! before it queues, the silent drop of a post whose item is gone, and where
//! the post waits once it is admitted — in arrival order among the session's
//! own events, behind the minimum handler delay's deadline, and with a head
//! the state has no handler for costing the deadline behind it nothing (Q844a).
//!
//! The recording replay (`crates/ferroan-region/tests/url_calls.rs`)
//! proves the bridge against the pin's six module states, and no recorded
//! section reaches any of these paths: the sections post at most two
//! events apiece, every recorded answer fits its buffer, and no recorded
//! script changes state. These tests press the engine's own paths with a
//! bridge of the test's choosing — the real host over the real module
//! cannot post more than the queue's depth in one handler on any recorded
//! shape, and the only answer the ported module gives over the body cap is
//! an over-long configured error string, which is the region's config
//! surface rather than the engine's.
//!
//! The bounds and their readouts are the LIMITS rows `script.url-events`
//! (64 posts, the pin's per-script event depth) and `script.url-answer`
//! (the key 48, the status word 32, the body 1,024): the drop reports once
//! per drive that dropped a post with the pair the depth and the depth one
//! past, and an answer that does not fit is refused, never cut — the
//! refusal faults the script and reports the length that did not fit. The
//! clear mirrors the pin's `StateChangePrep`, which clears the pending
//! queue the start's events were posted to: a post waiting when a handler
//! changes state goes with it, and the new state never receives it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ferroan_scripting::{
    CHANGED_REGION_START, EngineLayout, HostSay, HttpRequestPost, HttpResponsePost, RanEvent,
    RegionDelay, RegionNote, RegionSink, RunState, ScheduleError, ScriptThread, SessionState,
    StartRouting, UrlHost, UrlRequestAnswer,
};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(30);
const SETTLE: Duration = Duration::from_millis(200);

/// The queue's depth and the body cap, as the LIMITS rows state them. The
/// assertions carry the numbers absolutely: a test that read the engine's
/// constants would pass with a changed bound.
const URL_EVENT_DEPTH: u64 = 64;
const URL_BODY_CAP: u64 = 1024;
/// The over-long body: one byte past the cap's slack, so the refusal's
/// observed value (the length plus the terminator) is unmistakable.
const OVER_LONG_BODY_BYTES: usize = 2000;
const OVER_LONG_OBSERVED: u64 = (OVER_LONG_BODY_BYTES as u64) + 1;
/// The three caps of `script.http-request-post-bytes`, as that row states them:
/// the request id and the method at the scene-call key cap's 64, and the body
/// under the URL module's own inbound 16,384. The over-cap inputs are built from
/// these literals and not from the engine's own constants, so a bound that
/// moved reddens this file instead of moving with it.
const POST_ID_CAP: usize = 64;
const POST_METHOD_CAP: usize = 64;
const POST_BODY_CAP: usize = 16_384;

/// A bridge host with one fixed answer: the key and the status word the
/// pin's module grants, and the body this file's bound presses on.
struct FixedHost {
    body: String,
}

impl UrlHost for FixedHost {
    fn request(&self, _secure: bool) -> Result<UrlRequestAnswer, String> {
        Ok(UrlRequestAnswer {
            code: "37333733-0000-4000-8000-000000000001".to_owned(),
            status: "URL_REQUEST_GRANTED".to_owned(),
            body: self.body.clone(),
        })
    }

    fn free_urls(&self) -> i32 {
        7
    }

    fn release(&self, _url: &str) {}

    // Q844b's three answer and read a request this stub never holds, and this
    // file presses the bounds of the four it does.
    fn respond(&self, _request: Uuid, _status: i32, _body: &str) {}

    fn header(&self, _request: Uuid, _name: &str) -> String {
        String::new()
    }

    fn content_type(&self, _request: Uuid, _type_name: &str) {}
}

/// A bridge host that records every release argument as it arrives. The
/// pin's module returns on a lookup miss (`UrlModule.cs` 354-377), so a
/// release it cannot resolve changes nothing observable; the recording is
/// what proves the argument crossed the bridge boundary at all instead of
/// being refused before the module.
struct RecordingHost {
    releases: Mutex<Vec<String>>,
}

impl UrlHost for RecordingHost {
    fn request(&self, _secure: bool) -> Result<UrlRequestAnswer, String> {
        Ok(UrlRequestAnswer {
            code: "37333733-0000-4000-8000-000000000002".to_owned(),
            status: "URL_REQUEST_GRANTED".to_owned(),
            body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000002/".to_owned(),
        })
    }

    fn free_urls(&self) -> i32 {
        7
    }

    fn release(&self, url: &str) {
        self.releases.lock().unwrap().push(url.to_owned());
    }

    // Q844b's three answer and read a request this stub never holds, and this
    // file presses the bounds of the four it does.
    fn respond(&self, _request: Uuid, _status: i32, _body: &str) {}

    fn header(&self, _request: Uuid, _name: &str) -> String {
        String::new()
    }

    fn content_type(&self, _request: Uuid, _type_name: &str) {}
}

/// A sink that hands every note to the test.
fn channel_sink() -> (RegionSink, mpsc::Receiver<RegionNote>) {
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    (sink, rx)
}

/// The routing a region-start test hands the script thread, the shape
/// `thread.rs`'s `test_routing` gives: no stored choice, on a region with
/// the shipped ini's layout (Phlox the default, both engines loaded, no
/// saved state). These sources compile on Phlox, so the routing only names
/// the object if a compile refuses, and that stays an ordinary error.
fn test_routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The session's says: every note's messages in order, waiting for the
/// count, then the pin's settle window, which must add nothing.
fn says_then_settle(notes: &mpsc::Receiver<RegionNote>, count: usize) -> Vec<HostSay> {
    let mut says = Vec::new();
    while says.len() < count {
        match notes.recv_timeout(WAIT) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            // The drive's event trace: this test reads the says, and the
            // region's delivery ignores these too (P4.6).
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(message)) => panic!("the session faulted: {message}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(error) => panic!("only {} says arrived: {error}", says.len()),
        }
    }
    // The settle window: the session must add nothing - no further says,
    // no fault, no kill. The drive's Ran trace is expected output of every
    // start (P4.6): the region's delivery ignores these too, so a Ran note
    // inside the window is not something arriving.
    loop {
        match notes.recv_timeout(SETTLE) {
            Ok(RegionNote::Ran(_)) => continue,
            Ok(note) => panic!("a note arrived inside the settle window: {note:?}"),
            Err(_) => break,
        }
    }
    says
}

/// The session's says and its `state_entry` completion, converged across
/// every drive, then the pin's settle window.
///
/// One region-start drive is a budget of eight 2.5 ms wall-clock windows
/// (`kRegionStartSlices` × `kRegionStartQuanta`, `executor.cpp` 11144 and
/// 11154, the count from `ferroan_executor.h` 38), and a loaded host can
/// end it before `state_entry` finishes at either park path: the slice
/// cap, or the engine's punishment sleep on a window that overruns three
/// times its quanta (`Script.cpp` `tryYield`, `executor.cpp` 11151-11152).
/// The script thread's scheduler then drives the rest without a further
/// call (`schedule_held`, `thread.rs` 2410), and the sink carries every
/// drive's says and ran trace, each say once. The pin never stalls a start
/// on a wall clock: its slice is a count of interpreter ticks per pass
/// (`PhloxExecutionScheduler.cs` 66-69, `DoTimeslices` at 1406), so a slow
/// machine spans more passes and the script's observable output is the
/// same. A first drive's `ran_state_entry`/`finished` readout is therefore
/// a host-speed contract neither the pin nor production guarantees, and
/// the verdict is collected from the sink instead: the says to their
/// count, then the ran trace's completed `RanEvent::StateEntry` — its
/// note trails the completing drive's Says note, so the wait takes it —
/// then the settle window below, which must add nothing but Ran notes.
/// A wait that never converges fails at the per-note bound.
fn says_then_settle_completed(notes: &mpsc::Receiver<RegionNote>, count: usize) -> Vec<HostSay> {
    let mut says = Vec::new();
    let mut state_entry_completed = false;
    while says.len() < count || !state_entry_completed {
        match notes.recv_timeout(WAIT) {
            Ok(RegionNote::Says(more)) => says.extend(more),
            Ok(RegionNote::Ran(entries)) => {
                if entries
                    .iter()
                    .any(|(event, ran)| *event == RanEvent::StateEntry && *ran)
                {
                    state_entry_completed = true;
                }
            }
            Ok(RegionNote::Fault(message)) => panic!("the session faulted: {message}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(error) => panic!(
                "the start never converged: {} says arrived, state_entry completion {state_entry_completed}: {error}",
                says.len()
            ),
        }
    }
    // The settle window: the session must add nothing - no further says,
    // no fault, no kill. The drive's Ran trace is expected output of every
    // start (P4.6), as the wait above reads it, so a Ran note inside the
    // window is not something arriving.
    loop {
        match notes.recv_timeout(SETTLE) {
            Ok(RegionNote::Ran(_)) => continue,
            Ok(note) => panic!("a note arrived inside the settle window: {note:?}"),
            Err(_) => break,
        }
    }
    says
}

/// The hits of one limit id under one action, counted from the diag
/// metrics as the snapshot tests count their refusals.
fn hit_count(id: &str, action: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The held session's finished flag, waited out: the queue drains across
/// drives, and every drive after the drop reports nothing.
fn wait_finished(thread: &mut ScriptThread, item: Uuid) {
    let until = Instant::now() + WAIT;
    loop {
        let state = thread
            .region_state(item)
            .expect("the held state reads")
            .expect("the session is held");
        if state.finished {
            return;
        }
        assert!(Instant::now() < until, "the session never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The session's delay readout, waited for until `ready` reads it: a drive
/// lands on a pass of its own, so a test that read once would race the pass
/// that folded it, and on a frozen clock there is no later pass to race into.
fn wait_delay(
    thread: &ScriptThread,
    item: Uuid,
    ready: impl Fn(&RegionDelay) -> bool,
) -> RegionDelay {
    let until = Instant::now() + WAIT;
    loop {
        let delay = thread
            .region_delay(item)
            .expect("the readout")
            .expect("the session is held");
        if ready(&delay) {
            return delay;
        }
        assert!(Instant::now() < until, "the delay readout never converged");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The session's scheduler readout — its run state, its queue and its
/// heap's earliest wake — waited for until `ready` reads it, for the race
/// [`wait_delay`] names: the queue moves on a drive of its own, and a test
/// that read once would race it.
fn wait_session(
    thread: &ScriptThread,
    item: Uuid,
    ready: impl Fn(&SessionState) -> bool,
) -> SessionState {
    let until = Instant::now() + WAIT;
    loop {
        let state = thread
            .session_state(item)
            .expect("the readout")
            .expect("the session is held");
        if ready(&state) {
            return state;
        }
        assert!(
            Instant::now() < until,
            "the session readout never converged: {:?}",
            state.runstate
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The queue takes its depth and the next post is dropped and counted: the
/// session still finishes, the says are the script's own and nothing else,
/// and the bound reports once with the depth and the depth one past.
#[test]
fn the_url_queue_drops_past_its_depth_and_reports_once() {
    // One handler, one past the depth: the first 64 pushes fill the queue
    // and the 65th meets the depth and is dropped. The dispatch that
    // follows finds no handler and the pin's delivery drops each post
    // without counting it, so the only counted drop is the queue's.
    let mut source = String::from("default\n{\n    state_entry()\n    {\n");
    for _ in 0..=(URL_EVENT_DEPTH as i32) {
        source.push_str("        llRequestURL();\n");
    }
    source.push_str("        llSay(0, \"done\");\n    }\n}\n");

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B1);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000001/".to_owned(),
    });
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A1),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(
        start.ran_state_entry,
        "the script ran its state_entry, where the pushes are"
    );

    let says = says_then_settle(&notes, 1);
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");

    assert_eq!(says.len(), 1, "the queue's depth changes no say");
    assert_eq!(says[0].channel, 0);
    assert_eq!(&says[0].message, b"done", "the script's own say, unchanged");

    let drops = hit_count(ferroan_diag::SCRIPT_URL_EVENTS, "drop");
    assert_eq!(
        drops, 1,
        "the drop reports once per drive that dropped a post"
    );
    let rendered = ferroan_diag::render();
    assert!(
        rendered.contains(&format!(
            "limit {} hard drop configured={URL_EVENT_DEPTH} observed={}",
            ferroan_diag::SCRIPT_URL_EVENTS,
            URL_EVENT_DEPTH + 1
        )),
        "the readout carries the depth pair, not a cut count: {rendered}"
    );
}

/// An answer past the body cap is refused, never cut: the call faults the
/// script, the fault is the start's answer (a cut answer would have run the
/// script to its say), and the readout carries the length that did not fit
/// rather than a truncated string.
///
/// The fault text is the engine's short string, "runtime error", as every
/// Lua-level fault in a region start answers (the drive keeps the short
/// string; the extended one is the kill shout's, Q336). The refusal's own
/// surface is the readout: the cap, and the length plus the terminator
/// that did not fit it.
#[test]
fn an_answer_past_its_cap_is_refused_not_cut() {
    let source = b"default\n{\n    state_entry()\n    {\n        llRequestURL();\n        llSay(0, \"unreachable\");\n    }\n}\n";

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B2);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "x".repeat(OVER_LONG_BODY_BYTES),
    });
    let start = thread.region_start(
        item,
        Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A2),
        source,
        CHANGED_REGION_START,
        true,
        sink,
        test_routing(),
        Some(host),
    );

    let text = match start {
        Ok(_) => panic!(
            "the over-long answer should have refused the call; a cut one would have run the script"
        ),
        Err(ScheduleError::Engine(text)) => text,
        Err(other) => panic!("the refusal should answer as the engine's fault, got {other:?}"),
    };
    assert!(
        !text.contains('x'),
        "the refused body is not carried in the answer: {text}"
    );
    // The fault closed the session at its open drive: the script's say
    // after the refused call is unreachable, and nothing else arrives.
    if let Ok(note) = notes.recv_timeout(SETTLE) {
        panic!("a note arrived for the refused session: {note:?}");
    }
    thread.stop().expect("the thread stops");

    let refusals = hit_count(ferroan_diag::SCRIPT_URL_ANSWER, "refuse");
    assert_eq!(
        refusals, 1,
        "the refusal reports once, at the call that met the cap"
    );
    let rendered = ferroan_diag::render();
    assert!(
        rendered.contains(&format!(
            "limit {} hard refuse configured={URL_BODY_CAP} observed={OVER_LONG_OBSERVED}",
            ferroan_diag::SCRIPT_URL_ANSWER
        )),
        "the readout carries the length that did not fit, not a cut count: {rendered}"
    );
}

/// A state change clears the waiting posts, as the pin's `StateChangePrep`
/// clears the queue: the new state's handler never receives the post the
/// departing state queued, the changed the start posted is dropped with it,
/// and the session still finishes.
#[test]
fn a_state_change_clears_the_queued_posts() {
    // The default state queues one post, says, and changes; the second
    // state carries the handler that would say the post arrived. With the
    // clear the two says are the script's own; without it a third say,
    // "delivered URL_REQUEST_GRANTED", arrives for the cleared post.
    let source: &[u8] = br#"default
{
    state_entry()
    {
        llRequestURL();
        llSay(0, "first");
        state second;
    }
}
state second
{
    state_entry()
    {
        llSay(0, "second-entry");
    }
    http_request(key id, string status, string body)
    {
        llSay(0, "delivered " + status);
    }
}
"#;

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B3);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000001/".to_owned(),
    });
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A3),
            source,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(start.ran_state_entry, "the default state's handler ran");
    assert!(start.finished, "the session finished within its drive");
    assert!(
        !start.ran_changed,
        "the state change dropped the changed, as the trace records"
    );

    let says = says_then_settle(&notes, 2);
    thread.stop().expect("the thread stops");

    assert_eq!(says.len(), 2, "the cleared post says nothing");
    assert_eq!(says[0].channel, 0);
    assert_eq!(&says[0].message, b"first");
    assert_eq!(says[1].channel, 0);
    assert_eq!(&says[1].message, b"second-entry");
    assert!(
        !says.iter().any(|say| say.message.starts_with(b"delivered")),
        "the new state never received the cleared post"
    );
}

/// The release argument the pin ignores. The engine hands a lone unpaired
/// UTF-16 unit on as its three-byte encoding (ED A0 80 for 55296), which
/// is not strict UTF-8 — the engine's own say and print records treat each
/// such encoding as U+FFFD rather than a fault (`executor.cpp`'s
/// `strict_utf8_text`). The pin's `ReleaseURL` holds the argument as an
/// ordinary .NET string and returns on a lookup miss (`UrlModule.cs`
/// 354-377): the script lives and nothing is released. The bridge must
/// carry the argument to the module — lossily converted, one replacement
/// character per byte that fails the strict validation — and must never
/// fault the script for it; a release argument is not a bound this row may
/// turn into a kill. The verdict is collected from the sink across every
/// drive: a first drive's ran and finished readouts are a host-speed
/// contract on a loaded host, and the collection helper's own doc carries
/// the citations.
#[test]
fn a_release_argument_that_is_not_text_reaches_the_module_and_no_ops() {
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B4);
    let (sink, notes) = channel_sink();
    let host = Arc::new(RecordingHost {
        releases: Mutex::new(Vec::new()),
    });
    let source = r#"default {
        state_entry() {
            llReleaseURL(iwInt2Char(55296));
            llSay(0, "alive");
        }
    }"#;
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A4),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host.clone()),
        )
        .expect("the start is admitted");
    // The first drive's ran and finished readouts are not this test's
    // verdict: the drive is a budget of eight 2.5 ms wall-clock windows,
    // and a loaded host can park it before `state_entry` finishes — at
    // the slice cap or on the engine's punishment sleep — with the script
    // thread's scheduler driving the rest (`says_then_settle_completed`
    // carries the citations). What the first drive answers and no later
    // drive moves is the say outbox's cap readout, and that stays.
    assert!(
        !start.says_truncated,
        "the say outbox stopped at a cap: {:?}",
        start.says
    );

    let says = says_then_settle_completed(&notes, 1);
    thread.stop().expect("the thread stops");

    assert_eq!(
        says.len(),
        1,
        "the script said its one alive line across every drive, and once"
    );
    assert_eq!(says[0].channel, 0);
    assert_eq!(
        &says[0].message, b"alive",
        "the script survived the release"
    );
    // The module saw the argument — the lone unit's three-byte encoding
    // crossed the bridge as three replacement characters, one per byte
    // that fails the strict validation — and its lookup missed, so nothing
    // was released: the pin's observable no-op. An argument over the
    // executor's chunk bound never reaches this bridge at all — no running
    // script can build one, the VM's own memory stop faulting the growth
    // first — and the C side answers that case the pin answers every
    // length: the miss no-op, the script surviving.
    assert_eq!(
        *host.releases.lock().unwrap(),
        vec!["\u{FFFD}\u{FFFD}\u{FFFD}".to_owned()]
    );
}

/// The three keys the URL calls hand the script are LSL keys, not strings:
/// the pin's compiler reads a key in a condition through `lsl.is_key_truthy`
/// (`Compiler/src/LSLCompiler.cpp` 228-231, 924-929), which typeerrors for
/// anything that is not uuid userdata (`VM/src/llsl.cpp` 909-913), and the
/// pin's own calls answer a key — `UUID.Zero.ToString()` without the module
/// and the drawn code with it (`LSLSystemAPI.cs` 15393-15413). A plain
/// string would fault `if (k)`, and a key global would carry a string into
/// the state snapshot. The granted code is truthy, the `http_request` id
/// argument is truthy, and the key in a list reports `TYPE_KEY` — 4, the
/// engine's `builtins.txt` 1535 and `LST_KEY` (`VM/include/llsl.h` 11) —
/// through the pin's `llGetListEntryType` (`LSLSystemAPI.cs` 16119-16134:
/// a UUID element is TYPE_KEY).
#[test]
fn the_url_keys_are_keys_not_strings() {
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00C1);
    let (sink, notes) = channel_sink();
    let host = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000001/".to_owned(),
    });
    let source = r#"default {
        state_entry() {
            key k = llRequestURL();
            if (k) {
                llSay(0, "granted");
            } else {
                llSay(0, "falsy");
            }
            llSay(0, (string)(llGetListEntryType([k], 0) == TYPE_KEY));
        }
        http_request(key id, string status, string body) {
            if (id) {
                llSay(0, "id-truthy");
            } else {
                llSay(0, "id-falsy");
            }
        }
    }"#;
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A4),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(start.ran_state_entry, "the handler ran");
    assert!(start.finished, "the session finished within its drive");

    let says = says_then_settle(&notes, 3);
    thread.stop().expect("the thread stops");

    assert_eq!(
        &says[0].message, b"granted",
        "the granted code was not truthy"
    );
    assert_eq!(&says[1].message, b"1", "the key in a list was not TYPE_KEY");
    assert_eq!(
        &says[2].message, b"id-truthy",
        "the post's id argument was not truthy"
    );
}

/// The no-module answer is the pin's NULL_KEY as a key: falsy in a
/// condition — `lsl_is_key_truthy` validates the UUID and the zero UUID is
/// not valid (`VM/src/llsl.cpp` 909-925) — and still a key in a list. The
/// bridge is absent, the path the pin's `urlMod == null` branch takes
/// (`LSLSystemAPI.cs` 15397-15399).
#[test]
fn the_no_module_null_key_is_a_falsy_key() {
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00C2);
    let (sink, notes) = channel_sink();
    let source = r#"default {
        state_entry() {
            key k = llRequestURL();
            if (k) {
                llSay(0, "granted");
            } else {
                llSay(0, "falsy");
            }
            llSay(0, (string)(llGetListEntryType([k], 0) == TYPE_KEY));
        }
    }"#;
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A4),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");
    assert!(start.ran_state_entry, "the handler ran");
    assert!(start.finished, "the session finished within its drive");

    let says = says_then_settle(&notes, 2);
    thread.stop().expect("the thread stops");

    assert_eq!(
        &says[0].message, b"falsy",
        "the no-module NULL_KEY was truthy"
    );
    assert_eq!(
        &says[1].message, b"1",
        "the NULL_KEY in a list was not TYPE_KEY"
    );
}

/// A posted URL event whose handler sleeps: the drive pops the post when the
/// handler start returns, the sleep parks the drive with the handler still in
/// flight, and the resume is the engine's active-handler resume - not a second
/// selection from a queue that no longer holds the post. The pin records the
/// same continuation for `changed` at `fixtures/region-trace/trace.txt` 32-37:
/// a handler that says `a`, sleeps 0.05 and says `b`, traced as `entry`, `a`,
/// `b` with `changed-runs 1`. The order asserted here is therefore the pin's
/// and not this port's.
///
/// The third say is what makes the test load-bearing rather than a replay of
/// the recording: it can only leave the handler after the resume, and by then
/// `url_events` is empty, so an implementation that needed a queue entry to
/// continue the handler would park here with two says and time out.
#[test]
fn a_sleeping_url_handler_finishes_after_its_post_was_popped() {
    let source = b"default\n{\n    state_entry()\n    {\n        llSay(0, \"entry\");\n        llRequestURL();\n    }\n    http_request(key id, string method, string body)\n    {\n        llSay(0, \"a\");\n        llSleep(0.05);\n        llSay(0, \"b\");\n    }\n}\n";

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B5);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000005/".to_owned(),
    });
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A5),
            source,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(
        start.ran_state_entry,
        "the script ran its state_entry, where the post is"
    );

    let says = says_then_settle(&notes, 3);
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");

    assert_eq!(
        says.len(),
        3,
        "the handler's three says arrive, the last of them across the resume"
    );
    assert_eq!(
        says[0].channel, 0,
        "the first say is on the script's channel"
    );
    assert_eq!(&says[0].message, b"entry", "the start's own say, first");
    assert_eq!(
        says[1].channel, 0,
        "the second say is on the script's channel"
    );
    assert_eq!(
        &says[1].message, b"a",
        "the handler's first say, before its sleep"
    );
    assert_eq!(
        says[2].channel, 0,
        "the third say is on the script's channel"
    );
    assert_eq!(
        &says[2].message, b"b",
        "the handler's second say arrived after the resume, with the post already popped"
    );
}

/// A posted URL event whose handler exhausts the drive's slice cap: eight
/// slices of interpreter work — the engine's work clock, not charged wall
/// time since Q630a — end the drive with the handler still in flight and the
/// post already popped, and a later drive resumes it. The pin records the same
/// cap continuation for `state_entry` at `fixtures/region-trace/trace.txt`
/// 38-42: a 200,000-iteration loop traced as `done` with `finished yes`.
///
/// This test holds the cap's ceiling, that a loop this heavy is cut, and
/// `tests/region_start_work_bound.rs` brackets the budget around it from
/// both sides, so neither the windows nor the slice count can move far in
/// either direction without a red.
///
/// The first drive's own answer is what makes this non-vacuous. `finished`
/// false together with `sleep` 0.0 is a handler in flight that nothing parked,
/// which is the cap's signature and not a completed start; were the handler to
/// finish inside the first drive the assertion below fails, so the test cannot
/// pass by never reaching the cap. The second say can then only arrive through
/// a resume of a handler whose queue entry is already gone.
///
/// Nor can this loop draw the engine's slowness punishment, which bounds
/// what the test proves: `tryYield` (slua `Script.cpp`) punishes only above
/// three times `punish_quanta`, and a window cuts this handler at the first
/// safepoint past its 8,192 work units, so the charged time at any yield is
/// the window's own and never three windows'. The drive's slice-top drop of
/// an unmarked sleep therefore has its committed test elsewhere: the
/// test-only injection seam (`ScriptThread::inject_unmarked_sleep`,
/// `tests/region_injected_sleep.rs`) sets a sleep the host did not write
/// between drives, and the mutation that deletes the discrimination
/// reddens it at once. The drive-end backstop is the residual the seam
/// cannot reach — an unmarked sleep at the end of the loop was written
/// inside a slice, where no between-drives surface writes — and deleting
/// only that site leaves the seam's test green, measured; both are
/// recorded in `docs/found/Q630a.md`. It is the inverse error the suite
/// catches: the build that marked only three of the ten sleep writers
/// reddened 7 of 7 `remote_data_replay` tests and 26 of 894 frame tests on
/// exactly their park assertions.
#[test]
fn a_url_handler_cut_by_the_slice_cap_resumes_on_a_later_drive() {
    let source = b"default\n{\n    state_entry()\n    {\n        llSay(0, \"entry\");\n        llRequestURL();\n    }\n    http_request(key id, string method, string body)\n    {\n        integer i;\n        integer n;\n        for (i = 0; i < 2000000; i++)\n        {\n            n += i;\n        }\n        llSay(0, \"after-cap\");\n    }\n}\n";

    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00B6);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000006/".to_owned(),
    });
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A6),
            source,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(
        start.ran_state_entry,
        "the script ran its state_entry, where the post is"
    );
    assert!(
        !start.finished,
        "the slice cap ended the drive with the URL handler still in flight"
    );
    assert_eq!(
        start.sleep, 0.0,
        "nothing parked the drive on a sleep: the cap ended it, so the resume \
         below is the cap's and not the sleep's"
    );

    let says = says_then_settle(&notes, 2);
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");

    assert_eq!(
        says.len(),
        2,
        "the start's say and the handler's, and nothing else"
    );
    assert_eq!(&says[0].message, b"entry", "the start's own say, first");
    assert_eq!(
        &says[1].message, b"after-cap",
        "the handler's say arrived on a later drive, after the cap cut it and \
         with the post already popped"
    );
}

/// The inbound post (Q844a): a request that arrives at a granted URL is posted
/// to the session as the three arguments the pin carries — the poll service's
/// own request id as its 36-character text, the request line's method, and the
/// body read off the input stream (`UrlModule.cs` 806 at Pin10
/// `7dbaf74dd6`: `requestID.ToString()`, `request.HttpMethod`, `requestBody`).
/// The id is not the URL's code, which is why the two below differ: the pin
/// draws a fresh `UUID.Random()` per request.
///
/// This is the path `c167265d9d` added and no caller reached — the listener
/// that makes the call is Q844b's — so until then this run is the only thing
/// that witnesses `Command::PostHttpRequest`, the engine's queue push and the
/// handler's three arguments. The grant's own event runs the handler first, so
/// the four says are the two events in the order the session posted them, which
/// is also what `events.rs` claims of the two producers sharing one queue.
#[test]
fn an_inbound_post_reaches_the_handler_with_its_three_arguments() {
    let source = r#"default {
        state_entry() {
            llRequestURL();
        }
        http_request(key id, string method, string body) {
            if (method == "URL_REQUEST_GRANTED") {
                llSay(0, "grant");
            } else {
                llSay(0, "id " + (string)id);
                llSay(0, "method " + method);
                llSay(0, "body " + body);
            }
        }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00C7);
    let (sink, notes) = channel_sink();
    let host: Arc<dyn UrlHost> = Arc::new(FixedHost {
        body: "http://localhost:8080/lslhttp/37333733-0000-4000-8000-000000000006/".to_owned(),
    });
    let start = thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A7),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            Some(host),
        )
        .expect("the start is admitted");
    assert!(
        start.ran_state_entry,
        "the handler ran, and it is where the post lands"
    );
    // The start drive runs up to `REGION_START_SLICES` slices and so delivers
    // what `state_entry` posted before it hands the rest back to the run
    // queue: a start that left the grant behind is not finished, and the
    // inbound post would then be the head of a drive that took it before the
    // engine's URL queue. Finished says the grant is already delivered, which
    // is what makes the four says below the order the session posted them in
    // and not the order two drives happened to pick.
    assert!(
        start.finished,
        "the start drive left the grant undelivered, so the inbound post was \
         queued behind an event the engine still held"
    );

    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-000000000007".to_vec(),
                method: b"POST".to_vec(),
                body: b"hello from the listener".to_vec(),
            },
        )
        .expect("the post is under every cap");

    let says = says_then_settle(&notes, 4);
    let delay = thread
        .region_delay(item)
        .expect("the readout")
        .expect("the session is held");
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");

    assert_eq!(
        says.len(),
        4,
        "the grant's line and the inbound post's three, and nothing else"
    );
    assert_eq!(
        &says[0].message, b"grant",
        "the grant's own event ran the handler first"
    );
    assert_eq!(
        &says[1].message, b"id 37333733-0000-4000-8000-000000000007",
        "the first argument is not the request's own id as its text"
    );
    assert_eq!(
        &says[2].message, b"method POST",
        "the second argument is not the request line's method"
    );
    assert_eq!(
        &says[3].message, b"body hello from the listener",
        "the third argument is not the request's body"
    );
    // The trace, not only the says (Q844a). This is the one run in the file
    // whose script calls `llRequestURL`, so it is where the ran code the item
    // gave `http_request` is witnessed rather than inferred: `executor.cpp`
    // 11535 maps the event the grant arrives as to `FERROAN_RAN_HTTP_REQUEST`
    // (32), and `RanEvent::from_code` answers `None` for a code the shim never
    // writes (`executor.rs` 544-577), which the caller skips rather than
    // guesses. A start that reported 0 would therefore leave the grant out of
    // the trace altogether, and the two entries below are what the grant and
    // the inbound post each contribute.
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        ["STATE_ENTRY", "HTTP_REQUEST", "HTTP_REQUEST"],
        "the trace is not the start and the two `http_request` events the \
         session ran, the grant first"
    );
}

/// The three caps (Q844a): an inbound post is outside input the region has not
/// read yet, so the id and the method are bounded at 64 bytes and the body at
/// 16,384, each refused before the command queues and reported under
/// `script.http-request-post-bytes` with the byte length that would have been
/// copied. The last section is the pin's silent drop: a post whose item the
/// thread does not hold reaches no session and answers nothing, which is what
/// `UrlModule.cs` 806 does when the script was removed between the listener's
/// hit and the post.
///
/// The caps are read absolutely, as the rest of this file reads them: the
/// over-cap inputs come from the literals at the top of this file and not from
/// the engine's own constants, so a changed bound reddens here, and the last
/// section's post carries each text at its cap rather than under it, so the
/// boundary is witnessed from both sides and not only from above.
#[test]
fn an_inbound_post_over_its_caps_is_refused_before_it_queues() {
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00C8);
    let (_sink, notes) = channel_sink();
    let before = hit_count(ferroan_diag::SCRIPT_HTTP_REQUEST_POST, "refuse");

    let id = thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: vec![b'a'; POST_ID_CAP + 1],
                method: b"GET".to_vec(),
                body: b"body".to_vec(),
            },
        )
        .expect_err("an id one byte past the cap was admitted");
    assert_eq!(
        id,
        ScheduleError::Engine("http-request id exceeds the cap".to_owned()),
        "an id past the cap was not refused as the id cap's"
    );

    let method = thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-000000000008".to_vec(),
                method: vec![b'a'; POST_METHOD_CAP + 1],
                body: b"body".to_vec(),
            },
        )
        .expect_err("a method one byte past the cap was admitted");
    assert_eq!(
        method,
        ScheduleError::Engine("http-request method exceeds the cap".to_owned()),
        "a method past the cap was not refused as the method cap's"
    );

    let body = thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-000000000008".to_vec(),
                method: b"GET".to_vec(),
                body: vec![b'a'; POST_BODY_CAP + 1],
            },
        )
        .expect_err("a body one byte past the cap was admitted");
    assert_eq!(
        body,
        ScheduleError::Engine("http-request body exceeds the cap".to_owned()),
        "a body past the cap was not refused as the body cap's"
    );

    assert_eq!(
        hit_count(ferroan_diag::SCRIPT_HTTP_REQUEST_POST, "refuse") - before,
        3,
        "the three refusals did not each report once under the limit id"
    );

    // The item is one the thread holds no session for, so the command is
    // dropped on its loop and nothing reaches a script. The three texts are
    // each exactly **at** its cap and not under it, which is what makes the
    // pair of sections pin the row's three figures: over-cap is refused above,
    // at-cap is admitted here, and a bound that moved would have to move both
    // ends together to stay green.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: vec![b'3'; POST_ID_CAP],
                method: vec![b'G'; POST_METHOD_CAP],
                body: vec![b'h'; POST_BODY_CAP],
            },
        )
        .expect("the post at every cap was admitted");
    let mut reached = false;
    while let Ok(note) = notes.recv_timeout(SETTLE) {
        if !matches!(note, RegionNote::Ran(_)) {
            reached = true;
        }
    }
    assert!(
        !reached,
        "a post whose item the thread does not hold reached a session"
    );
    thread.stop().expect("the thread stops");
}

/// The inbound request keeps its place in the session's one queue (Q844a):
/// the pin appends every event one script's queue takes to the one
/// `RuntimeState.QueueEvent` (`RuntimeState.cs` 482 at Pin10 `7dbaf74dd6`)
/// and delivers the oldest (`PhloxExecutionScheduler.cs` 1527), so a request
/// that arrives before a listen runs before it. The review's repro posted a
/// request and then a listen while the script slept and read the says back the
/// other way round: the request entered the engine's URL queue, which this
/// drive takes only once the posted queue and its head are empty.
///
/// The script sleeps here for the same reason the review's did, and for a
/// sharper one: an idle session is made runnable by each post, so a drive can
/// land between the two and deliver the first before the second exists — an
/// order test on an idle session passes whatever the queue does. Asleep, the
/// session takes no event until the clock moves, so both posts are provably
/// queued when the readout reads them, and the readout is the first witness:
/// the request's kind sits on the posted queue beside the listen's, in the
/// order they arrived, where the engine's URL queue would have held it apart.
/// The says after the clock moves are the second witness, and the ran trace
/// the third — the request's handler reported ran code 0 before this row,
/// outside the vocabulary, so it left no trace entry at all and the order was
/// unreadable from the trace alone.
#[test]
fn an_inbound_request_keeps_its_place_against_a_later_listen() {
    let source = r#"default {
        state_entry() { llSleep(5.0); llSay(0, "awake"); }
        http_request(key id, string method, string body) { llSay(0, "http " + body); }
        listen(integer channel, string name, key id, string message) { llSay(0, "listen " + message); }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00C9);
    let (sink, notes) = channel_sink();
    thread
        .set_region_clock(Some(0))
        .expect("the clock freezes before the start");
    thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00A9),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");

    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-000000000009".to_vec(),
                method: b"POST".to_vec(),
                body: b"first".to_vec(),
            },
        )
        .expect("the request is under every cap");
    thread
        .post_listen(item, 0, b"speaker", [7u8; 16], b"hi")
        .expect("the listen posts behind it");

    let asleep = thread
        .session_state(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        asleep.queue,
        ["HTTP_REQUEST", "LISTEN"],
        "the two events are not on the session's one queue in the order they \
         arrived"
    );
    // The clock has not moved, so nothing ran: a session that delivered would
    // have left a line or a fault on the sink first. One read is enough - the
    // first note is the one that says so.
    if let Ok(note) = notes.try_recv() {
        panic!("the sleeping session produced a note before its sleep expired: {note:?}");
    }

    thread
        .set_region_clock(Some(5_000))
        .expect("the drain at the sleep's expiry");
    let says = says_then_settle(&notes, 3);
    let delay = thread
        .region_delay(item)
        .expect("the readout")
        .expect("the session is held");
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");

    assert_eq!(
        says.iter().map(|say| &say.message).collect::<Vec<_>>(),
        [&b"awake"[..], &b"http first"[..], &b"listen hi"[..]],
        "the events did not come out in the order the session queued them"
    );
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        ["STATE_ENTRY", "HTTP_REQUEST", "LISTEN"],
        "the trace is not the three handlers in the order the session posted them"
    );
}

/// The floor holds the second inbound request (Q844a). `llMinEventDelay`
/// sets the floor and arms nothing: the pin's `SetMinEventDelay` stores the
/// milliseconds and clears the deadline only at zero, and `ArmMinDelay` runs
/// at each handler start with the floor that start found
/// (`PhloxExecutionScheduler.cs` 3162-3166 and 3180-3186 at Pin10
/// `7dbaf74dd6`). So the first request runs and arms the deadline, and the
/// next waits for it — the review's repro posted two on a frozen clock and
/// read both handlers at the same timestamp, the post's path dispatching the
/// second without reading the floor. The clock stays at zero here, so a
/// handler that runs is one something released, and the only thing that can
/// release the second is the wake the first's floor armed.
#[test]
fn a_second_inbound_request_waits_out_the_floor() {
    let source = r#"default {
        state_entry() { llMinEventDelay(1.0); }
        http_request(key id, string method, string body) { llSay(0, "http " + body); }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00CA);
    let (sink, notes) = channel_sink();
    thread
        .set_region_clock(Some(0))
        .expect("the clock is frozen at zero");
    thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00AA),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");

    // The floor the script left, and no deadline: `state_entry`'s own handler
    // start found the floor at zero, so it armed nothing (the pin's
    // `ArmMinDelay` reads the floor before the handler runs).
    let delay = wait_delay(&thread, item, |delay| delay.floor_ms == 1_000);
    assert_eq!(
        delay.next_allowed_on, 0,
        "the floor was armed before any handler start ran under it"
    );
    assert_eq!(delay.wakes, 0, "the start armed a wake with nothing held");

    // The first request runs at the frozen zero and arms the deadline its
    // handler start left behind.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000A".to_vec(),
                method: b"POST".to_vec(),
                body: b"one".to_vec(),
            },
        )
        .expect("the first request is under every cap");
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 1_000);
    assert_eq!(delay.wakes, 0, "delivering the first request armed a wake");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http one",
        "the first request did not run at the frozen clock"
    );

    // The second meets the deadline the first armed and queues behind it,
    // with the session's own wake carrying it. Nothing runs while the clock
    // stands still, and the queue readout is where it waits.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000B".to_vec(),
                method: b"POST".to_vec(),
                body: b"two".to_vec(),
            },
        )
        .expect("the second request is under every cap");
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 1);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the queued request moved the deadline it is waiting for"
    );
    let state = thread
        .session_state(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        state.queue,
        ["HTTP_REQUEST"],
        "the held request is not on the session's own queue, under the name the recording spells it"
    );
    let mut reached = false;
    while let Ok(note) = notes.recv_timeout(SETTLE) {
        if !matches!(note, RegionNote::Ran(_)) {
            reached = true;
        }
    }
    assert!(!reached, "the second request ran inside the floor's window");

    // The wake releases it at the deadline, and the release arms nothing:
    // the pin's `DeliverNextQueuedEvent` runs the held event's handler
    // through `DoEvent` and not `StartEvent`, so the deadline stays where
    // the last handler start left it (2189-2216 at Pin10 `7dbaf74dd6`,
    // TB258 and D237). The review's second repro read the third request off
    // this: posted at the same 1,000 ms reading with the clock still there,
    // it ran at 2,000 ms here because the delivery re-armed the floor, where
    // the pin's `MinDelayHolds` reads false at `now == NextEventAllowedOn`
    // (3157-3159) and its `ProcessEventQueue` starts the request at once
    // (1846-1857). What the third's own start then arms is the observation
    // the review asked for in place of the deadline the divergent delivery
    // required.
    thread.set_region_clock(Some(1_000)).expect("the pump runs");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http two",
        "the wake did not deliver the held request at its deadline"
    );
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 0);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the wake's delivery armed a deadline past the wake the pin leaves it at"
    );
    let state = thread
        .session_state(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        state.queue,
        Vec::<&str>::new(),
        "the delivered request stayed queued"
    );

    // The third request, posted at the reading the clock still holds, runs
    // at once: a floor does not hold a start at its own deadline.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000C".to_vec(),
                method: b"POST".to_vec(),
                body: b"three".to_vec(),
            },
        )
        .expect("the third request is under every cap");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http three",
        "the third request waited out a window the pin's floor does not hold"
    );
    // Its own handler start arms the next window, as `StartEvent` does.
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 2_000);
    assert_eq!(
        delay.wakes, 0,
        "the third request's start armed a wake with nothing held"
    );
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        [
            "STATE_ENTRY",
            "HTTP_REQUEST",
            "HTTP_REQUEST",
            "HTTP_REQUEST"
        ],
        "the trace is not the four handlers that ran"
    );
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");
}

/// Two requests queued during a sleep wait out the floor one at a time
/// (Q844a). The review's repro: a one-second floor, two requests posted
/// while the script slept, both confirmed queued, and the clock advanced to
/// 5,000 ms — both handlers ran at that one reading, because the drive
/// handed the queue's head to the executor without reading the deadline.
/// The pin reads the deadline when it takes the queued head, restores the
/// head and arms the wake when the floor still holds it (`TransitionToWait`,
/// `PhloxExecutionScheduler.cs` 1535-1545 at Pin10 `7dbaf74dd6`), so the
/// first starts at 5,000 ms, arms 6,000 ms with it, and the second waits
/// for the wake that deadline carries.
///
/// The sleep is what puts two posts on the queue at once. A post that
/// arrives at an idle session goes through the admission's own floor check,
/// which is the path the review found correct (`Command::PostHttpRequest`)
/// and not the one under test here: both of these arrive while
/// `state_entry` is parked, so neither meets it and the drive's delivery
/// point is the only place the rule can be read.
#[test]
fn two_requests_queued_during_a_sleep_wait_out_the_floor() {
    let source = r#"default {
        state_entry() { llMinEventDelay(1.0); llSleep(5.0); llSay(0, "awake"); }
        http_request(key id, string method, string body) { llSay(0, "http " + body); }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00CB);
    let (sink, notes) = channel_sink();
    thread
        .set_region_clock(Some(0))
        .expect("the clock is frozen at zero");
    thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00AB),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");

    // The floor, and the park the two requests below arrive inside: the
    // heap's earliest wake is the frozen reading plus the sleep's five
    // seconds, and no deadline is armed — `state_entry`'s own handler start
    // found the floor at zero, so it armed nothing.
    let delay = wait_delay(&thread, item, |delay| delay.floor_ms == 1_000);
    assert_eq!(
        delay.next_allowed_on, 0,
        "the floor was armed before any handler start ran under it"
    );
    let state = wait_session(&thread, item, |state| state.runstate == RunState::Sleeping);
    assert_eq!(
        state.wake,
        Some(5_000),
        "the start's sleep is not on the heap at the frozen reading plus its five seconds"
    );

    // Both requests queue behind the park, in arrival order, and neither
    // arms a deadline or a wake of its own: the floor's state is the
    // handler starts' to move.
    for (request_id, body) in [
        ("37333733-0000-4000-8000-00000000000D", "one"),
        ("37333733-0000-4000-8000-00000000000E", "two"),
    ] {
        thread
            .post_http_request(
                item,
                HttpRequestPost {
                    request_id: request_id.as_bytes().to_vec(),
                    method: b"POST".to_vec(),
                    body: body.as_bytes().to_vec(),
                },
            )
            .expect("the request is under every cap");
    }
    let state = wait_session(&thread, item, |state| state.queue.len() == 2);
    assert_eq!(
        state.queue,
        ["HTTP_REQUEST", "HTTP_REQUEST"],
        "the two requests are not on the session's queue in arrival order"
    );
    let delay = thread
        .region_delay(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        delay.wakes, 0,
        "a request queued behind the sleep armed a wake of its own"
    );
    assert_eq!(
        delay.next_allowed_on, 0,
        "a request queued behind the sleep moved the deadline"
    );

    // The sleep's end at 5,000 ms: the parked handler resumes and says, and
    // the first queued request starts under it — the start that arms 6,000
    // ms. The second is still queued, behind the deadline that start left,
    // and the wake carrying it is on the heap.
    thread.set_region_clock(Some(5_000)).expect("the pump runs");
    let says = says_then_settle(&notes, 2);
    assert_eq!(
        &says[0].message, b"awake",
        "the resumed handler did not say at 5,000 ms"
    );
    assert_eq!(
        &says[1].message, b"http one",
        "the first queued request did not start at 5,000 ms"
    );
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 1);
    assert_eq!(
        delay.next_allowed_on, 6_000,
        "the first queued request's start did not arm the second's deadline"
    );
    let state = wait_session(&thread, item, |state| !state.queue.is_empty());
    assert_eq!(
        state.queue,
        ["HTTP_REQUEST"],
        "the second request is not the one still queued"
    );

    // The wake the first start's floor armed releases the second at
    // 6,000 ms, and that release arms nothing, as the delivery above's does.
    thread.set_region_clock(Some(6_000)).expect("the pump runs");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http two",
        "the wake did not release the second request at its deadline"
    );
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 0);
    assert_eq!(
        delay.next_allowed_on, 6_000,
        "the wake's delivery armed a deadline past the wake the pin leaves it at"
    );
    let state = thread
        .session_state(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        state.queue,
        Vec::<&str>::new(),
        "the released request stayed queued"
    );
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        ["STATE_ENTRY", "HTTP_REQUEST", "HTTP_REQUEST"],
        "the trace is not the three handlers that ran"
    );
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");
}

/// A handlerless head keeps the wake's release for the handler behind it
/// (Q844a). The review's repro: a one-second floor, the first inbound request
/// running at the frozen zero and arming 1,000 ms with its own start, then an
/// outbound `http_response` this state has no handler for and a second inbound
/// request behind it. The wake releases the pair at 1,000 ms, and the pin's
/// `DeliverNextQueuedEvent` loops past a head `FindEventHandler` finds no
/// handler for (`PhloxExecutionScheduler.cs` 2196-2204 at Pin10
/// `7dbaf74dd6`): it arms nothing until it starts a handler, and the event it
/// starts is the request behind the drop, run through `DoEvent` and not
/// `StartEvent` (3138-3147). Ferroan spent the wake's release mark on the
/// dropped head instead, so the request's own start armed 2,000 ms and the
/// third request, posted at the 1,000 ms reading the clock still holds, waited
/// out a window the pin's `MinDelayHolds` does not hold — it reads
/// `Clock.Now < NextEventAllowedOn` (3157-3159), false at the deadline.
///
/// The pin never queues the handlerless event at all: its admission discards
/// it at `FindEventHandler`'s null (1811-1813). The posted queue carrying it
/// here is Ferroan's own split from the pin's one queue (P4.6), and the
/// deadline both readings leave is the same one.
///
/// The deadline is read off the trace's length and not off the says: the say
/// leaves inside the drive and the floor folds after it, so a test that read
/// the delay readout on the say would race the fold that moves it.
#[test]
fn a_handlerless_head_keeps_the_wake_release_for_the_next_handler() {
    let source = r#"default {
        state_entry() { llMinEventDelay(1.0); }
        http_request(key id, string method, string body) { llSay(0, "http " + body); }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00CC);
    let (sink, notes) = channel_sink();
    thread
        .set_region_clock(Some(0))
        .expect("the clock is frozen at zero");
    thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00AC),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");

    // The floor the script left and no deadline: `state_entry`'s own handler
    // start found the floor at zero, so it armed nothing.
    let delay = wait_delay(&thread, item, |delay| delay.floor_ms == 1_000);
    assert_eq!(
        delay.next_allowed_on, 0,
        "the floor was armed before any handler start ran under it"
    );

    // The first request runs at the frozen zero and arms the deadline its own
    // start left behind.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000A".to_vec(),
                method: b"POST".to_vec(),
                body: b"one".to_vec(),
            },
        )
        .expect("the first request is under every cap");
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 1_000);
    assert_eq!(
        delay.wakes, 0,
        "delivering the first request armed a wake with nothing held"
    );
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http one",
        "the first request did not run at the frozen clock"
    );

    // The reply this state has no handler for, then the second request behind
    // it. Both wait for the deadline the first armed, on the session's one
    // queue and under the one wake the floor carries.
    thread
        .post_http_response(
            item,
            HttpResponsePost {
                request_id: b"37333733-0000-4000-8000-00000000000B".to_vec(),
                status: 200,
                body: b"reply".to_vec(),
            },
        )
        .expect("the reply is under every cap");
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000C".to_vec(),
                method: b"POST".to_vec(),
                body: b"two".to_vec(),
            },
        )
        .expect("the second request is under every cap");
    let state = wait_session(&thread, item, |state| state.queue.len() == 2);
    assert_eq!(
        state.queue,
        ["HTTP_RESPONSE", "HTTP_REQUEST"],
        "the reply and the request behind it are not on the session's queue in arrival order"
    );
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 1);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the two queued events moved the deadline they are waiting for"
    );

    // The wake at 1,000 ms drops the reply with no handler and delivers the
    // request behind it as the wake's own release, so that start arms nothing
    // and the deadline stays where the first request's start left it. The
    // trace's third line is what says the drop drive and its delivery have
    // both folded.
    thread.set_region_clock(Some(1_000)).expect("the pump runs");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http two",
        "the wake did not deliver the request behind the handlerless head at its deadline"
    );
    let delay = wait_delay(&thread, item, |delay| delay.events.len() == 3);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the handlerless head spent the wake's release and armed a deadline past it"
    );
    assert_eq!(
        delay.wakes, 0,
        "the delivery behind the dropped head armed a wake with nothing held"
    );
    let state = thread
        .session_state(item)
        .expect("the readout")
        .expect("the session is held");
    assert_eq!(
        state.queue,
        Vec::<&str>::new(),
        "the delivered request stayed queued"
    );

    // The third request, posted at the reading the clock still holds, runs at
    // once: a floor does not hold a start at its own deadline.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000D".to_vec(),
                method: b"POST".to_vec(),
                body: b"three".to_vec(),
            },
        )
        .expect("the third request is under every cap");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http three",
        "the third request waited out a window the handlerless head's drop cost it"
    );
    // What that request's own start arms is the observation the review asked
    // for in place of the deadline the divergent delivery required.
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 2_000);
    assert_eq!(
        delay.wakes, 0,
        "the third request's start armed a wake with nothing held"
    );
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        [
            "STATE_ENTRY",
            "HTTP_REQUEST",
            "HTTP_REQUEST",
            "HTTP_REQUEST"
        ],
        "the trace is not the start and the three requests that ran"
    );
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");
}

/// A handlerless head with nothing behind it releases the wake's mark
/// (Q844a). The pin's `DeliverNextQueuedEvent` returns on an empty queue and
/// arms nothing (`PhloxExecutionScheduler.cs` 2196-2198 at Pin10
/// `7dbaf74dd6`), so the request that arrives after the drop meets the
/// deadline the first request armed and its own start arms the next window, as
/// `StartEvent` does (3138-3147). A mark left standing over an empty queue
/// would exempt that start instead — the orphan `clear_session_queues` retires
/// with the queues — so the mark's life ends with the head it was set for,
/// whether that head was delivered or dropped.
#[test]
fn a_handlerless_head_with_nothing_behind_it_arms_the_next_start() {
    let source = r#"default {
        state_entry() { llMinEventDelay(1.0); }
        http_request(key id, string method, string body) { llSay(0, "http " + body); }
    }"#;
    let mut thread = ScriptThread::start().expect("the script thread starts");
    let item = Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00CD);
    let (sink, notes) = channel_sink();
    thread
        .set_region_clock(Some(0))
        .expect("the clock is frozen at zero");
    thread
        .region_start(
            item,
            Uuid::from_u128(0x373_0000_0000_0000_0000_0000_0000_00AD),
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .expect("the start is admitted");

    let delay = wait_delay(&thread, item, |delay| delay.floor_ms == 1_000);
    assert_eq!(
        delay.next_allowed_on, 0,
        "the floor was armed before any handler start ran under it"
    );
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000A".to_vec(),
                method: b"POST".to_vec(),
                body: b"one".to_vec(),
            },
        )
        .expect("the first request is under every cap");
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 1_000);
    assert_eq!(
        delay.wakes, 0,
        "delivering the first request armed a wake with nothing held"
    );
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http one",
        "the first request did not run at the frozen clock"
    );

    // The reply alone: nothing waits behind it, so the wake at the deadline
    // drops it into an empty queue.
    thread
        .post_http_response(
            item,
            HttpResponsePost {
                request_id: b"37333733-0000-4000-8000-00000000000B".to_vec(),
                status: 200,
                body: b"reply".to_vec(),
            },
        )
        .expect("the reply is under every cap");
    let state = wait_session(&thread, item, |state| state.queue.len() == 1);
    assert_eq!(
        state.queue,
        ["HTTP_RESPONSE"],
        "the reply is not the one event the session is holding"
    );
    let delay = wait_delay(&thread, item, |delay| delay.wakes == 1);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the queued reply moved the deadline it is waiting for"
    );

    // The wake at 1,000 ms drops the reply into an empty queue. The trace's
    // two lines — the start and the request that ran before it — are what say
    // that drive has folded, and no handler ran under the deadline it left.
    thread.set_region_clock(Some(1_000)).expect("the pump runs");
    let delay = wait_delay(&thread, item, |delay| delay.events.len() == 2);
    assert_eq!(
        delay.next_allowed_on, 1_000,
        "the dropped reply moved the deadline it was dropped under"
    );
    assert_eq!(
        delay.wakes, 0,
        "the dropped reply left a wake on the heap with nothing held"
    );
    let state = wait_session(&thread, item, |state| state.queue.is_empty());
    assert!(
        state.queue.is_empty(),
        "the dropped reply stayed queued: {:?}",
        state.queue
    );

    // The request that arrives after the drop meets that deadline and arms the
    // window its own start owes, as `StartEvent` does: the release went with
    // the head it was set for.
    thread
        .post_http_request(
            item,
            HttpRequestPost {
                request_id: b"37333733-0000-4000-8000-00000000000C".to_vec(),
                method: b"POST".to_vec(),
                body: b"two".to_vec(),
            },
        )
        .expect("the request is under every cap");
    let says = says_then_settle(&notes, 1);
    assert_eq!(
        &says[0].message, b"http two",
        "the request after the drop did not run at the reading the clock holds"
    );
    let delay = wait_delay(&thread, item, |delay| delay.next_allowed_on == 2_000);
    assert_eq!(
        delay.wakes, 0,
        "the request after the drop armed a wake with nothing held"
    );
    let names: Vec<&str> = delay
        .events
        .iter()
        .map(|(name, ran)| {
            assert!(*ran, "the trace carries a dropped entry");
            name.as_str()
        })
        .collect();
    assert_eq!(
        names,
        ["STATE_ENTRY", "HTTP_REQUEST", "HTTP_REQUEST"],
        "the trace is not the start and the two requests that ran"
    );
    wait_finished(&mut thread, item);
    thread.stop().expect("the thread stops");
}
