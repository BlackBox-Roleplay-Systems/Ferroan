// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q511c's `osLocalTeleportAgent` (P4.G14.1c) across the shim's request side:
//! the five operands the marker's `args=kvvvi` names, the slot each one is
//! read into, the id the call carries and the `result=void` its marker names.
//!
//! `crates/ferroan-scripting/src/bindings/os_local_teleport_agent.cpp` reads a
//! key with `scene_key`, three vectors with `scene_vector` and one integer with
//! `scene_int`, and names `FERROAN_SCENE_LOCAL_TELEPORT_AGENT`. Before this
//! file nothing on the Ferroan side ran that fragment: the scene replay
//! (`crates/ferroan-scene/src/frame/tests/land_restriction_replay.rs`) builds
//! its `SceneCall` by hand in `door_call`, so a wrong stack position, a crossed
//! vector slot, a count the fragment never set, an id that disagreed with the
//! marker's or a `result` letter that named another kind would have passed
//! every test in the workspace. `bindings_generated.rs` holds the generated
//! registration to the markers and to the three populate sites that install it,
//! and says in as many words what that does not prove.
//!
//! The first test rez's one LSL script through the engine with a recording
//! bridge and holds the whole `SceneArgs` block against five literals no other
//! operand could be confused with; the second answers the id with an integer
//! and holds the `result=void` letter's own refusal. The third gives
//! `fixtures/script-oracle/local-teleports.txt` — the pin's own recording of
//! the binding, thirteen sections — its Ferroan consumer for the operands: it
//! rez's each section's own script and holds the call the bridge keeps against
//! the `call` line the pin recorded, which is the five arguments in the
//! declaration's order. The declaration is `Source/InWorldz.Phlox/Types/Defaults.cs`
//! 5753-5759 at Pin10 `7dbaf74dd6`, table index 809, a key, three vectors and
//! an integer; the shim that marshals it is `Source/InWorldz.Phlox/Glue/SyscallShim.cs`
//! 8309-8317, which pops the five operands in reverse; the body they reach is
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 13123-13130. What the recording
//! carries beside the `call` line — the region, the part, the terrain, the
//! camera, the seat, the land, the estate, the avatars, the packet, the `ossl`
//! refusal, the run's state and its status — is the frame's, and
//! `land_restriction_replay.rs`
//! holds those figures from `fixtures/land-restriction`; no bindings test can
//! reach them, and this file does not claim to.
//!
//! The script is LSL and not Lua for the opposite reason
//! `sit_range_bindings.rs` gives: `osLocalTeleportAgent` is declared in
//! `slua-patch/ossl-builtins.txt` 281, so the LSL front end compiles the call
//! against the declaration the build appends to the engine's `builtins.txt`,
//! and the routing Q418 patched into the compiler imports an `os*` call from
//! `ossl` under its full name. That is the path a region's own script takes,
//! and it exercises the registration the generated `register_scene(L, "ossl")`
//! fills rather than a table a test fills by hand.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_scripting::scene_ids::SCENE_LOCAL_TELEPORT_AGENT;
use ferroan_scripting::{
    EngineLayout, HostSay, RezError, RezRouting, SceneAnswer, SceneArgs, SceneBridge, SceneCall,
    SceneOwner, SceneValue, ScriptThread,
};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine the recording names and the layout both runs rez with.
const ENGINE: &str = "InWorldz.Phlox";

/// The longest a test waits for one rez to answer.
const WAIT: Duration = Duration::from_secs(60);

/// The recording's one say, on channel 0, in every section.
const SAID: &[u8] = b"done";

/// The recording bridge. It keeps every call the runs raise, in the order the
/// runs made them, and answers each with the one kind the marker's `result`
/// names: `void`, which is what the pin's body gives — `LSLSystemAPI.cs`
/// 13123-13130 returns nothing on any of its five exits. The frame behind the
/// id is proved in `ferroan-scene`; what is proved here is the marshalling that
/// reaches it.
struct Recorder(Mutex<Vec<SceneCall>>);

impl SceneBridge for Recorder {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        self.0
            .lock()
            .expect("the recorder does not poison")
            .push(call);
        SceneAnswer::Value(SceneValue::Void)
    }
}

