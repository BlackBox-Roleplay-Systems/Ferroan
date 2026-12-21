// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The P4.F2.3 list search cases (Q356) against the Phlox recording.
//!
//! The recording is `fixtures/script-oracle/list-search.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin: sixty-nine cases
//! of `llListFindList`, `llListFindListNext` and `llListFindStrided`, each said
//! with `llSay` on channel 0 as the case name and the `(string)` text of the
//! index the search answers. All three compare the elements' .NET `ToString()`
//! text and not the six-digit LSL string `GetLSLStringItem` gives
//! (`LSLList.cs` 437-463 against `LSLSystemAPI.cs` 16241-16299), so the
//! recording carries the cases that tell the two rules apart: an int `1`
//! against a float `1.0` test in both directions, a vector against its own
//! `ToString()` text `"<4, 5, 6>"`, and the same vector against the six-digit
//! text, which answers nothing. Five more carry the rule that one element's
//! text is compared against another element's and nothing carries over: a
//! vector or a rotation asked for as its own text after an element that already
//! matched, on one side or the other, and two of them as a pair, where the
//! second comparison sees the carry-over as well (`docs/found/Q356.md`). The
//! element types with a text of their own are
//! carried too: a key against the dashed text in lower and in upper case and
//! against a key whose first compact byte is a NUL, and NaN and the two
//! infinities against their .NET texts, which the compiler cannot write as
//! literals and so are made at run time. The float text's own boundaries are
//! carried as well — `0.5` and `0.0001` for the fixed rule with nothing before
//! the point, `100000000` for the last decimal exponent it keeps and
//! `1000000000` for the first it does not, which is the only case that reaches
//! the exponent's `+` — because a threshold moved by one would still match a
//! recording that stops short of it. `list-search.lsl` is the script the
//! recording is of, and `list-search-cases.txt` the name and expression of
//! every said line, both from the tool's one case list.
//!
//! The cases are replayed here on the Ferroan engine with the same name and
//! expression, and the said text must match the recording byte for byte. Later
//! tests cover the entries the production path uses: the region start sees one
//! case per function and the three that carry the compare rule, and a quanta
//! session sees the family through `llcompat`
//! with `ll` keeping no search function of its own. The row's two index-wrap
//! edges — the stride step past the top of the int range, and a bound that
//! wraps — die the way the pin's stop does, on both the worker entry and the
//! region path (`docs/found/Q356.md`).
//!
//! `osListFindListNext`, the row's fourth name, is not here: the manager's
//! 8 December note stops the `os*` half of the row until a routing row lands,
//! because the pinned compiler declares no os* name and no Ferroan row routes
//! one to an `ossl` table.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, ExecError, HostSay, RegionNote, RegionSink,
    ScheduleError, ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The routing a region-start test hands the script thread, as the sibling
/// recording tests' own `routing()` does (Q294's argument): no stored
/// choice, on a region with the shipped ini's layout.
fn routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

/// The pin the recordings are of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The pin's fixed window that proves something did not happen
/// (`tools/region-trace-oracle` `Settle`: 200 ms).
const SETTLE: Duration = Duration::from_millis(200);

/// The pin's `IndexOutOfRangeException` message, as the .NET 10 runtime
/// words it (the capture at docs/found/Q415.md, .NET 10.0.114). This is the
/// text the pin's `llListFindStrided` stop carries: its index arithmetic is
/// unchecked (`LSLSystemAPI.cs` 16275-16299, and the pin sets no
/// `CheckForOverflowUnderflow`), so a stride step past the top of the int
/// range or a bound that wraps leaves an index its `src.Data[i + j]` read
/// refuses, and the tick catch stops the script
/// (PhloxExecutionScheduler.cs 1441-1452). The row's recording names no kill
/// case, so neither edge is in `list-search.txt`; the expectation is the
/// message the pin's stop would carry, and the engine reproduces it through
/// the Q336 kill mechanism (docs/found/Q356.md).
const INDEX_OUT_OF_RANGE: &str = "Index was outside the bounds of the array.";

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The pin's recording of the list-search run: one case per said line, the
/// case name and expression from `list-search-cases.txt` beside the recorded
/// bytes.
struct SearchRecording {
    cases: Vec<(&'static str, &'static str, Vec<u8>)>,
}

