// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480's camera recording against the pin:
//! `fixtures/script-oracle/camera.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin, replayed here on the Ferroan
//! frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39: the frame
//! owns the scene state, and the script thread blocks for the answer while
//! this frame thread answers its own request loop).
//!
//! Of the row's twelve functions the recording carries the four this row
//! binds: the two deprecated take-and-release calls — each its
//! `Script error: Command deprecated: <name>` shout on DEBUG_CHANNEL between
//! the `before` and `after` says, the order proving the call went on and
//! spoke and the exact bytes proving neither argument reaches the text
//! (`LSLSystemAPI.cs` 3623 and 3625 through `Deprecated` 279,
//! `ScriptShoutError` 269-273 and `ShoutError` 658-662; the pin's own test
//! names both texts, `HalcyonChecksTests.cs` 212-213) — and the two constant
//! getters, whose lines carry `1.7778f` and `1.0472f` through the ground
//! set's exact float formatter (`LSLSystemAPI.cs` 2187-2192 and
//! 2193-2198), so an answer one ulp off, the two values swapped, or a
//! constant taken from anything but the pin's literal fails the compare.
//! The row's other eight functions need scene state this row does not build,
//! and `docs/found/Q480.md` names what each of them needs.
//!
//! The probe beside the replay covers the rule the recording cannot carry:
//! the pin's two getter bodies read no host and no scene state, so the
//! constants answer for a part the stored scene does not hold either — the
//! handler resolves no owner at all, and a handler that did would answer
//! differently here than in the run above.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const CAMERA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine the recording is of: the pin's Phlox, not YEngine.
const CAMERA_ENGINE: &str = "InWorldz.Phlox";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const CAMERA_WAIT: Duration = Duration::from_secs(30);

/// The channel the two deprecated shouts ride (SlConst.cs 77).
const CAMERA_DEBUG_CHANNEL: i32 = 2147483647;

/// The recorded part and item ids of the replay, distinct from every other
/// set's, so no two sections of the tree share a session.
const CAMERA_PART_UUID: u128 = 0x4800_0001;
const CAMERA_ITEM_UUID: u128 = 0x4800_0011;

/// One recorded chat line: its channel and its said bytes.
struct CameraSay {
    channel: i32,
    bytes: Vec<u8>,
}

/// The recording and its input file, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash and the set's fixed asset,
/// and the shape — eight said lines, the six channel-0 lines and the two
/// DEBUG_CHANNEL shouts in the script's own order.
struct CameraRecording {
    script: &'static str,
    says: Vec<CameraSay>,
    run_state: String,
}

fn camera_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn camera_hex_decode(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "a half byte in the recording");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn camera_recording() -> CameraRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/camera.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/camera.sha256");
    assert_eq!(
        camera_sha256(text.as_bytes()),
        digest.trim(),
        "camera.sha256 is not the digest of camera.txt"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/camera.lsl");
    let script_hash = camera_sha256(script.as_bytes());
    let mut says: Vec<CameraSay> = Vec::new();
    let mut run_state: Option<String> = None;
    let mut script_seen = false;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a camera.txt line has no value: {line}"));
        match key {
            "pin" => assert_eq!(
                rest, CAMERA_PIN,
                "camera.txt is not the recording at the pin"
            ),
            "engine" => assert_eq!(
                rest, CAMERA_ENGINE,
                "camera.txt was not recorded on the pinned Phlox engine"
            ),
            "script" => {
                assert!(!script_seen, "camera.txt carries two script lines");
                assert_eq!(
                    rest, script_hash,
                    "camera.txt is not the recording of camera.lsl"
                );
                script_seen = true;
            }
            "asset" => assert_eq!(
                rest, "00000000-0000-0000-0000-000000004800",
                "camera.txt's asset is not the set's fixed asset"
            ),
            "said" => {
                let mut words = rest.split(' ');
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = camera_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert!(
                    channel == 0 || channel == CAMERA_DEBUG_CHANNEL,
                    "camera.txt holds a say on channel {channel}, neither 0 nor DEBUG_CHANNEL"
                );
                says.push(CameraSay { channel, bytes });
            }
            "run-state" => {
                assert!(
                    run_state.is_none(),
                    "camera.txt carries two run-state lines"
                );
                run_state = Some(rest.to_owned());
            }
            other => panic!("unknown line in camera.txt: {other}"),
        }
    }
    assert!(script_seen, "camera.txt carries no script line");
    assert_eq!(
        says.len(),
        8,
        "the recording holds {} said lines, the run's eight",
        says.len()
    );
    assert_eq!(
        says.iter().filter(|say| say.channel == 0).count(),
        6,
        "the recording holds {} channel-0 says",
        says.iter().filter(|say| say.channel == 0).count()
    );
    assert_eq!(
        says.iter()
            .filter(|say| say.channel == CAMERA_DEBUG_CHANNEL)
            .count(),
        2,
        "the recording holds {} DEBUG_CHANNEL shouts",
        says.iter()
            .filter(|say| say.channel == CAMERA_DEBUG_CHANNEL)
            .count()
    );
    CameraRecording {
        script,
        says,
        run_state: run_state.expect("camera.txt carries no run-state line"),
    }
}

