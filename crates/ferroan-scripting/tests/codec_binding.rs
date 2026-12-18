// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.F1.14's `iwStringCodec` through the engine (Q349) against the pin's
//! recording.
//!
//! `fixtures/script-oracle/stringcodec.txt` calls the pin's
//! `LSLSystemAPI.iwStringCodec` directly on a loaded script's API object, which
//! proves the port but not the wiring: a script calling the name on Ferroan
//! reached nothing until this row bound it. `fixtures/script-oracle/codec-binding.txt`
//! is the other half, written by `tools/script-oracle` from a real Phlox engine
//! at the pin running `codec-binding.lsl` — a script that calls `iwStringCodec`
//! the way a script calls it. This file replays that source, and the sleep
//! script beside it, on the Ferroan engine and holds the recording's chat, its
//! termination and its sleep against what the engine answers.
//!
//! The four kinds of case the review's FIX named are all in the fifteen: a
//! result (`b16-encode`, `b64-decode`, `uuid-validate-pass`,
//! `b4k-validate-invalid`, `inp-codec-string`), a caught shout (`param-*`,
//! `unknown-codec`, `empty-codec` and `two-pair-last-wins`, whose DEBUG_CHANNEL
//! line comes immediately before the empty say), a throw that stops the script
//! (`codec-throw-kills`, last in the source because the pin stops it there), and
//! a length sleep (`sleepcase`, in its own drive under a frozen clock, because a
//! script that really parks for 50 ms cannot be measured by a drive that pumps
//! to the end).
//!
//! The six `param-*` cases are the ones no other recording reaches: each puts an
//! item type in the value slot of an `input codec` pair, so the codec lowers it,
//! finds `HasCodec` false and shouts it back, and the shout carries the text
//! `GetLSLStringItem` (`InWorldz.Phlox/Types/LSLList.cs` 437-464 at Pin10) made
//! of that item. The recording holds what each renders to — `7` for the integer,
//! `1.500000` for the float, `0f8b4c9a-1234-5678-9abc-def012345678` for the key,
//! `<1.500000, 2.000000, -3.000000>` for the vector and
//! `<0.000000, 0.000000, 0.000000, 1.000000>` for the rotation, which the pin
//! stores as a quaternion and not as a four-component vector — and this file
//! names the last four off the engine's own chat rather than off the recording
//! alone, so a wrong rendering is a named failure and not a byte count. A port
//! that converted only the string and the integer, the gap the FIX named,
//! answers a different text for all four and does not match here.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use ferroan_scripting::{DEBUG_CHANNEL, ExecError, ScriptThread};
use sha2::{Digest, Sha256};