fn search_recording() -> SearchRecording {
    let text = include_str!("../../../fixtures/script-oracle/list-search.txt");
    let cases = include_str!("../../../fixtures/script-oracle/list-search-cases.txt");
    let script = include_str!("../../../fixtures/script-oracle/list-search.lsl");
    let mut script_hash: Option<String> = None;
    let mut queue: Option<usize> = None;
    let mut said: Vec<(i32, Vec<u8>)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => assert_eq!(
                words.next(),
                Some(PIN),
                "list-search.txt is not the recording at the pin"
            ),
            Some("engine") => assert_eq!(
                words.next(),
                Some("InWorldz.Phlox"),
                "list-search.txt was not recorded on the pinned Phlox engine"
            ),
            Some("script") => script_hash = words.next().map(str::to_owned),
            Some("said") => {
                let channel: i32 = words.next().unwrap().parse().unwrap();
                let bytes = hex_decode(words.next().unwrap());
                assert!(words.next().is_none(), "a said line has extra words");
                said.push((channel, bytes));
            }
            Some("queue") => queue = words.next().and_then(|n| n.parse::<usize>().ok()),
            _ => panic!("unknown line in list-search.txt: {line}"),
        }
    }
    assert_eq!(
        script_hash.as_deref(),
        Some(sha256_hex(script.as_bytes()).as_str()),
        "list-search.txt is not the recording of list-search.lsl"
    );
    assert_eq!(queue, Some(0), "the recording left events in the queue");

    let names: Vec<(&str, &str)> = cases
        .lines()
        .map(|line| {
            line.split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"))
        })
        .collect();
    assert_eq!(names.len(), said.len(), "one recording line per case");
    assert!(!names.is_empty());
    let out = names
        .iter()
        .zip(said.iter())
        .map(|((name, expr), (channel, bytes))| {
            assert_eq!(*channel, 0, "the case {name} was not said on channel 0");
            (*name, *expr, bytes.clone())
        })
        .collect();
    SearchRecording { cases: out }
}

/// Every case, replayed on the Ferroan engine: the default-script run says the
/// recorded text byte for byte. The recording is the pin's, and its own digest
/// (`list-search.sha256`, written by the oracle beside it) covers it, so the
/// comparison is against Phlox's own answers, not a Ferroan round trip.
#[test]
fn the_search_cases_match_the_phlox_recording() {
    let text = include_str!("../../../fixtures/script-oracle/list-search.txt");
    let digest = include_str!("../../../fixtures/script-oracle/list-search.sha256");
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let recording = search_recording();
    let mut worker = ScriptThread::start().unwrap();
    for (name, expr, said) in &recording.cases {
        let source =
            format!("default{{state_entry(){{llSay(0, \"{name} \" + (string)({expr}));}}}}");
        let (run, _) = worker
            .run_script(source.as_bytes(), true)
            .unwrap_or_else(|error| {
                panic!("case {name} did not run on the Ferroan engine: {error:?}")
            });
        assert_eq!(run.channel, 0, "case {name} did not say on channel 0");
        assert_eq!(
            run.message,
            *said,
            "case {name}: Ferroan says {:?}, the Phlox recording says {:?}",
            String::from_utf8_lossy(&run.message),
            String::from_utf8_lossy(said)
        );
    }
    worker.stop().unwrap();
}

