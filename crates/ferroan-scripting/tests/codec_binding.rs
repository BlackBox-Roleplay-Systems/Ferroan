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

use ferroan_scripting::{DEBUG_CHANNEL, EngineThrottles, ExecError, ScriptThread};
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
///
/// The drive sets the chat switch **on** and does not leave it to the thread's
/// default, because this run is one of the runs about the pause: its own
/// assertion below is the pin's fifteen, and the recording beside it records
/// `sleep 15` at every shouting case of `stringcodec.txt`. A bare
/// `ScriptThread::start` carries the harness's switch off, which is where the
/// runs that are about the answer get theirs (`executor.rs`'s `CHAT_THROTTLE`
/// doc names the 146 bare threads and why their default is not the pin's), and
/// a run that asserts a pause cannot take that default. The recording itself
/// was taken with the switch on: the pin's harness sets only `Enabled`
/// (`Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs` 62-79 at Pin10
/// `7dbaf74dd6`, the site's own hook at 79), so `ChatThrottle` read its default
/// `true` (`PhloxEngine.cs` 185, read at 304). Its sibling further down this
/// file, `the_chat_pause_is_written_only_under_the_chat_throttle`, drives the
/// same switch pair through the same helper and reads the off half's zero; this
/// run takes the on half. The expectation is unchanged and was not retuned to
/// the switch's default — the switch is what came to match the recording.
#[test]
fn the_engine_answers_every_recorded_case() {
    let recording = recording();
    let source = read("codec-binding.lsl");
    let run = run_under(
        &source,
        EngineThrottles::defaults(),
        "the codec binding script",
    );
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

/// A 1,000-unit input under a codec `HasCodec` does not know: the length sleep
/// the pin arms at `HalcyonStringCodec.cs` 99-101, then the shout the unknown
/// name raises. This is `stringcodec.txt` case 27's own call — codec `rot13`,
/// operation 1, `input gen ascii 1000`, no parameters — written the way the
/// sleep script above writes its input, so the two drives differ only in the
/// codec name and in the switch.
const LONG_SHOUT: &str = r#"default
{
    state_entry()
    {
        integer i;
        string s;
        for (i = 0; i < 100; i++) s += "0123456789";
        iwStringCodec(s, "rot13", 1, []);
    }
}
"#;

/// The same shout with no length sleep armed: two units of input, so none of
/// the pin's three length thresholds is reached and the call's only sleep
/// candidate is the chat pause.
const SHORT_SHOUT: &str = r#"default
{
    state_entry()
    {
        iwStringCodec("hi", "rot13", 1, []);
    }
}
"#;

/// The unknown codec's shout text, as `stringcodec.txt` case 27 records it and
/// as case 24 records it for the same name on a one-unit input.
const UNKNOWN_CODEC_SHOUT: &str = "Script error: LSL Runtime Error: Error: \"rot13\" \
is not a valid codec for iwStringCodec!";

/// One drive under one switch pair, the way the region's frame configures the
/// thread: `ScriptThread::set_engine_throttles` carries the region's
/// `[InWorldz.Phlox]` booleans to the script thread, where
/// `executor::set_engine_throttles` stores them for the calls that follow.
fn run_under(
    source: &[u8],
    throttles: EngineThrottles,
    name: &str,
) -> ferroan_scripting::HostScriptRun {
    let mut worker = ScriptThread::start().unwrap();
    worker.set_engine_throttles(throttles).unwrap();
    let result = worker.run_script_says(source, true);
    worker.stop().unwrap();
    match result {
        Ok(run) => run,
        Err(ExecError::Compile(message)) => {
            panic!(
                "{name} was refused at compile, so the binding or the declaration is out: {message}"
            )
        }
        Err(other) => panic!("{name} failed another way: {other:?}"),
    }
}

/// The shout's pause is the pin's `ChatSleep`, and `ChatSleep` writes nothing
/// without `[InWorldz.Phlox] ChatThrottle` (`LSLSystemAPI.cs` 258-261 at Pin10
/// `7dbaf74dd6`): `ScriptShoutError` (269-272) is `ShoutError` then `ChatSleep`,
/// and `CodecHost.LSLError` (15780) is what the codec's refusal reaches, so a
/// codec shout pauses only under that switch. The switch is the region's, read
/// once where the pin reads it (`PhloxEngine.cs` 304, default `true` at 185).
///
/// The three numbers below are the pin's. The switch-off 0 is captured by the
/// pin's own codec golden test for the very call this drive makes; the
/// switch-off 50 the golden test captures for a no-shout input, and this
/// drive's shouting input reads its 50 off the pin's code.
/// `Tests/InWorldz.Phlox.Tests/IwStringCodecGoldenTests.cs` 256-267,
/// `WithChatThrottleOffAnErrorDoesNotSleep`, builds its rig with `ChatThrottle`
/// set to `false` (59-62) and makes the unknown-codec call `SHORT_SHOUT` makes —
/// codec `rot13`, operation 1, no parameters, and `"Hello"` where this file says
/// `"hi"`, five units against two and neither reaching a length threshold —
/// asserting the empty result, the one DEBUG_CHANNEL line `UNKNOWN_CODEC_SHOUT`
/// holds (264), `Assert.Equal(0, sleep)` (265) and, for a 1,000-unit input,
/// `Assert.Equal(50, …)` under the comment "Halcyon's size sleep stays:
/// (1000 / 100) * 5" (266). Its `Call` (86-99) returns the wake the call leaves,
/// which is the quantity `HostScriptRun::sleep_ms` reports here: the pin's
/// `ScriptSleep` replaces an earlier wake rather than adding to it
/// (`LSLSystemAPI.cs` 241-250), so the last write is the wake. The middle number
/// is the review's FIX:
///
/// - 15 ms with the switch on, for a 1,000-unit input that both arms a length
///   sleep and shouts: `stringcodec.txt` case 27, `length-sleep-then-shout`,
///   records `sleep 15` — the pause replacing the length sleep, a later
///   `ScriptSleep` overwriting `NextWakeup` (241-250). The pin's
///   `ErrorPauseTests.cs` holds the same 15 for the same refusal with no length
///   sleep in the way: its case `iwStringCodec bad codec` (213) takes the
///   default `Later: 0` (141), so `AnErrorHalcyonPausedOnPauses15Ms` (245-251)
///   asserts `c.Later + 15`.
/// - 50 ms with the switch off, for a 1,000-unit input: no capture holds this
///   drive's shouting input with the switch off, and its 50 is read off the
///   pin's code — the length sleep is written first (`HalcyonStringCodec.cs`
///   99-101) and `ChatSleep` returning without calling `ScriptSleep` is why it
///   stands. Three captures hold the same 50 for a 1,000-unit input where no
///   shout competes with the length sleep: `IwStringCodecGoldenTests.cs` 266,
///   a base64 validate (operation 2); `stringcodec.txt` case 25, a base16
///   encode (operation 1, the codec the case's hex spells); and
///   `codec-binding.txt`'s `sleepcase 1 length-1000 50 Sleeping`, a base16
///   encode through this very binding.
/// - 0 ms with the switch off and no length sleep armed: the pin asserts it at
///   `IwStringCodecGoldenTests.cs` 265. `stringcodec.txt` records the same 0 for
///   the 34 of its 44 cases that write no sleep at all, the ten that record a
///   pause being five shout-only cases at 15, four length-sleep cases at 50,
///   800, 3200 and 13100 — the three arms of `HalcyonStringCodec.cs` 99-101,
///   `(length / 100) * 5` from 1000 units, `* 10` from 8000 and `* 20` from
///   16000 — and case 27, which does both and records the pause in place.
///
/// The shout itself is unchanged by the switch, so each drive also asserts the
/// DEBUG_CHANNEL line the pin recorded for it. The pin asserts the same
/// invariance across its whole paused-error table in `ErrorPauseTests.cs`
/// 263-274, and the text at 264 above is the one captured with the switch off.
#[test]
fn the_chat_pause_is_written_only_under_the_chat_throttle() {
    let on = EngineThrottles::defaults();
    let off = EngineThrottles {
        format_string_throttle: true,
        chat_throttle: false,
        http_in_flight_throttle: true,
        link_message_throttle: true,
    };

    let long_on = run_under(
        LONG_SHOUT.as_bytes(),
        on,
        "the long shout with the switch on",
    );
    assert_eq!(
        long_on.sleep_ms, 15,
        "the switch on did not carry the pin's 15 ms pause over the length sleep"
    );
    assert_shout(&long_on, "the long shout with the switch on");

    let long_off = run_under(
        LONG_SHOUT.as_bytes(),
        off,
        "the long shout with the switch off",
    );
    assert_eq!(
        long_off.sleep_ms, 50,
        "with the switch off the shout wrote a pause over the length sleep the \
         same input arms; the pin leaves 50 where no shout competes \
         (stringcodec.txt case 25) and 15 where the switch on lets the shout \
         replace it (case 27)"
    );
    assert_shout(&long_off, "the long shout with the switch off");

    let short_off = run_under(
        SHORT_SHOUT.as_bytes(),
        off,
        "the short shout with the switch off",
    );
    assert_eq!(
        short_off.sleep_ms, 0,
        "with the switch off and no length sleep armed the run carried a pause \
         the pin does not write; ChatSleep calls ScriptSleep only under the switch"
    );
    assert_shout(&short_off, "the short shout with the switch off");

    // The switch on answers the short input the same pause, so the two off
    // drives above differ from it in the switch alone and not in the input.
    let short_on = run_under(
        SHORT_SHOUT.as_bytes(),
        on,
        "the short shout with the switch on",
    );
    assert_eq!(
        short_on.sleep_ms, 15,
        "the short shout with the switch on is not the pin's 15 ms"
    );
}

/// The one DEBUG_CHANNEL line the drive shouted, and its text the recording's.
fn assert_shout(run: &ferroan_scripting::HostScriptRun, name: &str) {
    let shouts: Vec<String> = run
        .says
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert_eq!(
        shouts.len(),
        1,
        "{name} shouted {} times, the pin's call shouts once: {shouts:?}",
        shouts.len()
    );
    assert_eq!(
        shouts[0], UNKNOWN_CODEC_SHOUT,
        "{name} shouted a text the pin did not record"
    );
}
