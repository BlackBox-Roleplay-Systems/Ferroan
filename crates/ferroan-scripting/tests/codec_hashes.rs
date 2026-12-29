// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! P4.F1.14b's `iwStringCodec` hash names through the engine (Q350) against the
//! pin's recording.
//!
//! `fixtures/script-oracle/stringcodec.txt` calls the pin's
//! `LSLSystemAPI.iwStringCodec` directly on a loaded script's API object, which
//! proves the port; this file proves the wiring the port hangs on — a real LSL
//! script calling the name the way a script calls it, on the Ferroan engine,
//! through binding 34900. Every value compared here is read off that recording
//! (`tools/script-oracle` on the pin's Phlox engine at Pin10), never off a
//! Ferroan answer: the digests are the pin's hex, the shout texts are the pin's
//! own DEBUG_CHANNEL lines, and the two faces of the bad output codec are the
//! recording's `ret null` (case 60, the answer the pin's VM refuses to push and
//! the script dies on) and its `ret -` (case 61, a dashed name whose `Hash`
//! default answers the empty string and whose script lives).
//!
//! The kill face is the one the recording cannot carry whole: the pin's stop
//! message is the VM's refusal plus its state dump (`Attempt to push null
//! operand.\n` + `DumpState()`, `Interpreter.Actions.cs` 28-31 at Pin10), and
//! the dump is Phlox VM state Ferroan's executor does not hold. `docs/found/Q350.md`
//! records the parting; the engine here is held to the refusal's first line,
//! which is the fact the pin's message states, and the shout the arm wrote
//! before the null parks on the channel `executor.cpp`'s kill path speaks on
//! DEBUG_CHANNEL before the stop — the pin's chat carries that shout line
//! before the stop's, and so does this run.
//!
//! The run's `sleep_ms` is the shout that went on's 15 ms pause: the killed
//! call's own pause does not ride the record, and could not be told apart here
//! anyway — both pauses are the same 15. The killed face's number is the
//! Run-level recording's, cases 60 and 62's `sleep 15` lines, which the walk in
//! `halcyon.rs` compares.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ferroan_scripting::{DEBUG_CHANNEL, EngineThrottles, ScriptThread};
use sha2::{Digest, Sha256};

/// The pin the recording is of (`docs/REFERENCES.md`, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The pin's VM refusal of a null result, its first line
/// (`InWorldz.Phlox/VM/Interpreter.Actions.cs` 28-31 at Pin10); the `DumpState`
/// that follows is Phlox VM state this executor does not hold
/// (`docs/found/Q350.md`).
const NULL_PUSH: &str = "Attempt to push null operand.";

/// The recording's cases this file replays through the engine: the two digests
/// with and without the nonce, the dashed name's empty answer, the two faces of
/// the bad output codec, the uuid output codec, and case 73 — the parked shout's
/// own length, added by the first-pass review fix round, whose length is the one
/// thing the engine's buffer for that shout can get wrong. The walk in
/// `halcyon.rs` holds the rest of the seventy-three.
const REPLAYED: [i64; 7] = [45, 48, 50, 60, 61, 70, 73];

/// The `output codec` value recording case 73 gives the hash arm. It is
/// script-supplied text the arm echoes verbatim (`HalcyonStringCodec.cs`
/// 219-222), and at this length the shout runs past the 512 bytes every other
/// shim message uses while staying under the pin's 1,024-byte `MaxChatBytes`
/// cap, so the pin answers it whole and the engine must too.
const LONG_OUTPUT_CODEC: usize = 450;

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

/// One recorded case's answer faces: the `ret` token (`-` for the empty string,
/// hex of UTF-16LE otherwise), Q350's `null`, every `err` token and the sleep.
#[derive(Default)]
struct Recorded {
    ret: Option<String>,
    null: bool,
    errs: Vec<String>,
    sleep: Option<i64>,
}