/// Rez one script on the thread and wait for its run to finish, answering the
/// run's own say. A script the engine refused or that died inside the call
/// panics here, so a section that never reached its last line reddens instead
/// of comparing an empty recording.
fn run_one(worker: &mut ScriptThread, script_id: u64, object: u64, source: &[u8]) -> HostSay {
    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            script_id,
            source,
            true,
            RezRouting {
                object,
                flags: 0,
                layout: EngineLayout::new(ENGINE),
            },
            |_say| {},
            move |result: Result<HostSay, RezError>| {
                let _ = tx.send(result);
            },
        )
        .expect("the rez is accepted");
    rx.recv_timeout(WAIT)
        .expect("the rez answered")
        .unwrap_or_else(|error| panic!("the script did not run clean: {error:?}"))
}

/// The SHA-256 of the bytes a recording or a script carries, as the oracle
/// writes it.
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One recording section's five operands, in the declaration's order.
struct Operands {
    key: Vec<u8>,
    position: [f32; 3],
    velocity: [f32; 3],
    look_at: [f32; 3],
    flags: i32,
}

impl Operands {
    fn args(&self) -> SceneArgs {
        SceneArgs {
            texts: vec![self.key.clone()],
            ints: vec![self.flags],
            vectors: vec![self.position, self.velocity, self.look_at],
            ..SceneArgs::default()
        }
    }
}

/// One recorded section: its name, the engine it ran on, the `call` line's
/// operands and the `said` line's bytes.
struct Section {
    name: String,
    engine: String,
    operands: Operands,
    said: Vec<u8>,
}

/// The recording's head and its thirteen sections, in the order the file holds
/// them, with the digest checked first so a recording edited without its
/// digest fails here rather than in a comparison.
fn recording() -> (BTreeMap<String, String>, Vec<Section>) {
    let text = include_str!("../../../fixtures/script-oracle/local-teleports.txt");
    let digest = include_str!("../../../fixtures/script-oracle/local-teleports.sha256");
    assert_eq!(
        sha256_hex(text.as_bytes()),
        digest.trim(),
        "local-teleports.txt does not match its digest"
    );

    let mut scripts: BTreeMap<String, String> = BTreeMap::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut head_engine = String::new();
    let mut current: Option<Section> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        let kind = words
            .next()
            .unwrap_or_else(|| panic!("an empty line in local-teleports.txt"));
        match kind {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(PIN),
                    "local-teleports.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            // The head's one line per section, tying the section to the hash of
            // the script the oracle compiled.
            "script" => {
                let name = word(&mut words, "a script name", line).to_owned();
                let hash = word(&mut words, "a script hash", line);
                assert!(words.next().is_none(), "a script line has extra words");
                assert!(
                    current.is_none(),
                    "a script line sits inside the {} section",
                    name
                );
                assert!(
                    scripts.insert(name.clone(), hash.to_owned()).is_none(),
                    "the recording names {} twice",
                    name
                );
            }
            "engine" => {
                let engine = word(&mut words, "an engine name", line).to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
                match &mut current {
                    Some(section) => section.engine = engine,
                    None => head_engine = engine,
                }
            }
            "section" => {
                let name = word(&mut words, "a section name", line).to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                // A section ends where the next one begins, and the last at the
                // end of the file; every line a section carries belongs to the
                // one being built.
                if let Some(finished) = current.take() {
                    sections.push(finished);
                }
                current = Some(Section {
                    name,
                    engine: String::new(),
                    operands: Operands {
                        key: Vec::new(),
                        position: [0.0; 3],
                        velocity: [0.0; 3],
                        look_at: [0.0; 3],
                        flags: 0,
                    },
                    said: Vec::new(),
                });
            }
            "call" => {
                let section = current.as_mut().expect("a call line outside a section");
                let key = word(&mut words, "a call's key", line).to_owned();
                let mut numbers = [0f32; 9];
                for (slot, what) in numbers.iter_mut().zip([
                    "a position X",
                    "a position Y",
                    "a position Z",
                    "a velocity X",
                    "a velocity Y",
                    "a velocity Z",
                    "a look X",
                    "a look Y",
                    "a look Z",
                ]) {
                    let text = word(&mut words, what, line);
                    // The oracle writes every component with `ToString("R")`,
                    // the shortest text that reads back as the same single, and
                    // Rust's parser returns the same single, so the compare in
                    // the test below is an equality and not a tolerance.
                    *slot = text.parse::<f32>().unwrap_or_else(|error| {
                        panic!("a call component is not a number ({error}): {line}")
                    });
                }
                let flags = word(&mut words, "a call's flags", line);
                assert!(words.next().is_none(), "a call line has extra words");
                section.operands = Operands {
                    key: key.into_bytes(),
                    position: [numbers[0], numbers[1], numbers[2]],
                    velocity: [numbers[3], numbers[4], numbers[5]],
                    look_at: [numbers[6], numbers[7], numbers[8]],
                    flags: flags.parse().unwrap_or_else(|error| {
                        panic!("a call's flags are not an integer ({error}): {line}")
                    }),
                };
            }
            "said" => {
                let section = current.as_mut().expect("a said line outside a section");
                let channel: i32 = word(&mut words, "a said channel", line)
                    .parse()
                    .unwrap_or_else(|error| {
                        panic!("the said channel is not a number ({error}): {line}")
                    });
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                section.said = hex_decode(word(&mut words, "a said hex", line), line);
                assert!(words.next().is_none(), "a said line has extra words");
            }
            // The frame's own facts, which this test does not read: the
            // region, the part, the terrain, the camera, the seat, the land,
            // the estate, the two avatars, the packet, the gate's stance, the
            // run's state and its status. `land_restriction_replay.rs` holds
            // the door's figures from its own fixture.
            "region" | "part" | "terrain" | "camera" | "seat" | "land" | "estate" | "avatar"
            | "packet" | "ossl" | "run-state" | "status" => {
                assert!(
                    current.is_some(),
                    "a {kind} line sits in the recording's head"
                );
            }
            other => panic!("unknown line in local-teleports.txt: {other}"),
        }
    }
    if let Some(finished) = current.take() {
        sections.push(finished);
    }
    assert_eq!(
        head_engine, ENGINE,
        "the recording's head names another engine than this file rez's with"
    );
    (scripts, sections)
}

