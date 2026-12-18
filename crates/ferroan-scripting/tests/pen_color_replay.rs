// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q432d's worked example for need 3 — the pen-colour recording against the
//! pin: `fixtures/script-oracle/pen-color.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! patched engine through the region start — the production path for a loaded
//! prim's scripts, and the one that carries the bindings the region-start
//! environment installs.
//!
//! The recording holds one section, `forms`, the three `osSetPenColor`
//! forms in one script: the colour-name form, the two-argument vector form —
//! the pin's delegate to the alpha form with 1.0, at the pin's own test
//! colour — the truncation-discriminating alpha (`0.5` answers `7F`, the
//! truncation of 127.5 and not its rounding, and the `thirds` case's 0.3 and
//! 0.7 answer the two halves of that question for themselves), and the two
//! ends of the helper's range. Every fact is the function's own return
//! value: each case says its result beside its name on channel 0, so the said
//! bytes are the whole compare, and the recording's `script` line ties the
//! section to its own source's hash.
//!
//! The two gate probes beside the replay carry what the recording cannot:
//! the pin's bodies open with the bare `OsslCheck()` (the master switch
//! alone), so the name form's own line and the alpha form's — the line the
//! vector form's delegation lands on — each answer the pin's stop with
//! `AllowOSFunctions = false`, the text the pin's own throws carry (the
//! upstream `funtions` spelling and all). A third probe carries the one fact
//! no recorded case reaches: an alpha past the float range, which the pin's
//! marshalling narrows to an infinity and the helper's upper clamp answers
//! `FF` rather than refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, mpsc};
use std::time::Duration;

use ferroan_config::Config;
use ferroan_scripting::{
    CHANGED_REGION_START, DEBUG_CHANNEL, EngineLayout, HostSay, OsslGate, RanEvent, RegionNote,
    RegionSink, ScheduleError, ScriptThread, StartRouting,
};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest a test waits for the script thread's scheduler loop.
const WAIT: Duration = Duration::from_secs(30);

/// The window that proves nothing more arrived.
const SETTLE: Duration = Duration::from_millis(500);

/// The rezzed script's item id per run — the section replay and the two
/// gate probes each carry their own — and the probes' assets, all distinct
/// from every other test's and from Q432d's draw block.
const ITEM_FORMS: u128 = 0x432d_0046;
const ITEM_NAME_GATED: u128 = 0x432d_0047;
const ITEM_ALPHA_GATED: u128 = 0x432d_0048;
const ITEM_ALPHA_HUGE: u128 = 0x432d_0049;
const ASSET_NAME_GATED: u128 = 0x432d_0054;
const ASSET_ALPHA_GATED: u128 = 0x432d_0055;

/// The pin's master-switch text, verbatim (`OsslGate.cs` 115-119).
const DENIAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The recorded section: its name, engine, script hash, the said bytes in
/// case order and the queue the run left.
struct PenSection {
    name: String,
    engine: String,
    script: String,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// The section's script source and case list.
struct PenScript {
    source: &'static str,
    cases: Vec<(String, String)>,
    hash: String,
}

fn pen_recording() -> (PenSection, PenScript) {
    let text = include_str!("../../../fixtures/script-oracle/pen-color.txt");
    let digest = include_str!("../../../fixtures/script-oracle/pen-color.sha256");
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let source = include_str!("../../../fixtures/script-oracle/pen-color.lsl");
    let cases: Vec<(String, String)> =
        include_str!("../../../fixtures/script-oracle/pen-color-cases.txt")
            .lines()
            .map(|line| {
                let (case, expr) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (case.to_owned(), expr.to_owned())
            })
            .collect();
    assert!(!cases.is_empty(), "the case list is empty");
    let script = PenScript {
        source,
        cases,
        hash: sha256_hex(source.as_bytes()),
    };

    let mut sections: Vec<PenSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let kind = words
            .next()
            .unwrap_or_else(|| panic!("an empty line in pen-color.txt"));
        match kind {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(PIN),
                    "pen-color.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                let name = one_word(&mut words, "a section name", line);
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(PenSection {
                    name,
                    engine: String::new(),
                    script: String::new(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            "engine" => {
                let engine = one_word(&mut words, "an engine name", line);
                assert!(words.next().is_none(), "an engine line has extra words");
                sections.last_mut().expect("parse checked").engine = engine;
            }
            "script" => {
                let hash = one_word(&mut words, "a script hash", line);
                assert!(words.next().is_none(), "a script line has extra words");
                sections.last_mut().expect("parse checked").script = hash;
            }
            "said" => {
                let channel: i32 = one_word(&mut words, "a said channel", line)
                    .parse()
                    .unwrap_or_else(|error| {
                        panic!("the said channel is not a number ({error}): {line}")
                    });
                let bytes = hex_decode(&one_word(&mut words, "a said hex", line));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                sections.last_mut().expect("parse checked").says.push(bytes);
            }
            "queue" => {
                let count: usize = one_word(&mut words, "a queue count", line)
                    .parse()
                    .unwrap_or_else(|error| {
                        panic!("the queue count is not a number ({error}): {line}")
                    });
                assert!(words.next().is_none(), "a queue line has extra words");
                sections.last_mut().expect("parse checked").queue = Some(count);
            }
            other => panic!("unknown line in pen-color.txt: {other}"),
        }
    }

    assert_eq!(sections.len(), 1, "the recording holds not the one section");
    let section = sections.pop().expect("one section parsed");
    assert_eq!(
        section.name, "forms",
        "the section is not the forms section"
    );
    assert_eq!(
        section.engine, "InWorldz.Phlox",
        "the section was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        section.script, script.hash,
        "the section is not the recording of its own script"
    );
    assert_eq!(
        section.says.len(),
        script.cases.len(),
        "the section recorded {} says for {} cases",
        section.says.len(),
        script.cases.len()
    );
    assert_eq!(
        section.queue,
        Some(0),
        "the section left events in the queue"
    );
    (section, script)
}

fn one_word(words: &mut std::str::Split<'_, char>, what: &str, line: &str) -> String {
    words
        .next()
        .unwrap_or_else(|| panic!("{what} is missing from: {line}"))
        .to_owned()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
                .unwrap_or_else(|error| panic!("a hex byte is invalid ({error})"))
        })
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn gate(ini: &str) -> Arc<OsslGate> {
    Arc::new(
        OsslGate::new(&Config::parse(ini).expect("the [OSSL] text parses"))
            .expect("the gate reads"),
    )
}

/// The notes one region start leaves, until the sink is quiet.
fn notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let mut out = Vec::new();
    let mut wait = WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        out.push(note);
        wait = SETTLE;
    }
    out
}