/// The recording, parsed to the cases this file replays. Every field the tool
/// wrote for them is read here, so a line the tool stops writing fails the walk
/// rather than passing unseen.
fn recording() -> HashMap<i64, Recorded> {
    let text = String::from_utf8(read("stringcodec.txt")).expect("the recording is UTF-8");
    let digest = String::from_utf8(read("stringcodec.sha256"))
        .expect("the digest is UTF-8")
        .trim()
        .to_owned();
    assert_eq!(
        sha256_hex(&read("stringcodec.txt")),
        digest,
        "stringcodec.txt does not match stringcodec.sha256"
    );
    let mut pin = None;
    let mut out: HashMap<i64, Recorded> = HashMap::new();
    let mut current: Option<i64> = None;
    for (number, line) in text.lines().enumerate() {
        let where_ = format!("line {}", number + 1);
        let words: Vec<&str> = line.split(' ').collect();
        if words.first() == Some(&"case") {
            let parsed: i64 = words
                .get(1)
                .unwrap_or_else(|| panic!("{where_}: case line with no number"))
                .parse()
                .unwrap_or_else(|error| panic!("{where_}: bad case number: {error}"));
            match words.get(2).copied() {
                // A name line: `case N <name>`, the name never one of the fields.
                None => panic!("{where_}: case line with no field"),
                Some(field @ ("in" | "ret" | "retlen" | "exc" | "err" | "sleep")) => {
                    // Only the replayed cases are read; the recording's other cases
                    // (including the three that throw, 42-44) are the walk in
                    // `halcyon.rs`'s business, not this file's.
                    if !REPLAYED.contains(&parsed) {
                        continue;
                    }
                    let case = out
                        .get_mut(&parsed)
                        .unwrap_or_else(|| panic!("{where_}: data line before its name"));
                    assert_eq!(current, Some(parsed), "{where_}: out of order");
                    match field {
                        "ret" => {
                            let token: &str = words
                                .get(3)
                                .unwrap_or_else(|| panic!("{where_}: ret with no token"));
                            if token == "null" {
                                case.null = true;
                            } else {
                                case.ret = Some(token.to_owned());
                            }
                        }
                        // This file replays answers only: a digest face or a throw in a
                        // replayed case would be a recording change, not a compare.
                        "retlen" => panic!("{where_}: a replayed case must not be a digest"),
                        "exc" => panic!("{where_}: a replayed case must not throw"),
                        "err" => {
                            let token: &str = words
                                .get(3)
                                .unwrap_or_else(|| panic!("{where_}: err with no token"));
                            case.errs.push(token.to_owned());
                        }
                        "sleep" => {
                            let token: &str = words
                                .get(3)
                                .unwrap_or_else(|| panic!("{where_}: sleep with no number"));
                            case.sleep =
                                Some(token.parse::<i64>().unwrap_or_else(|error| {
                                    panic!("{where_}: bad sleep: {error}")
                                }));
                        }
                        // The call face: the walk in `halcyon.rs` compares it; this file's
                        // script is held to the answers beside it.
                        "in" => {}
                        _ => unreachable!("the field guard above names every field"),
                    }
                }
                Some(_) => {
                    current = Some(parsed);
                    out.entry(parsed).or_default();
                }
            }
            continue;
        }
        match words.as_slice() {
            ["pin", revision] => {
                assert_eq!(*revision, PIN, "{where_}: the recording is of another pin");
                pin = Some(*revision);
            }
            ["engine", name] => assert_eq!(*name, "InWorldz.Phlox", "{where_}"),
            _ => {}
        }
    }
    assert!(pin.is_some(), "the recording names no pin");
    for n in REPLAYED {
        assert!(out.contains_key(&n), "the recording carries no case {n}");
    }
    // The two faces of the bad output codec, as the pin answered them: case 60's
    // null — the answer the VM refuses to push and the script dies on — and
    // case 61's empty string, the dashed name's `Hash` default. Each carries its
    // shout and its 15 ms.
    let bad = out.get(&60).expect("case 60");
    assert!(bad.null, "case 60 does not answer null");
    assert_eq!(bad.ret, None, "case 60 carries two answers");
    assert_eq!(bad.errs.len(), 1, "case 60's shout count");
    assert_eq!(bad.sleep, Some(15), "case 60's sleep");
    let dashed = out.get(&61).expect("case 61");
    assert!(!dashed.null, "case 61 answers null, the pin answers empty");
    assert_eq!(dashed.ret.as_deref(), Some("-"), "case 61's answer");
    assert_eq!(dashed.errs.len(), 1, "case 61's shout count");
    assert_eq!(dashed.sleep, Some(15), "case 61's sleep");
    // Case 73, the first-pass review fix round's: the same kill, with a shout
    // long enough to part the engine's parked-shout buffer from the pin's cap.
    let long = out.get(&73).expect("case 73");
    assert!(long.null, "case 73 does not answer null");
    assert_eq!(long.ret, None, "case 73 carries two answers");
    assert_eq!(long.errs.len(), 1, "case 73's shout count");
    assert_eq!(long.sleep, Some(15), "case 73's sleep");
    out
}