/// The region-start entry sees the family too: `populate_start` installs the
/// functions where the production region start runs user LSL. One recorded
/// case per function, the three that carry the row's compare rule — the int
/// against the float test, the vector against its own `ToString()` text, and
/// the vector after an earlier match, whose text the element formatter builds
/// from parts — and the strided guard, said through the start, with the bytes
/// the pin recorded.
#[test]
fn a_region_start_sees_the_phlox_search_values() {
    let recording = search_recording();
    let wanted = [
        "find_int",
        "find_tostring_down",
        "find_tostring_up",
        "find_vector_text",
        "find_vector_after_match",
        "findnext_skips",
        "findstrided_off_multiple",
        "findstrided_test_longer",
    ];
    let selected: Vec<&(&'static str, &'static str, Vec<u8>)> = wanted
        .iter()
        .map(|name| {
            recording
                .cases
                .iter()
                .find(|case| case.0 == *name)
                .unwrap_or_else(|| panic!("the fixture records no {name} case"))
        })
        .collect();
    let mut source = String::from("default\n{\n    state_entry()\n    {\n");
    for (name, expr, _) in &selected {
        source.push_str(&format!(
            "        llSay(0, \"{name} \" + (string)({expr}));\n"
        ));
    }
    source.push_str("    }\n}\n");
    let expected: Vec<HostSay> = selected
        .iter()
        .map(|(_, _, bytes)| HostSay {
            channel: 0,
            message: bytes.clone(),
        })
        .collect();

    let mut worker = ScriptThread::start().unwrap();
    let item = Uuid::from_u128(0x35601);
    let asset = Uuid::from_u128(0x935601);
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let start = worker
        .region_start(
            item,
            asset,
            source.as_bytes(),
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
        )
        .unwrap();
    assert!(start.finished, "the region start did not finish");
    assert!(start.ran_state_entry, "state_entry did not run");
    assert_eq!(start.says, expected, "the says the start recorded");
    match rx.recv_timeout(WAIT) {
        Ok(RegionNote::Says(says)) => {
            assert_eq!(says, expected, "the says the sink was handed")
        }
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    }
    let mut traced = 0;
    while let Ok(note) = rx.recv_timeout(SETTLE) {
        match note {
            RegionNote::Ran(events) => {
                assert!(traced == 0, "the start handed its ran trace over twice");
                traced = events.len();
            }
            other => panic!("a note arrived inside the settle window: {other:?}"),
        }
    }
    assert!(
        traced > 0,
        "state_entry ran, so the drive hands its trace over"
    );
    assert!(
        worker.region_state(item).unwrap().is_some(),
        "the finished start stays held"
    );
    worker.stop().unwrap();
}

/// The five searches the quanta script runs through `llcompat`, by the name of
/// the recorded case whose LSL expression is the same search. The expected
/// index of each line is **read from the recording** rather than written out
/// here, so the quanta environment is pinned to the pin's own answers and not
/// to a prediction made beside the code under test. The agreement is not free:
/// a Luau table holds doubles where an LSL list holds integers, and the two
/// meet only because the pin's compare is the element's text, which renders
/// `1` and `1.0` alike. The quanta environment is the engine's SLua one, so
/// the family reaches it through `llcompat`, and these three functions have no
/// engine counterpart to keep — the engine's two builtin tables carry no
/// `ListFindList`, `ListFindListNext` or `ListFindStrided` entry
/// (`VM/src/lll.cpp` 845-884).
const QUANTA_CASES: [(&str, &str); 5] = [
    (
        "find_small_hit",
        "llcompat.ListFindList({1, 2, 3}, {2}) — the index of the 2",
    ),
    (
        "find_small_miss",
        "llcompat.ListFindList({1, 2, 3}, {9}) — no match",
    ),
    (
        "findnext_offset_one",
        "llcompat.ListFindListNext({1, 2, 1}, {1}, 1) — the offset skips index 0",
    ),
    (
        "findstrided_off_multiple",
        "llcompat.ListFindStrided({1, 2, 3, 4, 5}, {4}, 1, 4, 2) — the walk is 1 and 3",
    ),
    (
        "findstrided_test_longer",
        "llcompat.ListFindStrided({1, 2, 3, 4, 5}, {1, 2}, 0, 4, 1) — a test longer than the stride",
    ),
];

/// The sixth line is the wiring assertion and has no recorded case: in an LSL
/// script `ll` *does* carry the family, so nothing the pin records can say
/// what the quanta environment's `ll` keeps. It must be `nil` — a port that
/// dropped the environment condition and shadowed `ll` would answer a number
/// there — and it is the one expectation here that is not the recording's.
const QUANTA_WIRING: &str = "nil";

/// The index text the recording carries for one case: the recorded bytes after
/// the case name and the space that follows it.
fn recorded_index(recording: &SearchRecording, name: &str) -> String {
    let found = recording
        .cases
        .iter()
        .find(|case| case.0 == name)
        .unwrap_or_else(|| panic!("the fixture records no {name} case"));
    let text = String::from_utf8_lossy(&found.2).into_owned();
    text.split_once(' ')
        .unwrap_or_else(|| panic!("the recorded {name} line carries no index: {text:?}"))
        .1
        .to_owned()
}