/// The pin the recording is of (`docs/REFERENCES.md`, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/script-oracle")
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name))
        .unwrap_or_else(|error| panic!("cannot read {name}: {error}"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One recorded `said` line: the channel and the message's UTF-8 bytes.
#[derive(Clone)]
struct Said {
    channel: i64,
    message: Vec<u8>,
}

/// The recording, parsed. Every field the tool wrote is read here and compared,
/// so a line the tool stops writing fails this walk rather than passing unseen.
struct Recording {
    engine: String,
    script: String,
    cases: Vec<(i64, String, String)>,
    said: Vec<Said>,
    status: String,
    on_run_queue: String,
    sleepscript: String,
    sleep_ms: i64,
    sleep_state: String,
    /// The pin's per-script event queue after the kill. Ferroan's default-script run has no
    /// event queue to compare it against — `tests/int_conv.rs` holds the region path's — so
    /// the test reads it and asserts it is a number, and does not pretend to compare it.
    queue: i64,
}

fn terminated(status: &str) -> Option<&str> {
    status.split_once("terminated=").map(|(_, rest)| rest)
}

fn recording() -> Recording {
    let text = String::from_utf8(read("codec-binding.txt")).expect("the recording is UTF-8");
    let digest = String::from_utf8(read("codec-binding.sha256"))
        .expect("the digest is UTF-8")
        .trim()
        .to_owned();
    assert_eq!(
        sha256_hex(&read("codec-binding.txt")),
        digest,
        "codec-binding.txt does not match codec-binding.sha256"
    );

    let mut engine = None;
    let mut script = None;
    let mut cases = Vec::new();
    let mut said = Vec::new();
    let mut status = None;
    let mut on_run_queue = None;
    let mut sleepscript = None;
    let mut sleep_ms = None;
    let mut sleep_state = None;
    let mut queue = None;
    for (number, line) in text.lines().enumerate() {
        let where_ = format!("line {}", number + 1);
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["pin", revision] => {
                assert_eq!(*revision, PIN, "{where_}: the recording is of another pin")
            }
            ["engine", name] => engine = Some((*name).to_owned()),
            ["script", hash] => script = Some((*hash).to_owned()),
            ["case", n, name, kind] => cases.push((
                n.parse()
                    .unwrap_or_else(|error| panic!("{where_}: bad case number: {error}")),
                (*name).to_owned(),
                (*kind).to_owned(),
            )),
            ["said", channel, hex] => said.push(Said {
                channel: channel
                    .parse()
                    .unwrap_or_else(|error| panic!("{where_}: bad channel: {error}")),
                message: hex_bytes(hex).unwrap_or_else(|error| panic!("{where_}: {error}")),
            }),
            ["status", ..] => status = Some(line["status ".len()..].to_owned()),
            ["on-run-queue", value] => on_run_queue = Some((*value).to_owned()),
            ["sleepscript", hash] => sleepscript = Some((*hash).to_owned()),
            ["sleepcase", _, _, ms, state] => {
                sleep_ms = Some(
                    ms.parse()
                        .unwrap_or_else(|error| panic!("{where_}: bad sleep: {error}")),
                );
                sleep_state = Some((*state).to_owned());
            }
            ["queue", count] => {
                queue = Some(
                    count
                        .parse()
                        .unwrap_or_else(|error| panic!("{where_}: bad queue count: {error}")),
                )
            }
            [] => {}
            _ => panic!("{where_}: the recording holds a line this walk does not read: {line:?}"),
        }
    }
    Recording {
        engine: engine.expect("the recording names no engine"),
        script: script.expect("the recording names no script hash"),
        cases,
        said,
        status: status.expect("the recording holds no status"),
        on_run_queue: on_run_queue.expect("the recording holds no run-queue state"),
        sleepscript: sleepscript.expect("the recording names no sleep script hash"),
        sleep_ms: sleep_ms.expect("the recording holds no sleep"),
        sleep_state: sleep_state.expect("the recording holds no sleep state"),
        queue: queue.expect("the recording holds no queue count"),
    }
}

/// One recorded hex payload, as UTF-16LE bytes.
///
/// `codec-binding.txt` writes an empty payload as the empty string and not as
/// the `-` marker `stringcodec.txt` uses, and `tools/script-oracle`'s `Hex`
/// cannot produce a marker: it is `Convert.ToHexString` in lower case, which
/// has nothing to write for no bytes. So there is no arm here for one, and a
/// payload of an odd length reports the value it was given rather than only
/// its length, which is what a marker would look like.
fn hex_bytes(hex: &str) -> Result<Vec<u8>, String> {
    if !hex.len().is_multiple_of(2) {
        return Err(format!("odd hex length {} for {hex:?}", hex.len()));
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    for pair in bytes.chunks(2) {
        let digit = |c: u8| -> Result<u8, String> {
            match c {
                b'0'..=b'9' => Ok(c - b'0'),
                b'a'..=b'f' => Ok(c - b'a' + 10),
                _ => Err(format!("not hex: {}", String::from_utf8_lossy(pair))),
            }
        };
        out.push((digit(pair[0])? << 4) | digit(pair[1])?);
    }
    Ok(out)
}

/// The run the recording is of, on the Ferroan engine.
fn run(source: &[u8], name: &str) -> ferroan_scripting::HostScriptRun {
    let worker = ScriptThread::start().unwrap();
    match worker.run_script_says(source, true) {
        Ok(run) => run,
        Err(ExecError::Compile(message)) => {
            panic!(
                "{name} was refused at compile, so the binding or the declaration is out: {message}"
            )
        }
        Err(other) => panic!("{name} failed another way: {other:?}"),
    }
}

/// The recording's header and both script hashes: the source this test runs is
/// the source the pin's engine ran, byte for byte.
#[test]
fn the_recording_is_of_the_pin_and_of_these_scripts() {
    let recording = recording();
    assert_eq!(
        recording.engine, "InWorldz.Phlox",
        "the recording's engine is not the pin's"
    );
    assert_eq!(
        recording.script,
        sha256_hex(&read("codec-binding.lsl")),
        "codec-binding.lsl is not the source the recording is of"
    );
    assert_eq!(
        recording.sleepscript,
        sha256_hex(&read("codec-binding-sleep.lsl")),
        "codec-binding-sleep.lsl is not the source the sleep recording is of"
    );
    assert_eq!(
        recording.cases.len(),
        15,
        "the recording holds {} cases, not the fifteen the row names",
        recording.cases.len()
    );
    assert_eq!(
        recording.on_run_queue, "false",
        "the dead script is still on the run queue"
    );
    assert_eq!(
        recording.queue, 0,
        "the pin's script was still holding a queued event after the kill"
    );
    let terminated = terminated(&recording.status).unwrap_or_else(|| {
        panic!(
            "the recording's status names no termination: {}",
            recording.status
        )
    });
    assert_eq!(
        terminated, "Additional non-parsable characters are at the end of the string.",
        "the recorded termination is not the Convert.ToByte text the golden vectors carry"
    );
    assert!(
        recording.status.contains("RunState=Killed")
            && recording.status.contains("GeneralEnable=False"),
        "the recorded status is not the pin's dead script: {}",
        recording.status
    );
}

/// Every case's name, kind and number, in the order the source runs them: the
/// six item types the FIX named are the ones no other recording reaches, and a
/// case the tool stopped writing would leave the walk below comparing less than
/// the row names.
#[test]
fn the_cases_are_the_ones_the_row_names() {
    let recording = recording();
    let expected = [
        (1, "b16-encode", "result"),
        (2, "b64-decode", "result"),
        (3, "uuid-validate-pass", "result"),
        (4, "b4k-validate-invalid", "result"),
        (5, "inp-codec-string", "result"),
        (6, "param-string", "shout"),
        (7, "param-int", "shout"),
        (8, "param-float", "shout"),
        (9, "param-key", "shout"),
        (10, "param-vector", "shout"),
        (11, "param-rotation", "shout"),
        (12, "unknown-codec", "shout"),
        (13, "empty-codec", "shout"),
        (14, "two-pair-last-wins", "shout"),
        (15, "codec-throw-kills", "kill"),
    ];
    let got: Vec<(i64, String, String)> = recording
        .cases
        .iter()
        .map(|(n, name, kind)| (*n, name.clone(), kind.clone()))
        .collect();
    assert_eq!(got.len(), expected.len(), "the case count moved");
    for (index, (number, name, kind)) in expected.into_iter().enumerate() {
        let (got_number, got_name, got_kind) = &got[index];
        assert_eq!(
            (*got_number, got_name.as_str(), got_kind.as_str()),
            (number, name, kind),
            "case {} is not the one the row names",
            number
        );
    }
    // The shout cases are the ones whose answer the codec's LSLError empties,
    // and each of them carries its DEBUG_CHANNEL line immediately before its
    // say, as the tool asserts and the recording holds.
    let shouted = recording
        .cases
        .iter()
        .filter(|(_, _, kind)| kind == "shout")
        .count();
    let debug_lines = recording
        .said
        .iter()
        .filter(|line| line.channel == i64::from(DEBUG_CHANNEL))
        .count();
    assert_eq!(
        debug_lines,
        shouted + 1,
        "{} DEBUG_CHANNEL lines for {} shouting cases and the kill",
        debug_lines,
        shouted
    );
    for line in &recording.said {
        if line.channel == i64::from(DEBUG_CHANNEL) {
            let text = String::from_utf8_lossy(&line.message);
            assert!(
                text.starts_with("Script error: "),
                "the DEBUG_CHANNEL line is not a ShoutError line: {text:?}"
            );
        } else {
            assert_eq!(
                line.channel, 0,
                "a say on a channel neither the case nor the debug one"
            );
        }
    }
}

/// The result, shout and kill cases through the engine: the recording's chat in
/// order, the same bytes, and the termination the pin recorded.
#[test]
fn the_engine_answers_every_recorded_case() {
    let recording = recording();
    let source = read("codec-binding.lsl");
    let run = run(&source, "the codec binding script");
    // The review's FIX named the host's shout and its 15 ms pause as the two
    // effects only a bound call can show, and the pause has a capture of its
    // own: every shouting case of `stringcodec.txt` records `sleep 15`, case 24
    // the unknown codec's and case 27 the one where a 1000-unit input arms a
    // length sleep and the shout's pause replaces it. This script's own drive
    // records no sleep — the pin stops it at case 15 — so the number is read
    // off the run: case 14 `two-pair-last-wins` shouts and writes the pause,
    // and case 15's exception leaves the call without writing one, so what the
    // run carries is the pin's `ChatSleep` (`LSLSystemAPI.cs` 275-279,
    // 258-261) and not a length sleep, no input of the fifteen being long
    // enough to arm one.
    assert_eq!(
        run.sleep_ms, 15,
        "the engine did not carry the pin's 15 ms chat pause after the last shout"
    );

    // The pin's drive ends with the kill shout, which the pin's scheduler makes
    // when the exception stops the script. Ferroan's default-script run reports
    // the stop as the run's fault and not as a second chat line, so the
    // recording's last DEBUG_CHANNEL line has no counterpart here and the
    // comparison stops before it; the termination both sides agree on is asserted
    // at the foot of this test, and `tests/int_conv.rs` holds the region path's
    // own kill shout wording.
    let mut expected = recording.said.clone();
    let last = expected.len() - 1;
    assert_eq!(
        expected[last].channel,
        i64::from(DEBUG_CHANNEL),
        "the recording's last chat line is not the kill shout"
    );
    let kill_shout = String::from_utf8_lossy(&expected[last].message).into_owned();
    expected.truncate(last);

    assert_eq!(
        run.says.len(),
        expected.len(),
        "the engine said {} lines, the recording {}; engine {:?}",
        run.says.len(),
        expected.len(),
        run.says
            .iter()
            .map(|say| (
                say.channel,
                String::from_utf8_lossy(&say.message).into_owned()
            ))
            .collect::<Vec<_>>()
    );
    for (index, (say, want)) in run.says.iter().zip(expected.iter()).enumerate() {
        assert_eq!(
            i64::from(say.channel),
            want.channel,
            "line {} is on another channel",
            index + 1
        );
        assert_eq!(
            say.message,
            want.message,
            "line {} differs; engine {:?}, recording {:?}",
            index + 1,
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.message)
        );
    }

    // Every shouted case's own text, read off the engine's chat and not off the
    // recording, so a case the engine answers differently is named here.
    let shouts: Vec<&[u8]> = run
        .says
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| say.message.as_slice())
        .collect();
    assert_eq!(shouts.len(), 9, "the engine shouted {} times", shouts.len());
    let float = String::from_utf8(shouts[2].to_vec()).expect("the shout is UTF-8");
    assert!(
        float.ends_with("Invalid input codec: 1.500000"),
        "the float item did not go through FloatToStringWith6FractionalDigits: {float:?}"
    );
    let key = String::from_utf8(shouts[3].to_vec()).expect("the shout is UTF-8");
    assert!(
        key.ends_with("Invalid input codec: 0f8b4c9a-1234-5678-9abc-def012345678"),
        "the key item did not go through its own ToString and the lowering: {key:?}"
    );
    let vector = String::from_utf8(shouts[4].to_vec()).expect("the shout is UTF-8");
    assert!(
        vector.ends_with("Invalid input codec: <1.500000, 2.000000, -3.000000>"),
        "the vector item did not go through Vector3ToStringWith6FractionalDigits: {vector:?}"
    );
    let rotation = String::from_utf8(shouts[5].to_vec()).expect("the shout is UTF-8");
    assert_eq!(
        rotation,
        "Script error: LSL Runtime Error: Invalid input codec: <0.000000, 0.000000, 0.000000, 1.000000>",
        "the rotation item did not go through QuaternionToStringWith6FractionalDigits"
    );

    // The repeated key, read off the engine and not off the recording: the pair
    // that came last is the one the scan answers for. `two-pair-last-wins` puts a
    // codec `HasCodec` knows in the first slot and one it does not in the second,
    // and `inp-codec-string` is the same first pair on its own, so the two says
    // together tell the orders apart — an implementation that kept the first pair
    // would answer `SGVsbG8=` for both and shout nothing for the second. This is
    // the case the item's own 2026-12-09 self-review deferred for want of a
    // capture (`docs/found/Q349.md`); `stringcodec.txt` has no repeated key.
    let say_for = |name: &str| {
        run.says
            .iter()
            .find(|say| {
                say.channel == 0
                    && String::from_utf8_lossy(&say.message).starts_with(&format!("{name} "))
            })
            .unwrap_or_else(|| panic!("the engine said nothing for {name}"))
            .message
            .clone()
    };
    assert_eq!(
        String::from_utf8(say_for("two-pair-last-wins")).expect("the say is UTF-8"),
        "two-pair-last-wins ",
        "the repeated-key case answered a value, so the scan kept the first pair"
    );
    assert_eq!(
        String::from_utf8(say_for("inp-codec-string")).expect("the say is UTF-8"),
        "inp-codec-string SGVsbG8=",
        "the single-pair case is not what stringcodec.txt's case 28 records"
    );
    assert_eq!(
        shouts[8], shouts[0],
        "the repeated key's shout is not the one a single invalid pair shouts"
    );

    let fault = run.fault.as_deref().expect("the script did not stop");
    assert_eq!(
        fault, "Additional non-parsable characters are at the end of the string.",
        "the stop the engine reports is not the one the pin recorded"
    );
    assert!(
        kill_shout.contains("encountered a problem and was stopped:"),
        "the recording's kill shout is not the pin's: {kill_shout:?}"
    );
}

/// The length sleep, in its own drive: a 1,000-unit input parks the script for
/// the pin's `(1000 / 100) * 5` milliseconds, and the run records the sleep the
/// binding wrote the way `llXorBase64Strings`'s 300 is recorded.
#[test]
fn the_length_sleep_is_the_pins() {
    let recording = recording();
    assert_eq!(
        recording.sleep_state, "Sleeping",
        "the pin's sleep script did not park"
    );
    assert_eq!(recording.sleep_ms, 50, "the pin did not park for 50 ms");
    let source = read("codec-binding-sleep.lsl");
    let run = run(&source, "the codec sleep script");
    assert_eq!(
        run.sleep_ms, 50,
        "the binding did not record the pin's 50 ms length sleep"
    );
    assert!(
        run.says
            .iter()
            .all(|say| say.channel != 0 || say.message.is_empty()),
        "the sleep script said something it should not have: {:?}",
        run.says
    );
}