/// The recording's UTF-16LE hex as the text the engine's chat carries. Every
/// payload replayed here is ASCII — a digest's hex, a shout — so the units are
/// the characters; a non-ASCII unit would be a recording change this file does
/// not replay, and the walk in `halcyon.rs` holds those.
fn ascii(hex: &str) -> String {
    if hex == "-" {
        return String::new();
    }
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .unwrap_or_else(|error| panic!("bad hex in the recording: {error}"))
        })
        .collect();
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let unit = u16::from_le_bytes([pair[0], pair[1]]);
            char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}')
        })
        .collect()
}

/// The script the pin would run for these cases: the four digest answers and the
/// dashed name's shout-and-live as says, and the bad output codec last, with no
/// say after it — the pin stops the script there.
fn hash_script() -> &'static str {
    "default\n\
     {\n\
     \x20   state_entry()\n\
     \x20   {\n\
     \x20       llSay(0, \"md5 \" + (string)(iwStringCodec(\"Hello, World!\", \"md5\", 1, [])));\n\
     \x20       llSay(0, \"sha256-nonce \" + (string)(iwStringCodec(\"Hello, World!\", \"sha256\", 1, [\"nonce\", \"salt42\"])));\n\
     \x20       llSay(0, \"sha-1 \" + (string)(iwStringCodec(\"Hello, World!\", \"sha-1\", 1, [])));\n\
     \x20       llSay(0, \"md5-uuid \" + (string)(iwStringCodec(\"Hello, World!\", \"md5\", 1, [\"output codec\", \"uuid\"])));\n\
     \x20       llSay(0, \"sha-1-bad \" + (string)(iwStringCodec(\"Hello, World!\", \"sha-1\", 1, [\"output codec\", \"rot13\"])));\n\
     \x20       iwStringCodec(\"Hello, World!\", \"md5\", 1, [\"output codec\", \"rot13\"]);\n\
     \x20   }\n\
     }\n"
}