/// One stored part for the replay: a blank part with the given uuid holding
/// one running LSL item.
fn camera_part(uuid: Uuid, item: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding one group with the given parts. The two getters read no
/// terrain, so the frame carries no heightmap.
fn camera_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .unwrap()
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes, the production path's (D39).
///
/// The region start answers **one drive, not the whole sequence**
/// (`RegionStart`'s `ran_state_entry`/`finished` are that drive's readout,
/// and the script thread's scheduler drives the rest), so this is the
/// texture-animation replay's helper shape: the sink carries every drive's
/// says, and a drive the engine parked leaves the first drive's readout
/// short while the run is still correct (the region-start-window flake
/// family). A normal one-drive run is unchanged — it finished, so the first
/// drive and the sink carry the same says.
fn start_camera_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: part,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let (first_says, ran_state_entry, finished) = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => (says, ran_state_entry, finished),
        other => panic!("the run did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(CAMERA_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    assert!(
        ran_state_entry || !notes.is_empty(),
        "state_entry did not run: the first drive left it unrun and the sink got no say"
    );
    if ran_state_entry {
        assert!(finished, "the region start did not finish");
    }
    let says = if ran_state_entry {
        first_says
    } else {
        notes.clone()
    };
    (says, notes)
}

/// Every said line against the recording, byte for byte: the channel and the
/// bytes are both the pin's, so a shout on the wrong channel, a missing
/// shout, a swapped pair or a text one byte off all fail.
fn assert_says(what: &str, got: &[HostSay], recorded: &[CameraSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, want.channel,
            "line {index}: Ferroan said on channel {}, the pin recorded {}",
            say.channel, want.channel
        );
        assert_eq!(
            &say.message,
            &want.bytes,
            "line {}: Ferroan says {:?}, the pin recorded {:?}",
            index,
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.bytes)
        );
    }
}

/// A float answer's bits against the expected value: `==` on floats cannot
/// tell a negative zero from a positive one, and the two constants are exact
/// to the last bit or not the pin's.
fn assert_float_bits(answer: &SceneAnswer, want: f32) {
    let SceneAnswer::Value(SceneValue::Float(got)) = answer else {
        panic!("the answer is not a float: {answer:?}");
    };
    assert_eq!(
        got.to_bits(),
        want.to_bits(),
        "the float's bits differ from the pin's"
    );
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(CAMERA_WAIT)
        .expect("the frame did not answer")
}

/// The recording's run: one script calling each of the four bound functions,
/// the two deprecated shouts between their before/after pairs and the two
/// constants in the script's own exact text. Every line and its channel is
/// compared, from the answer's says and from the sink's notes both.
#[test]
fn the_camera_run_matches_the_phlox_recording() {
    let recording = camera_recording();
    assert_eq!(recording.run_state, "Waiting", "the recording's run state");
    let uuid = Uuid::from_u128(CAMERA_PART_UUID);
    let frame = camera_frame(vec![camera_part(uuid, CAMERA_ITEM_UUID)]);
    let (says, notes) = start_camera_script(&frame, uuid, CAMERA_ITEM_UUID, recording.script);
    assert_says("run", &says, &recording.says);
    assert_says("run sink", &notes, &recording.says);
}

/// The two getters answer the pin's constants for a part the stored scene
/// does not hold: the pin's bodies (`LSLSystemAPI.cs` 2187-2192 and
/// 2193-2198) read no host and no scene state, so the relay resolves no
/// owner either. A handler that resolved the owner and refused the gone part
/// — or answered a scene reading instead of the constant — fails here while
/// the run above, whose part exists, stays green. The `1.0472` literal is
/// the pin's rounded decimal and not `f32::consts::FRAC_PI_3`, whose bits
/// differ and whose use would change the answer the recording pins, hence
/// the allow.
#[allow(clippy::approx_constant)]
#[test]
fn the_two_constants_answer_without_a_resolvable_owner() {
    let uuid = Uuid::from_u128(CAMERA_PART_UUID);
    let frame = camera_frame(vec![camera_part(uuid, CAMERA_ITEM_UUID)]);
    let gone = Uuid::from_u128(0x4800_0009);
    let aspect = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_CAMERA_ASPECT,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_float_bits(&aspect, 1.7778);
    let fov = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_CAMERA_FOV,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_float_bits(&fov, 1.0472);
    // The two constants are the pin's two distinct values: a relay that
    // carried one for both fails the bits above only if the constants
    // collide, so the pair is compared against each other as well.
    let SceneAnswer::Value(SceneValue::Float(aspect_bits)) = aspect else {
        panic!("the aspect answer is not a float");
    };
    let SceneAnswer::Value(SceneValue::Float(fov_bits)) = fov else {
        panic!("the fov answer is not a float");
    };
    assert_ne!(
        aspect_bits.to_bits(),
        fov_bits.to_bits(),
        "the two constants collapsed into one value"
    );
}