/// The quanta entry is the third environment site: `populate_print` installs
/// the family where `begin_script` and `run_quanta` build their environment
/// (the same setup the default-script run uses, Q336), and this test is what
/// keeps that wiring falsifiable — without it, deleting the call would leave
/// the suite green. The script is Luau, not LSL: bare statements and no vector
/// or rotation literal, and every print wrapped in `tostring` — the quanta
/// print record takes strings only. The recording's `(string)` text is the LSL
/// replay's job; this test's is the wiring, and the five indices it asserts are
/// the recording's own (`QUANTA_CASES`), so nothing here is a value read off
/// the code under test. The sixth line is the one expectation that is not: it
/// asserts what the pin cannot record, that `ll` keeps nothing.
#[test]
fn a_quanta_session_sees_the_phlox_search_values() {
    let source = b"print(tostring(llcompat.ListFindList({1, 2, 3}, {2})))\n\
                   print(tostring(llcompat.ListFindList({1, 2, 3}, {9})))\n\
                   print(tostring(llcompat.ListFindListNext({1, 2, 1}, {1}, 1)))\n\
                   print(tostring(llcompat.ListFindStrided({1, 2, 3, 4, 5}, {4}, 1, 4, 2)))\n\
                   print(tostring(llcompat.ListFindStrided({1, 2, 3, 4, 5}, {1, 2}, 0, 4, 1)))\n\
                   print(tostring(ll.ListFindList))\n";
    let mut worker = ScriptThread::start().unwrap();

    // The scheduled entry, resumed until it finishes.
    let mut slice = worker.begin_script(1, source, 0.001, 1.0).unwrap();
    let mut steps = 0;
    while slice.status == 1 && steps < 64 {
        slice = worker.resume_script(1).unwrap();
        steps += 1;
    }
    assert_eq!(
        slice.status, 0,
        "the script did not finish: {}",
        slice.printed
    );
    let recording = search_recording();
    let expected: Vec<String> = QUANTA_CASES
        .iter()
        .map(|(name, _)| recorded_index(&recording, name))
        .chain([QUANTA_WIRING.to_owned()])
        .collect();
    let lines: Vec<&str> = slice.printed.lines().collect();
    assert_eq!(lines.len(), expected.len(), "printed: {:?}", slice.printed);
    for (i, (name, what)) in QUANTA_CASES.iter().enumerate() {
        assert_eq!(
            lines[i], expected[i],
            "{name}: {what}: printed {:?}",
            slice.printed
        );
    }
    assert_eq!(
        lines[QUANTA_CASES.len()],
        QUANTA_WIRING,
        "ll.ListFindList: the engine's own table printed {:?}",
        slice.printed
    );

    // The one-shot entry, the same source.
    let run = worker.run_quanta(source, 0.001, 1.0).unwrap();
    assert_eq!(
        run.first_status, 0,
        "the quanta run did not finish: {}",
        run.printed
    );
    let lines: Vec<&str> = run.printed.lines().collect();
    assert_eq!(lines.len(), expected.len(), "printed: {:?}", run.printed);
    for (i, (name, what)) in QUANTA_CASES.iter().enumerate() {
        assert_eq!(
            lines[i], expected[i],
            "{name}: {what}: printed {:?}",
            run.printed
        );
    }
    assert_eq!(
        lines[QUANTA_CASES.len()],
        QUANTA_WIRING,
        "ll.ListFindList: the engine's own table printed {:?}",
        run.printed
    );
    worker.stop().unwrap();
}