/// The engine's answers against the recording's: the digests byte for byte, the
/// dashed name's shout before its empty say, the killed call's parked shout on
/// DEBUG_CHANNEL, and the fault the pin's VM refusal states.
///
/// The drive sets the engine throttles to the pin's defaults and does not leave
/// them to the thread's, because the assertion at the foot of this run is the
/// shout's 15 ms and that figure is the chat switch's: `halcyon.rs`'s
/// `EngineHost::ls_error` writes `CHAT_SLEEP_MS` only while
/// `crate::executor::chat_throttle()` reads true, so a bare `ScriptThread` —
/// which carries the harness's switch off, the default `executor.rs`'s
/// `CHAT_THROTTLE` doc names for the 146 runs that are not about a pause —
/// answers the digests and the shout and no wake, and this run reddens on the
/// one assertion the switch owns. The pin's recording carries the wake: its
/// harness sets only `Enabled` (`Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs`
/// 62-79 at Pin10 `7dbaf74dd6`, the site's own hook at 79), so `ChatThrottle`
/// read its declared default `true` (`PhloxEngine.cs` 185, read at 304). The
/// sibling run further down this file, whose assertions are the shout's channel
/// and text and the VM's refusal and no sleep, keeps the bare thread on purpose:
/// it is one of the runs that are not about a pause.
#[test]
fn the_engine_answers_the_hash_cases() {
    let recording = recording();
    let worker = ScriptThread::start().expect("the script thread");
    worker
        .set_engine_throttles(EngineThrottles::defaults())
        .expect("the engine throttles");
    let run = worker
        .run_script_says(hash_script().as_bytes(), true)
        .expect("the hash script ran");
    let expects: Vec<(i32, String)> = vec![
        (
            0,
            format!(
                "md5 {}",
                ascii(recording[&45].ret.as_deref().expect("case 45's ret"))
            ),
        ),
        (
            0,
            format!(
                "sha256-nonce {}",
                ascii(recording[&48].ret.as_deref().expect("case 48's ret"))
            ),
        ),
        (
            0,
            format!(
                "sha-1 {}",
                ascii(recording[&50].ret.as_deref().expect("case 50's ret"))
            ),
        ),
        (
            0,
            format!(
                "md5-uuid {}",
                ascii(recording[&70].ret.as_deref().expect("case 70's ret"))
            ),
        ),
        (DEBUG_CHANNEL, ascii(recording[&61].errs[0].as_str())),
        (
            0,
            format!(
                "sha-1-bad {}",
                ascii(recording[&61].ret.as_deref().expect("case 61's ret"))
            ),
        ),
        (DEBUG_CHANNEL, ascii(recording[&60].errs[0].as_str())),
    ];
    assert_eq!(
        run.says.len(),
        expects.len(),
        "the engine said {} lines, the cases carry {}; engine {:?}",
        run.says.len(),
        expects.len(),
        run.says
            .iter()
            .map(|say| (
                say.channel,
                String::from_utf8_lossy(&say.message).into_owned()
            ))
            .collect::<Vec<_>>()
    );
    for (index, (say, want)) in run.says.iter().zip(expects.iter()).enumerate() {
        assert_eq!(
            say.channel,
            want.0,
            "line {} is on channel {}, not {}",
            index + 1,
            say.channel,
            want.0
        );
        assert_eq!(
            String::from_utf8(say.message.clone()).expect("the say is UTF-8"),
            want.1,
            "line {} differs",
            index + 1
        );
    }
    // The stop the killed call made: the pin's VM refusal of the null, its first
    // line. The pin's full message carries the VM state dump after it, which
    // this executor does not hold (`docs/found/Q350.md`); the recording's case
    // 60 holds the fact the dump describes — `ret null`.
    let fault = run.fault.as_deref().expect("the script did not stop");
    assert_eq!(
        fault, NULL_PUSH,
        "the stop the engine reports is not the VM's refusal"
    );
    // The run carries the 15 ms pause of the shout that went on — the dashed
    // name's bad-output-codec call, whose `ChatSleep` the trampoline takes on a
    // call that returns. The killed call's own pause does not ride the record
    // (the trampoline takes the number only on a return, and this call was
    // killed), and could not be told apart here anyway: both pauses are the
    // same 15. The pin's killed script carries no wake either. The killed
    // face's 15 ms is the Run-level recording's — cases 60 and 62's `sleep 15`
    // lines, which the walk in `halcyon.rs` compares.
    assert_eq!(
        run.sleep_ms, 15,
        "the run does not carry the shout that went on's chat pause"
    );
}

/// Case 73's call: the hash arm with the long `output codec` value, and the
/// killed call last, as it is in the recording.
fn long_shout_script() -> String {
    let value = "x".repeat(LONG_OUTPUT_CODEC);
    format!(
        "default\n{{\n    state_entry()\n    {{\n        iwStringCodec(\"Hello, World!\", \"md5\", 1, [\"output codec\", \"{value}\"]);\n    }}\n}}\n"
    )
}