fn says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// The routing a region-start test hands the script thread, as the
/// script thread's own tests do.
fn test_routing() -> StartRouting {
    StartRouting {
        object: Uuid::nil(),
        flags: 0,
        layout: EngineLayout::from_region("InWorldz.Phlox", true, true),
    }
}

fn start(
    worker: &ScriptThread,
    item: u128,
    asset: Uuid,
    source: &[u8],
) -> (Result<(), ScheduleError>, Vec<RegionNote>) {
    let (tx, rx) = mpsc::channel::<RegionNote>();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let result = worker
        .region_start(
            Uuid::from_u128(item),
            asset,
            source,
            CHANGED_REGION_START,
            true,
            sink,
            test_routing(),
            None,
        )
        .map(|_| ());
    (result, notes(&rx))
}

fn debug_say(text: &str) -> HostSay {
    HostSay {
        channel: DEBUG_CHANNEL,
        message: text.as_bytes().to_vec(),
    }
}

/// The forms section's replay: the recording's script on the patched engine,
/// its said lines against the pin's byte for byte, each named by its case,
/// and the run's notes carrying nothing but the state entry's say — the
/// pen-colour calls post no event and answer no fault.
#[test]
fn the_forms_section_matches_the_phlox_recording() {
    let (section, script) = pen_recording();
    let mut worker = ScriptThread::start().unwrap();
    let (result, notes) = start(&worker, ITEM_FORMS, Uuid::nil(), script.source.as_bytes());
    result.unwrap();
    let got = says(&notes);
    assert_eq!(
        got.len(),
        section.says.len(),
        "the forms section said {} lines, the pin recorded {}",
        got.len(),
        section.says.len()
    );
    for (((case, _expr), say), want) in script.cases.iter().zip(&got).zip(&section.says) {
        assert_eq!(say.channel, 0, "the case {case} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {case}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    assert_eq!(
        notes
            .iter()
            .filter_map(|note| match note {
                RegionNote::Ran(events) => Some(events.clone()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![vec![(RanEvent::StateEntry, true)]],
        "the forms section's ran events are not the state entry alone, completed"
    );
    assert!(
        notes
            .iter()
            .all(|note| matches!(note, RegionNote::Says(_) | RegionNote::Ran(_))),
        "the forms section did not go on quietly: {notes:?}"
    );
    worker.stop().unwrap();
}

/// The name form's own gate line: the pin's body throws on the master
/// switch off and `TerminateWithError` stops the script, so the start
/// answers the gate's text and the kill shout carries it beside the asset.
#[test]
fn the_gate_stops_the_name_form() {
    let source = b"default\n{\n    state_entry()\n    {\n        string t = osSetPenColor(\"base \", \"Red\");\n        llSay(0, \"after \" + t);\n    }\n}\n";
    let asset = Uuid::from_u128(ASSET_NAME_GATED);
    let mut worker = ScriptThread::start().unwrap();
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = false\n"))
        .unwrap();
    let (result, notes) = start(&worker, ITEM_NAME_GATED, asset, source);
    assert_eq!(result, Err(ScheduleError::Engine(DENIAL.to_owned())));
    assert_eq!(
        says(&notes),
        [debug_say(&format!(
            "Script error: Script {asset} encountered a problem and was stopped: {DENIAL}"
        ))],
        "the name form's kill shout is not the pin's: {notes:?}"
    );
    assert!(
        matches!(notes.last(), Some(RegionNote::Killed { message }) if message == DENIAL),
        "the last note is not the pin's stop: {notes:?}"
    );
    worker.stop().unwrap();
}

/// The alpha form's gate line — the one the vector form's delegation lands
/// on, so this probe covers the pair: the delegate carries no check of its
/// own, as the pin's body carries none.
#[test]
fn the_gate_stops_the_alpha_form() {
    let source = b"default\n{\n    state_entry()\n    {\n        string t = osSetPenColor(\"a \", <0.5, 0, 0>, 0.5);\n        llSay(0, \"after \" + t);\n    }\n}\n";
    let asset = Uuid::from_u128(ASSET_ALPHA_GATED);
    let mut worker = ScriptThread::start().unwrap();
    worker
        .set_ossl_gate(gate("[OSSL]\nAllowOSFunctions = false\n"))
        .unwrap();
    let (result, notes) = start(&worker, ITEM_ALPHA_GATED, asset, source);
    assert_eq!(result, Err(ScheduleError::Engine(DENIAL.to_owned())));
    assert_eq!(
        says(&notes),
        [debug_say(&format!(
            "Script error: Script {asset} encountered a problem and was stopped: {DENIAL}"
        ))],
        "the alpha form's kill shout is not the pin's: {notes:?}"
    );
    assert!(
        matches!(notes.last(), Some(RegionNote::Killed { message }) if message == DENIAL),
        "the last note is not the pin's stop: {notes:?}"
    );
    worker.stop().unwrap();
}

/// An alpha past the float range answers the pin's infinity's byte instead of
/// stopping the script. The pin narrows the script's number through
/// `Convert.ToSingle` — the fall-through arm of `ConvToFloat`
/// (`InWorldz.Phlox/Glue/SyscallShim.cs` 65-72, the same fall-through as
/// `InWorldz.Phlox/VM/Interpreter.Actions.cs` 51-58) — and measured on
/// .NET 10.0.15 that conversion answers `Infinity` for `1e300` where
/// `Convert.ToInt32(1e300)` throws `OverflowException`: the float path does
/// not refuse what the integer path does. `Utils.FloatZeroOneToByte`'s upper
/// clamp (`val >= 1.0f`) then answers 255, so the alpha form answers
/// `dPenColor FF000000; ` — the colour's own three bytes from the recording's
/// zero component — and the script goes on.
///
/// The bridge's narrowing (`narrow_to_float`, `executor.cpp`) answers the
/// same infinity the pin answers, so this line is the pin's; a bridge that
/// refused the value instead — the first-pass review's own suggestion, and
/// the reading the integer path's refusal invites — stops the script here and
/// this test goes red on it. What no binding can show is the other choice the
/// narrowing has between the two edges: the clamp answers 255 for an infinity
/// and for `FLT_MAX` alike (measured on the same runtime), so the recording
/// cannot tell them apart and the probe in [docs/found/Q432d.md](../../../docs/found/Q432d.md)
/// carries the infinity half and this test the byte.
#[test]
fn an_alpha_past_the_float_range_answers_the_clamps_byte() {
    let source = b"default\n{\n    state_entry()\n    {\n        string t = osSetPenColor(\"d\", <0, 0, 0>, 1e300);\n        llSay(0, t);\n    }\n}\n";
    let mut worker = ScriptThread::start().unwrap();
    let (result, notes) = start(&worker, ITEM_ALPHA_HUGE, Uuid::nil(), source);
    result.unwrap();
    let got = says(&notes);
    assert_eq!(
        got.len(),
        1,
        "the out-of-range alpha did not say exactly one line: {notes:?}"
    );
    assert_eq!(got[0].channel, 0, "the alpha case did not say on channel 0");
    assert_eq!(
        got[0].message,
        b"dPenColor FF000000; ".to_vec(),
        "the out-of-range alpha is not the byte the pin's infinity answers: {notes:?}"
    );
    assert!(
        notes
            .iter()
            .all(|note| matches!(note, RegionNote::Says(_) | RegionNote::Ran(_))),
        "the run did not go on quietly: {notes:?}"
    );
    worker.stop().unwrap();
}