/// One whitespace-separated word, or the panic that names the line.
fn word<'a>(words: &mut std::str::Split<'a, char>, what: &str, line: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} is missing from: {line}"))
}

/// An even run of hex digits as the bytes it spells.
fn hex_decode(text: &str, line: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "an odd hex run in: {line}");
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let digit = |byte: u8| -> u8 {
                match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    _ => panic!("a hex digit is not one in: {line}"),
                }
            };
            digit(pair[0]) * 16 + digit(pair[1])
        })
        .collect()
}

/// The five operands the first test's script carries. Every one is distinct
/// from every other and from the three the bridge could answer with, the three
/// vectors' components are power-of-two fractions so the f32 the block holds is
/// the literal exactly, and the key is a `(key)` cast so what crosses is the
/// engine's compressed key rendered back by `scene_key` — the render
/// `scene_key_text.rs` pins, leading zeros included.
const AGENT: &str = "00000000-0000-4000-8000-000005110006";
const POSITION: [f32; 3] = [1.5, -2.25, 3.75];
const VELOCITY: [f32; 3] = [0.125, -4.5, 6.25];
const LOOK_AT: [f32; 3] = [8.0, 16.0, -32.0];
/// Bits 1, 2 and 4 of the pin's own family — `USEVEL`, `USELOOKAT` and
/// `ALGNLV` (`Source/InWorldz.Phlox/Compiler/DefaultConstants.cs` 1120-1122). The word is the
/// script's own literal and the bridge answers before any handler reads it, so
/// what is witnessed here is the operand's arrival and not its meaning.
const FLAGS: i32 = 7;