/// The row's two index-wrap edges, on both entries. The pin's index arithmetic
/// is unchecked int32 (`LSLSystemAPI.cs` 16285-16288: the loop condition
/// `i <= end - test.Length + 1` and the step `i += stride`, with no
/// `CheckForOverflowUnderflow` anywhere in the pin), so a start near the top
/// of the int range with a wide stride wraps the step negative, and an end
/// near the bottom with a test long enough wraps the bound past the top.
/// Either way the next `src.Data[i + j]` read is out of range, throws
/// `IndexOutOfRangeException`, and the tick catch stops the script
/// (PhloxExecutionScheduler.cs 1441-1452). A port that kept the walk in
/// a wider type would answer -1 for both and never stop.
///
/// The first edge is `[1, 2, 3, 4]` with the test `[9]`, start 3, end 3 and
/// the widest stride: the bound is 3, index 3 compares and does not match, and
/// `3 + 2147483647` wraps to -2147483646. The second is five elements with a
/// seven-element test, start 0 and the narrowest integer as the end: the bound
/// `-2147483643 - 7 + 1` wraps to 2147483647, so index 0 is admitted and reads
/// seven elements of a five-element list.
#[test]
fn the_strided_index_wrap_stops_matches_the_pin() {
    let edges: [(&str, &[u8]); 2] = [
        (
            "the stride step",
            b"default\n{\n    state_entry()\n    {\n        llSay(0, \"before\");\n        llListFindStrided([1, 2, 3, 4], [9], 3, 3, 2147483647);\n        llSay(0, \"after\");\n    }\n}\n",
        ),
        (
            "the bound",
            b"default\n{\n    state_entry()\n    {\n        llSay(0, \"before\");\n        llListFindStrided([1, 2, 3, 4, 5], [0, 1, 2, 3, 4, 5, 6], 0, -2147483648, 2147483647);\n        llSay(0, \"after\");\n    }\n}\n",
        ),
    ];
    for (edge, source) in edges {
        let mut worker = ScriptThread::start().unwrap();

        // The worker entry: the engine's message, and no say back — the run
        // died before it could answer.
        match worker.run_script(source, true) {
            Err(ExecError::Engine(message)) => assert_eq!(
                message, INDEX_OUT_OF_RANGE,
                "{edge}: the default-script run does not carry the pin's message"
            ),
            Ok((say, _)) => panic!(
                "{edge}: the default-script run survived the kill: channel {} message {:?}",
                say.channel,
                String::from_utf8_lossy(&say.message)
            ),
            Err(other) => panic!("{edge}: the default-script run refused: {other}"),
        }

        // The region path: the pin's stop, in the pin's order.
        let item = Uuid::from_u128(0x35602);
        let asset = Uuid::from_u128(0x935602);
        let (tx, rx) = mpsc::channel::<RegionNote>();
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        match worker.region_start(
            item,
            asset,
            source,
            CHANGED_REGION_START,
            true,
            sink,
            routing(),
            None,
        ) {
            Err(ScheduleError::Engine(message)) => assert_eq!(
                message, INDEX_OUT_OF_RANGE,
                "{edge}: the start's answer is not the pin's termination reason"
            ),
            Ok(start) => panic!("{edge}: the killed start returned: {start:?}"),
            Err(other) => panic!("{edge}: the killed start refused: {other}"),
        }
        match rx.recv_timeout(WAIT) {
            Ok(RegionNote::Says(says)) => assert_eq!(
                says,
                vec![HostSay {
                    channel: 0,
                    message: b"before".to_vec(),
                }],
                "{edge}: the say before the kill"
            ),
            Ok(other) => panic!("{edge}: the first note is not the say before the kill: {other:?}"),
            Err(error) => panic!("{edge}: no say note arrived: {error}"),
        }
        let shout = format!(
            "Script error: Script {asset} encountered a problem and was stopped: {INDEX_OUT_OF_RANGE}"
        );
        match rx.recv_timeout(WAIT) {
            Ok(RegionNote::Says(says)) => assert_eq!(
                says,
                vec![HostSay {
                    channel: DEBUG_CHANNEL,
                    message: shout.into_bytes(),
                }],
                "{edge}: the shout is not the pin's stop shout"
            ),
            Ok(other) => panic!("{edge}: the shout note is not a say: {other:?}"),
            Err(error) => panic!("{edge}: no shout note arrived: {error}"),
        }
        match rx.recv_timeout(WAIT) {
            Ok(RegionNote::Killed { message }) => assert_eq!(
                message, INDEX_OUT_OF_RANGE,
                "{edge}: the kill note is not the pin's termination reason"
            ),
            Ok(other) => panic!("{edge}: the third note is not the kill: {other:?}"),
            Err(error) => panic!("{edge}: no kill note arrived: {error}"),
        }
        if let Ok(note) = rx.recv_timeout(SETTLE) {
            panic!("{edge}: a note arrived after the kill: {note:?}");
        }
        assert!(
            worker.region_state(item).unwrap().is_none(),
            "{edge}: the killed script is still held"
        );
        worker.stop().unwrap();
    }
}