/// The parked shout's length, against the pin's own capture. Case 73 gives the
/// hash arm a 450-character `output codec` value, which the arm echoes verbatim
/// into its shout, and the pin records that shout whole at 518 UTF-16 units —
/// past the 512 bytes every other shim message uses, and under the 1,024-byte
/// `MaxChatBytes` cap `ShoutError` applies through `CapUtf8Bytes`
/// (`LSLSystemAPI.cs` 662, 1563, 1570-1582 at Pin10), so the pin speaks it whole.
/// The engine's buffer for the parked shout carries that same cap
/// (`kParkedShoutBytes` in `executor.cpp`, the bound
/// `script.codec-parked-shout-bytes`), and this is what holds it: a buffer left
/// at the 512-byte convention cuts the line seven bytes short and the comparison
/// goes red. The shout's fixed parts are measured off case 60's own recorded
/// text and not counted here, so the two cases cannot drift apart.
#[test]
fn the_engine_speaks_the_parked_shout_whole() {
    let recording = recording();
    let long = recording.get(&73).expect("case 73");
    let want = ascii(long.errs[0].as_str());
    let control = recording.get(&60).expect("case 60");
    let fixed = ascii(control.errs[0].as_str()).len() - "rot13".len();

    // The shape is the one that parts the two buffers: past 511 bytes, so a
    // buffer at the convention cuts it, and under the pin's cap, so the pin does
    // not. Either half failing would make the case prove nothing.
    assert!(
        want.len() > 511,
        "case 73's shout is {} bytes, which a 512-byte buffer would keep whole",
        want.len()
    );
    assert_eq!(
        want.len(),
        fixed + LONG_OUTPUT_CODEC,
        "case 73's shout is not the arm's fixed text and the value"
    );

    let worker = ScriptThread::start().expect("the script thread");
    let run = worker
        .run_script_says(long_shout_script().as_bytes(), true)
        .expect("the long-shout script ran");
    assert_eq!(
        run.says.len(),
        1,
        "the engine said {} lines, the case carries 1, fault {:?}: {:?}",
        run.says.len(),
        run.fault.as_deref(),
        run.says
            .iter()
            .map(|say| (
                say.channel,
                String::from_utf8_lossy(&say.message).into_owned()
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        run.says[0].channel, DEBUG_CHANNEL,
        "the parked shout is not on the debug channel"
    );
    assert_eq!(
        String::from_utf8(run.says[0].message.clone()).expect("the say is UTF-8"),
        want,
        "the shout the engine spoke is not the pin's recorded one"
    );
    assert_eq!(
        run.says[0].message.len(),
        fixed + LONG_OUTPUT_CODEC,
        "the engine cut the parked shout the pin speaks whole"
    );
    let fault = run.fault.as_deref().expect("the script did not stop");
    assert_eq!(
        fault, NULL_PUSH,
        "the stop the long shout precedes is not the VM's refusal"
    );
}

/// The shim's buffer figure, read off the declaration rather than inferred from
/// a behaviour, because the capture above cannot see the two ways this number is
/// got wrong beside the one it does catch. A buffer at 1,024 instead of 1,025
/// passes the capture — case 73's shout is 518 bytes, well under both — and
/// still costs a shout of exactly the pin's cap its last byte, the NUL taking
/// it; a buffer above the cap passes it too, and delivers whole a shout the pin
/// cuts at 1,024. Only the declaration ties the two figures together, and
/// `bindings_generated.rs` already reads this same file for its markers, so a
/// test reading the shim's source is the shape this crate uses.
#[test]
fn the_shims_parked_shout_buffer_is_the_pins_cap_plus_its_nul() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/executor.cpp");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let declaration = source
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("constexpr size_t kParkedShoutBytes"))
        .unwrap_or_else(|| panic!("{} declares no kParkedShoutBytes", path.display()));
    let figure: usize = declaration
        .split('=')
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|rest| rest.trim().parse().ok())
        .unwrap_or_else(|| panic!("kParkedShoutBytes is not a plain number: {declaration}"));
    assert_eq!(
        figure,
        1024 + 1,
        "the parked shout's buffer is not the pin's 1,024-byte MaxChatBytes cap \
         plus the NUL say_on_debug_channel reads (LSLSystemAPI.cs 662, 1563, 1570-1582)"
    );
}