/// One LSL script making the one call, with literals no other argument
/// carries, and saying what a finished run says. The call is the whole of the
/// script's work before its last line, so a fragment that raised — a vector
/// read where a number sat, an operand past the stack, a count the block never
/// set — stops the run and the say below never arrives.
const SOURCE: &[u8] = b"default
{
    state_entry()
    {
        osLocalTeleportAgent((key)\"00000000-0000-4000-8000-000005110006\", <1.5, -2.25, 3.75>, <0.125, -4.5, 6.25>, <8.0, 16.0, -32.0>, 7);
        llSay(0, \"sent\");
    }
}
";

/// The script's part and the script's own counted id, both distinct from every
/// other id in this file.
const OBJECT: u64 = 511_060;
const SCRIPT_ID: u64 = 511_061;

/// The binding reaches the bridge as its own id, carrying the part the rez
/// named and a whole argument block exactly what the marker's letters and the
/// C++ reader's stack positions put there: the key's rendered text in the text
/// slot, the three vectors in the three vector slots in the declaration's
/// order, the integer in the integer slot, and nothing at all in the float,
/// rotation and list slots. A fragment reading the wrong stack slot, filling
/// two vector slots from one operand, or leaving a count unset fails here.
#[test]
fn the_binding_reaches_the_bridge_with_the_five_operands_its_marker_names() {
    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(recorder.clone())
        .expect("the bridge installs");

    let say = run_one(&mut worker, SCRIPT_ID, OBJECT, SOURCE);
    assert_eq!(
        String::from_utf8_lossy(&say.message),
        "sent",
        "the run did not reach its own last line, so the call raised at the shim"
    );
    worker.stop().expect("the thread stops");

    let calls = recorder.0.lock().expect("the recorder does not poison");
    assert_eq!(
        calls.len(),
        1,
        "the script makes the one call the marker names, got {:?}",
        calls.iter().map(|call| call.func).collect::<Vec<_>>()
    );
    assert_eq!(
        calls[0].func, SCENE_LOCAL_TELEPORT_AGENT,
        "the call reached the bridge as id {}, not the id the marker names",
        calls[0].func
    );
    assert_eq!(
        calls[0].owner,
        SceneOwner::Local(OBJECT),
        "the call does not carry the part the rez named"
    );
    let want = Operands {
        key: AGENT.as_bytes().to_vec(),
        position: POSITION,
        velocity: VELOCITY,
        look_at: LOOK_AT,
        flags: FLAGS,
    }
    .args();
    assert_eq!(
        calls[0].args, want,
        "the call crossed its five operands in other than its marker's slots"
    );
}

/// The `result=void` letter's own enforcement on the real path: the bridge
/// answers the id with an integer, the kind another binding's marker names, and
/// the run dies at the kind admission before the script reads anything. A
/// marker whose `result` named the wrong kind would answer here instead of
/// refusing, and the say the script would have made would arrive.
#[test]
fn an_answer_the_markers_result_does_not_name_is_refused() {
    struct WrongKind;

    impl SceneBridge for WrongKind {
        fn call(&self, call: SceneCall) -> SceneAnswer {
            assert_eq!(call.func, SCENE_LOCAL_TELEPORT_AGENT);
            SceneAnswer::Value(SceneValue::Int(7))
        }
    }

    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(Arc::new(WrongKind))
        .expect("the bridge installs");

    let (tx, rx) = mpsc::channel();
    worker
        .rez_script(
            SCRIPT_ID,
            SOURCE,
            true,
            RezRouting {
                object: OBJECT,
                flags: 0,
                layout: EngineLayout::new(ENGINE),
            },
            |_say| {},
            move |result: Result<HostSay, RezError>| {
                let _ = tx.send(result);
            },
        )
        .expect("the rez is accepted");
    let result = rx.recv_timeout(WAIT).expect("the rez answered");
    let Err(error) = result else {
        panic!(
            "the integer answer to a void binding ran clean; the refusal is the \
             marker's own and the script never reaches its say"
        );
    };
    let text = error.to_string();
    assert!(
        text.contains("scene call answered a value the binding does not name"),
        "the run did not die at the kind admission, its error: {text}"
    );
    worker.stop().expect("the thread stops");
}

/// Every section's own script, in the recording's own order. The file names are
/// the recording's, and the head's `script` line is each one's hash: a section
/// whose script the engine compiled is tied to the source the pin ran.
const SECTION_SOURCES: [(&str, &str); 13] = [
    (
        "crossing",
        include_str!("../../../fixtures/script-oracle/local-teleports-crossing.lsl"),
    ),
    (
        "gate-severe",
        include_str!("../../../fixtures/script-oracle/local-teleports-gate-severe.lsl"),
    ),
    (
        "look-request",
        include_str!("../../../fixtures/script-oracle/local-teleports-look-request.lsl"),
    ),
    (
        "look-velocity",
        include_str!("../../../fixtures/script-oracle/local-teleports-look-velocity.lsl"),
    ),
    (
        "look-seated-velocity",
        include_str!("../../../fixtures/script-oracle/local-teleports-look-seated-velocity.lsl"),
    ),
    (
        "no-fly-bit",
        include_str!("../../../fixtures/script-oracle/local-teleports-no-fly-bit.lsl"),
    ),
    (
        "no-packet",
        include_str!("../../../fixtures/script-oracle/local-teleports-no-packet.lsl"),
    ),
    (
        "outside-high",
        include_str!("../../../fixtures/script-oracle/local-teleports-outside-high.lsl"),
    ),
    (
        "outside-low",
        include_str!("../../../fixtures/script-oracle/local-teleports-outside-low.lsl"),
    ),
    (
        "unseated",
        include_str!("../../../fixtures/script-oracle/local-teleports-unseated.lsl"),
    ),
    (
        "bad-key",
        include_str!("../../../fixtures/script-oracle/local-teleports-bad-key.lsl"),
    ),
    (
        "in-transit",
        include_str!("../../../fixtures/script-oracle/local-teleports-in-transit.lsl"),
    ),
    (
        "permission-refused",
        include_str!("../../../fixtures/script-oracle/local-teleports-permission-refused.lsl"),
    ),
];

/// The thirteen recorded calls, against the pin's own file.
///
/// Each section is rez'd on its own counted id and its own part, the recording
/// bridge keeps the call, and the whole argument block is compared against the
/// `call` line the pin recorded for it: the key's text, the three vectors in
/// the declaration's order and the flags. That line is the oracle's record of
/// the five arguments that reached `LSLSystemAPI.osLocalTeleportAgent`
/// (13123), read back from the section's own body parameters, so a shim that
/// marshalled them in another order, read one of the three vectors twice,
/// carried the key as something other than the script's text, or reached the
/// bridge under another id reddens here. Six of the thirteen carry the crossing's
/// five operands between them — `crossing`, `gate-severe` and the four guards,
/// each on its own rig — so six compares repeat one operand set and seven carry
/// one of their own, and two of the six are not the crossing's key: `unseated`
/// names the agent the rig never seats and `bad-key` a text the body's
/// `UUID.TryParse` at 13125 refuses. Both still cross, because that refusal is
/// the body's and not the shim's, and comparing them is what holds `scene_key`'s
/// pass-through of a script's own text against the compressed-key render the
/// first test holds.
///
/// What this does not compare is the section's other twelve kinds of line — the
/// region, the part, the terrain, the camera, the seat, the land, the estate,
/// the two avatars, the packet, the one `ossl` refusal, the run's state and its
/// status. Those are the frame's answers to a call this bridge never forwards,
/// and `land_restriction_replay.rs` holds the door's figures from
/// `fixtures/land-restriction`, whose twenty-one rule rows and five door rows
/// are the pin's own rig over a real land module.
#[test]
fn every_recorded_call_line_matches_the_operands_the_shim_sends() {
    let (scripts, sections) = recording();
    assert_eq!(
        sections.len(),
        SECTION_SOURCES.len(),
        "the recording holds {} sections and this file drives {}",
        sections.len(),
        SECTION_SOURCES.len()
    );
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        SECTION_SOURCES
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>(),
        "the sections this file drives are not the recording's, in its order"
    );

    let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
    let mut worker = ScriptThread::start().expect("the script thread starts");
    worker
        .set_scene_bridge(recorder.clone())
        .expect("the bridge installs");

    for (index, (name, source)) in SECTION_SOURCES.iter().enumerate() {
        let section = &sections[index];
        assert_eq!(
            section.name.as_str(),
            *name,
            "section {index} moved in the recording"
        );
        assert_eq!(
            section.engine, ENGINE,
            "the {name} section names another engine"
        );
        let file = format!("local-teleports-{name}.lsl");
        let hash = scripts
            .get(&file)
            .unwrap_or_else(|| panic!("the recording's head names no {file}"));
        assert_eq!(
            sha256_hex(source.as_bytes()),
            hash.as_str(),
            "the {file} this file drives is not the script the pin ran"
        );
        assert_eq!(
            section.said.as_slice(),
            SAID,
            "the {} section's say is not the one every section says",
            name
        );

        let object = 511_300 + index as u64;
        let say = run_one(
            &mut worker,
            511_400 + index as u64,
            object,
            source.as_bytes(),
        );
        assert_eq!(
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&section.said),
            "the {} section's run did not say what the recording says",
            name
        );
    }
    worker.stop().expect("the thread stops");

    let calls = recorder
        .0
        .lock()
        .expect("the recorder does not poison")
        .clone();
    assert_eq!(
        calls.len(),
        sections.len(),
        "the thirteen scripts make one call each and the bridge kept {}",
        calls.len()
    );
    for (index, _) in SECTION_SOURCES.iter().enumerate() {
        let section = &sections[index];
        let object = 511_300 + index as u64;
        let carried: Vec<&SceneCall> = calls
            .iter()
            .filter(|call| call.owner == SceneOwner::Local(object))
            .collect();
        assert_eq!(
            carried.len(),
            1,
            "the {} section kept {} calls, not one",
            section.name,
            carried.len()
        );
        let call = carried[0];
        assert_eq!(
            call.func, SCENE_LOCAL_TELEPORT_AGENT,
            "the {} section reached the bridge as id {}, not the id the marker \
             names",
            section.name, call.func
        );
        assert_eq!(
            call.args,
            section.operands.args(),
            "the {} section's operands are not the ones the pin recorded",
            section.name
        );
    }
}
