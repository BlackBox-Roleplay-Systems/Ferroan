// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480b's camera-getters recording against the pin:
//! `fixtures/script-oracle/camera-getters.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs (D39: the frame owns the scene
//! state, and the script thread blocks for the answer while this frame
//! thread answers its own request loop).
//!
//! The recording holds four sections of one gate story around the row's pass
//! — the getters with and without the camera bit, and the granter who left
//! — on one script source every section rez's:
//! no-grant (the zero granter and the empty mask, both bodies' silent zero),
//! wrong-bit (the granter named with PERMISSION_TAKE_CONTROLS and no camera
//! bit, a presence in the scene with a driven camera the gate must never
//! read: both bodies shout the pin's `ScriptShoutError` text on
//! DEBUG_CHANNEL and answer the zero, the shout running inside each call),
//! left-region (the granter named with the camera bit, the presence added
//! with a driven camera and then closed away before the pump: the pin's
//! lookup answers null, so both bodies answer the zero with no shout), and
//! granted (the granter's own camera — center and rotation — answered to
//! the script and read back bit-exact, with a second viewer at another
//! place carrying another camera and no grant, so an implementation that
//! read any viewer's or a body position would say different lines).
//!
//! The camera state each section runs under is the recording's and the
//! replay's shared spine: the pin's harness invoked the presence's
//! `HandleAgentCamerasUpdate` (`ScenePresence.cs` 3039-3059) directly with
//! the fired center and axes — the event the presence subscribes to
//! (`TestClient.OnAgentCameraUpdate`, `TestClient.cs` 129) is declared and
//! never raised by the mock, the real path raising it at `LLClientView.cs`
//! 8893, and the compiler's raise method is not reflectable off the built
//! mock — and the replay drives the same words through the frame's own
//! `agent_update` — the call site the viewer's camera packet rides — so the
//! kept `Motion` camera words are the ones the real update path produces,
//! not a reflection of a direct write. The says are the pin's exact text:
//! the position as the engine's `(string)` cast and the rotation as its
//! `llRot2Axis` projection (Phlox exposes no quaternion components to say),
//! byte for byte; the granted section's `camera-pos` and `camera-rot` lines
//! are the harness's direct reads of the presence's two camera words in
//! .NET round-trip text, and the replay compares them against Ferroan's
//! kept camera state bit for bit through the frame's test-only
//! `camera_state` read — the seam Q475's `control_state` reads the
//! controls state through.
//!
//! The ids are the recording's fixed ones: the granter and the second
//! viewer every section names, and each section's own item and asset pair
//! (the bytecode-cache rule the tool's README carries), asserted here at
//! the parse so a regenerated recording that moved an id fails beside the
//! compare. The part is the replay's own — the pin's harness prim carries a
//! random UUID and the recording carries no part line — and the owner is
//! the tool's `Owner`, as the frame tests' part carries it. The grants the
//! sections run under are written on the stored item row the way the
//! recording's rig writes them on the rezzed one (`ApiCallRig.Grant`'s
//! shape), because Ferroan's setting half of the grant has no production
//! caller — the gap docs/found/Q480b.md records, which this row does not
//! gate on.

use super::*;
use crate::motion::{MotionUpdate, clock_ms};
use ferroan_scripting::{DEBUG_CHANNEL, RanEvent, RegionNote, ScriptThread};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const CAM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note, the start's drain
/// or a state read. It is also the whole bound on the settle loop: a slow
/// host splits a run over several drives (`script.region-start-slices`).
const CAM_WAIT: Duration = Duration::from_secs(30);

/// The part the replay stores, under the replay's own uuid: the pin's
/// harness prim carries a random UUID and the recording carries no part
/// line, and no answer here reads the part's uuid — the grant hangs off the
/// item and the camera off the presence.
const CAM_REPLAY_PART: u128 = 0x480b_0001;

/// The owner every part carries (Program.cs `Owner`), as the frame tests'
/// part carries it.
const CAM_OWNER: u128 = 0x2222;

/// The granter every granted section hangs its grant off, and the second
/// viewer the granted section sets beside it (the tool's `CamGranter` and
/// `CamOther`).
const CAM_GRANTER: u128 = 0x480b_0021;
const CAM_OTHER: u128 = 0x480b_0022;

/// The places: the granter's presence stands at one and the second viewer
/// at another, and each driven camera sits away from its presence's place,
/// so an answer that read a body position instead of the camera says a
/// different line.
const CAM_GRANTER_AT: [f32; 3] = [12.5, 62.0, 23.0];
const CAM_OTHER_AT: [f32; 3] = [-64.5, 96.25, 12.125];

/// The fired cameras: unit basis axes with signs, exactly representable in
/// f32, so the pin's raw-axes `Util.Axes2Rot` and Ferroan's normalized
/// `axes_to_rotation` compute the same bits. The first is a yaw quarter
/// turn, the second a pitch.
const CAM_CENTER_A: [f32; 3] = [101.25, 202.5, 33.75];
const CAM_AT_A: [f32; 3] = [0.0, 1.0, 0.0];
const CAM_LEFT_A: [f32; 3] = [-1.0, 0.0, 0.0];
const CAM_UP_A: [f32; 3] = [0.0, 0.0, 1.0];

const CAM_CENTER_B: [f32; 3] = [-88.75, 12.5, 240.25];
const CAM_AT_B: [f32; 3] = [0.0, 0.0, 1.0];
const CAM_LEFT_B: [f32; 3] = [-1.0, 0.0, 0.0];
const CAM_UP_B: [f32; 3] = [0.0, 1.0, 0.0];

/// The section names, in recording order.
const CAM_SECTIONS: [&str; 4] = ["no-grant", "wrong-bit", "left-region", "granted"];

/// The grant each section runs under, as `(granter, mask)` — the zero pair,
/// the take-controls bit without the camera bit, and the camera bit twice —
/// with the `PERMISSION_TRACK_CAMERA` value the pin's `SlConst.cs` 220 names.
const CAM_GRANTS: [(Uuid, i32); 4] = [
    (Uuid::nil(), 0),
    (Uuid::from_u128(CAM_GRANTER), 4),
    (Uuid::from_u128(CAM_GRANTER), 1024),
    (Uuid::from_u128(CAM_GRANTER), 1024),
];

/// The DEBUG_CHANNEL shout counts each section's run holds: the wrong-bit
/// section's two refusals alone — one per call, `ScriptShoutError`'s whole
/// prefixed line (`LSLSystemAPI.cs` 2160-2165 and 2176-2181 through
/// `ShoutError` 658-662). Unlike the controls replay's, these are compared:
/// each refusal rides the frame's answer as the shout the bridge's
/// `ValueDelayed` carries, and the shim speaks it before the value, so the
/// sink carries it as the say the recording's `error` line holds.
const CAM_ERRORS: [usize; 4] = [0, 2, 0, 0];

/// The pin's shout text, the whole line the `error` lines decode to.
const CAM_SHOUT: &[u8] = b"Script error: No permissions to track the camera";

/// One recorded section: the grant it ran under, the shape of the scene
/// around it, and the lines its run said.
struct CamSection {
    name: String,
    granter: Uuid,
    mask: i32,
    item: Uuid,
    presence: bool,
    camera: bool,
    other: bool,
    departed: bool,
    says: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
    camera_pos: Option<[f32; 3]>,
    camera_rot: Option<[f32; 4]>,
}

/// The whole recording: the four sections in the order the oracle runs them.
struct CamRecording {
    sections: Vec<CamSection>,
}

impl CamRecording {
    fn section(&self, name: &str) -> &CamSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The one script source every section rez's, and the recording's tie to
/// it: the `script` line is the SHA-256 of this source's bytes.
const CAM_SOURCE: &str = include_str!("../../../../../fixtures/script-oracle/camera-getters.lsl");

/// The recording and its one input, every tie checked: the digest over the
/// recording, the pin, the engine name, the script hash tied to the input's
/// bytes, the section names and order, each section's grant, ids, presence,
/// fired cameras, departure flag, shout text and line counts.
fn cam_recording() -> CamRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/camera-getters.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/camera-getters.sha256");
    assert_eq!(
        cam_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script_hash = cam_sha256(CAM_SOURCE.as_bytes());

    let mut sections: Vec<CamSection> = Vec::new();
    let mut index: Option<usize> = None;
    let mut pin_seen = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert!(!pin_seen, "the recording holds two pin lines");
                pin_seen = true;
                assert_eq!(
                    words.next(),
                    Some(CAM_PIN),
                    "camera-getters.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                let at = sections.len();
                assert!(
                    at < CAM_SECTIONS.len(),
                    "camera-getters.txt holds a {at}th section"
                );
                assert_eq!(
                    name, CAM_SECTIONS[at],
                    "the sections are not in the recording order"
                );
                index = Some(at);
                sections.push(CamSection {
                    name: name.to_owned(),
                    granter: Uuid::nil(),
                    mask: -1,
                    item: Uuid::nil(),
                    presence: false,
                    camera: false,
                    other: false,
                    departed: false,
                    says: Vec::new(),
                    errors: Vec::new(),
                    camera_pos: None,
                    camera_rot: None,
                });
            }
            Some("engine") => {
                let at = expect_index(&index, "an engine line");
                let engine = words
                    .next()
                    .unwrap_or_else(|| panic!("an engine line has no name"));
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    engine, "InWorldz.Phlox",
                    "the {} section ran on {engine}, not the pin's default engine",
                    CAM_SECTIONS[at]
                );
            }
            Some("script") => {
                let at = expect_index(&index, "a script line");
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert!(words.next().is_none(), "a script line has extra words");
                assert_eq!(
                    hash, script_hash,
                    "the {} section's script is not the recording's one source",
                    CAM_SECTIONS[at]
                );
            }
            Some("grant") => {
                let at = expect_index(&index, "a grant line");
                let granter = cam_word::<Uuid>(
                    &mut words,
                    &format!("a {} grant line's granter", CAM_SECTIONS[at]),
                );
                let mask = cam_word::<i32>(
                    &mut words,
                    &format!("a {} grant line's mask", CAM_SECTIONS[at]),
                );
                assert!(words.next().is_none(), "a grant line has extra words");
                let (want_granter, want_mask) = CAM_GRANTS[at];
                assert_eq!(
                    (granter, mask),
                    (want_granter, want_mask),
                    "the {} section's grant is not the pinned one",
                    CAM_SECTIONS[at]
                );
                let section = &mut sections[at];
                section.granter = granter;
                section.mask = mask;
            }
            Some("item") => {
                let at = expect_index(&index, "an item line");
                let item = cam_word::<Uuid>(&mut words, "an item line's item");
                let asset_word = words
                    .next()
                    .unwrap_or_else(|| panic!("an item line has no asset word"));
                assert_eq!(
                    asset_word, "asset",
                    "an item line's second word is `{asset_word}`, not `asset`"
                );
                let asset = cam_word::<Uuid>(&mut words, "an item line's asset");
                assert!(words.next().is_none(), "an item line has extra words");
                let want_item = cam_id(0x480b_0100 + at as u64 + 1);
                let want_asset = cam_id(0x480b_0200 + at as u64 + 1);
                assert_eq!(
                    (item, asset),
                    (want_item, want_asset),
                    "the {} section's ids are not the pinned pair",
                    CAM_SECTIONS[at]
                );
                sections[at].item = item;
            }
            Some("presence") => {
                let at = expect_index(&index, "a presence line");
                let who = cam_word::<Uuid>(&mut words, "a presence line's id");
                let at_word = words
                    .next()
                    .unwrap_or_else(|| panic!("a presence line has no place word"));
                assert_eq!(
                    at_word, "at",
                    "a presence line's second word is `{at_word}`, not `at`"
                );
                let at_here = cam_triple(&mut words, "a presence line");
                assert!(words.next().is_none(), "a presence line has extra words");
                assert_eq!(
                    who,
                    Uuid::from_u128(CAM_GRANTER),
                    "the presence is not the granter"
                );
                assert_eq!(
                    at_here, CAM_GRANTER_AT,
                    "the presence is not at the pinned place"
                );
                sections[at].presence = true;
            }
            Some("camera") => {
                let at = expect_index(&index, "a camera line");
                let center = cam_triple(&mut words, "a camera line");
                let at_axis = cam_triple(&mut words, "a camera line");
                let left_axis = cam_triple(&mut words, "a camera line");
                let up_axis = cam_triple(&mut words, "a camera line");
                assert!(words.next().is_none(), "a camera line has extra words");
                assert_eq!(
                    center, CAM_CENTER_A,
                    "the fired center is not the pinned one"
                );
                assert_eq!(at_axis, CAM_AT_A, "the fired at-axis is not the pinned one");
                assert_eq!(
                    left_axis, CAM_LEFT_A,
                    "the fired left-axis is not the pinned one"
                );
                assert_eq!(up_axis, CAM_UP_A, "the fired up-axis is not the pinned one");
                sections[at].camera = true;
            }
            Some("other") => {
                let at = expect_index(&index, "an other line");
                let who = cam_word::<Uuid>(&mut words, "an other line's id");
                let at_word = words
                    .next()
                    .unwrap_or_else(|| panic!("an other line has no place word"));
                assert_eq!(
                    at_word, "at",
                    "an other line's second word is `{at_word}`, not `at`"
                );
                let at_here = cam_triple(&mut words, "an other line");
                assert!(words.next().is_none(), "an other line has extra words");
                assert_eq!(
                    who,
                    Uuid::from_u128(CAM_OTHER),
                    "the second viewer is not the pinned one"
                );
                assert_eq!(
                    at_here, CAM_OTHER_AT,
                    "the second viewer is not at the pinned place"
                );
                sections[at].other = true;
            }
            Some("camera-other") => {
                expect_index(&index, "a camera-other line");
                let center = cam_triple(&mut words, "a camera-other line");
                let at_axis = cam_triple(&mut words, "a camera-other line");
                let left_axis = cam_triple(&mut words, "a camera-other line");
                let up_axis = cam_triple(&mut words, "a camera-other line");
                assert!(
                    words.next().is_none(),
                    "a camera-other line has extra words"
                );
                assert_eq!(
                    center, CAM_CENTER_B,
                    "the other fired center is not the pinned one"
                );
                assert_eq!(
                    at_axis, CAM_AT_B,
                    "the other fired at-axis is not the pinned one"
                );
                assert_eq!(
                    left_axis, CAM_LEFT_B,
                    "the other fired left-axis is not the pinned one"
                );
                assert_eq!(
                    up_axis, CAM_UP_B,
                    "the other fired up-axis is not the pinned one"
                );
            }
            Some("departed") => {
                let at = expect_index(&index, "a departed line");
                assert!(words.next().is_none(), "a departed line has extra words");
                sections[at].departed = true;
            }
            Some("camera-pos") => {
                let at = expect_index(&index, "a camera-pos line");
                let pos = cam_triple(&mut words, "a camera-pos line");
                assert!(words.next().is_none(), "a camera-pos line has extra words");
                assert_eq!(
                    pos, CAM_CENTER_A,
                    "the recorded camera position is not the fired one"
                );
                sections[at].camera_pos = Some(pos);
            }
            Some("camera-rot") => {
                let at = expect_index(&index, "a camera-rot line");
                let rot = cam_quad(&mut words, "a camera-rot line");
                assert!(words.next().is_none(), "a camera-rot line has extra words");
                sections[at].camera_rot = Some(rot);
            }
            Some("said") => {
                let at = expect_index(&index, "a said line");
                let channel = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no channel"));
                assert_eq!(channel, "0", "a said line carries channel {channel}, not 0");
                let hex = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                sections[at].says.push(cam_hex_decode(hex));
            }
            Some("error") => {
                let at = expect_index(&index, "an error line");
                let hex = words
                    .next()
                    .unwrap_or_else(|| panic!("an error line has no hex"));
                assert!(words.next().is_none(), "an error line has extra words");
                sections[at].errors.push(cam_hex_decode(hex));
            }
            Some(_) => {
                panic!("camera-getters.txt holds an unrecognised line: {line}")
            }
            None => {}
        }
    }
    assert!(pin_seen, "camera-getters.txt holds no pin line");
    assert_eq!(
        sections.len(),
        CAM_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        CAM_SECTIONS.len()
    );
    // The shape ties: the presence, camera, other, departure and read lines
    // the sections carry are the pinned ones, the shout text is the pin's,
    // and the line counts are the pinned ones.
    for (at, section) in sections.iter().enumerate() {
        let want = [
            (false, false, false, false),
            (true, true, false, false),
            (true, true, false, true),
            (true, true, true, false),
        ][at];
        assert_eq!(
            (
                section.presence,
                section.camera,
                section.other,
                section.departed
            ),
            want,
            "the {} section's scene shape is not the pinned one",
            CAM_SECTIONS[at]
        );
        assert_eq!(
            section.says.len(),
            3,
            "the {} section said {} channel-0 lines, not 3",
            CAM_SECTIONS[at],
            section.says.len()
        );
        assert_eq!(
            section.errors.len(),
            CAM_ERRORS[at],
            "the {} section holds {} error lines, not {}",
            CAM_SECTIONS[at],
            section.errors.len(),
            CAM_ERRORS[at]
        );
        for error in &section.errors {
            assert_eq!(
                error, CAM_SHOUT,
                "the {} section's shout is not the pin's text",
                CAM_SECTIONS[at]
            );
        }
        if CAM_SECTIONS[at] == "granted" {
            assert!(
                section.camera_pos.is_some() && section.camera_rot.is_some(),
                "the granted section carries no direct camera reads"
            );
        } else {
            assert!(
                section.camera_pos.is_none() && section.camera_rot.is_none(),
                "the {} section carries direct camera reads it has no presence for",
                CAM_SECTIONS[at]
            );
        }
    }
    CamRecording { sections }
}

/// The section index a line after its `section` line belongs to.
fn expect_index(index: &Option<usize>, what: &str) -> usize {
    index.unwrap_or_else(|| panic!("camera-getters.txt holds {what} before any section"))
}

/// One fixed recording id, in the tool's `CamId` shape.
fn cam_id(low: u64) -> Uuid {
    Uuid::from_u128(low as u128)
}

/// One space-separated word of a line, parsed.
fn cam_word<'a, T: std::str::FromStr>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> T {
    let word = words.next().unwrap_or_else(|| panic!("{what} has no word"));
    word.parse()
        .unwrap_or_else(|_| panic!("{what} does not parse: {word}"))
}

/// The three floats of one recorded vector, as .NET round-trip text.
fn cam_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut values = [0f32; 3];
    for (index, slot) in values.iter_mut().enumerate() {
        *slot = cam_word(words, &format!("{what} value {index}"));
    }
    values
}

/// The four floats of one recorded rotation, as .NET round-trip text.
fn cam_quad<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut values = [0f32; 4];
    for (index, slot) in values.iter_mut().enumerate() {
        *slot = cam_word(words, &format!("{what} value {index}"));
    }
    values
}

/// The bytes one hex word of the recording holds.
fn cam_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is not hex"))
        .collect()
}

fn cam_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Two floats are the same float when neither is NaN or their bits are
/// equal — the scale replay's compare, the bit-exact one a direct read
/// comparison needs.
fn same_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

fn same_triple(left: [f32; 3], right: [f32; 3]) -> bool {
    left.iter()
        .copied()
        .zip(right)
        .all(|(a, b)| same_float(a, b))
}

fn same_quad(left: [f32; 4], right: [f32; 4]) -> bool {
    left.iter()
        .copied()
        .zip(right)
        .all(|(a, b)| same_float(a, b))
}

/// One stored part for the replay: the replay's own part uuid under the
/// recorded item id with the section's recorded grant, the script row
/// carrying the LSL types the grant read checks (as the frame tests' part
/// does), and the tool's owner.
fn cam_part(section: &CamSection) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(CAM_REPLAY_PART);
    part.owner_id = Uuid::from_u128(CAM_OWNER);
    let mut script = crate::xml::blank_item(1);
    script.item_id = section.item;
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = section.granter;
    script.perms_mask = section.mask;
    part.items.push(script);
    part
}

/// A frame holding one group with the section's part.
fn cam_frame(section: &CamSection) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cam_part(section)],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// One fired camera update, as the recording's `camera` lines carry it: the
/// walking update's shape with the camera words set, driven through the
/// frame's own `agent_update` — the call site the viewer's camera packet
/// rides — so the kept `Motion` words are the real path's.
fn cam_update(
    now: u64,
    sequence: u32,
    center: [f32; 3],
    at: [f32; 3],
    left: [f32; 3],
    up: [f32; 3],
) -> MotionUpdate {
    let mut update = walking_update(now, sequence, 0);
    update.camera_center = center;
    update.camera_at = at;
    update.camera_left = left;
    update.camera_up = up;
    update
}

/// The region start of the section's script through the frame, and the
/// notes channel the run's says arrive on — the controls replay's start,
/// over the one source every section rez's.
fn start_cam_script(
    frame: &TerrainFrame,
    section: &CamSection,
) -> (
    Vec<HostSay>,
    Vec<HostSay>,
    std::sync::mpsc::Receiver<RegionNote>,
    Arc<ScriptThread>,
) {
    let item = RegionScriptItem {
        item_id: section.item,
        part_id: Uuid::from_u128(CAM_REPLAY_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, CAM_SOURCE.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the {} section did not start: {other:?}", section.name),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + CAM_WAIT;
    while !finished {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => run.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                finished = ran
                    .iter()
                    .any(|&(event, ran_ok)| event == RanEvent::StateEntry && ran_ok)
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!(
                "the {} section's start did not finish within {CAM_WAIT:?}: {error}, \
                 after {} said lines",
                section.name,
                run.len()
            ),
        }
    }
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    (answer, run, rx, thread)
}

/// Every note the sink has already handed over, the controls frame tests'
/// read: a synchronous drive leaves its notes in the channel before its
/// reply.
fn drain_ready_notes(rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// The settle loop: wait for the recording's whole channel-0 list, then one
/// more window, so a late line lands where the compare below refuses it.
fn settle_cam(
    frame: &TerrainFrame,
    rx: &std::sync::mpsc::Receiver<RegionNote>,
    thread: &Arc<ScriptThread>,
    run: &mut Vec<HostSay>,
    what: &str,
) {
    let want = 3;
    let deadline = Instant::now() + CAM_WAIT;
    loop {
        let delivered = run.iter().filter(|say| say.channel == 0).count();
        if delivered >= want {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the {what} section delivered {delivered} channel-0 says of the recorded {want} \
             within {CAM_WAIT:?}"
        );
        wait_frames(frame, 2);
        thread.set_region_clock(None).expect("the clock was set");
        run.extend(drain_ready_notes(rx));
    }
    // One settle window past the last recorded say.
    wait_frames(frame, 2);
    thread.set_region_clock(None).expect("the clock was set");
    run.extend(drain_ready_notes(rx));
}

/// Every said line against the recording, byte for byte, by position: the
/// channel and the order are all the pin's.
fn assert_cam_says(what: &str, got: &[Vec<u8>], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} channel-0 lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say,
            want,
            "line {index} of the {what} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(say),
            String::from_utf8_lossy(want)
        );
    }
}

/// One section's whole replay: the part under the recorded grant, the
/// viewers logged in and arrived when the section has them, their cameras
/// driven through the frame's own update path, the departure when the
/// section carries one, the script run through the region-start path, every
/// channel-0 say and DEBUG_CHANNEL shout byte for byte, and the granted
/// section's kept camera words against the recording's direct reads.
fn run_cam_section(recording: &CamRecording, name: &str) {
    let section = recording.section(name);
    let frame = cam_frame(section);
    let granter = section.granter;
    if section.presence {
        login(&frame, granter, pose_at(CAM_GRANTER_AT));
        reuse(&frame, granter);
    }
    if section.camera {
        let base = clock_ms(Instant::now());
        frame
            .agent_update(
                granter,
                cam_update(base, 1, CAM_CENTER_A, CAM_AT_A, CAM_LEFT_A, CAM_UP_A),
            )
            .expect("the frame is running");
        wait_frames(&frame, 2);
    }
    if section.other {
        login(&frame, Uuid::from_u128(CAM_OTHER), pose_at(CAM_OTHER_AT));
        reuse(&frame, Uuid::from_u128(CAM_OTHER));
        let base = clock_ms(Instant::now());
        frame
            .agent_update(
                Uuid::from_u128(CAM_OTHER),
                cam_update(base, 1, CAM_CENTER_B, CAM_AT_B, CAM_LEFT_B, CAM_UP_B),
            )
            .expect("the frame is running");
        wait_frames(&frame, 2);
    }
    if section.departed {
        // The departure the pin's `Close` ran: the frame's own removal, the
        // presence gone from the map the getters' lookup reads.
        let leaving = frame
            .remove(granter)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the removal was answered");
        assert!(
            leaving.is_some(),
            "the {} section's granter was not in the frame to leave",
            name
        );
    }
    let (answer, mut run, rx, thread) = start_cam_script(&frame, section);
    // The answer is the run's head: the first drive's says, in order.
    assert!(
        run.starts_with(&answer),
        "the {} section's answer is not the head of its run: the answer holds {} lines, the run {}",
        name,
        answer.len(),
        run.len()
    );
    settle_cam(&frame, &rx, &thread, &mut run, name);
    let got: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| say.message.clone())
        .collect();
    assert_cam_says(name, &got, &section.says);
    let shouted: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| say.message.clone())
        .collect();
    assert_eq!(
        shouted, section.errors,
        "the {} section shouted different DEBUG_CHANNEL lines",
        name
    );
    if name == "granted" {
        // The kept camera words against the recording's direct reads, bit
        // for bit: the position and the rotation the granter's presence
        // held, read through the frame's own request loop.
        let state = frame
            .camera_state(granter)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the state was read");
        let state = state.unwrap_or_else(|| panic!("the granter has no presence to read"));
        let want_pos = section
            .camera_pos
            .expect("the parse holds the camera-pos line");
        let want_rot = section
            .camera_rot
            .expect("the parse holds the camera-rot line");
        assert!(
            same_triple(state.camera_center, want_pos),
            "the kept camera center is {:?}, the pin's presence held {:?}",
            state.camera_center,
            want_pos
        );
        assert!(
            same_quad(state.camera_rotation, want_rot),
            "the kept camera rotation is {:?}, the pin's presence held {:?}",
            state.camera_rotation,
            want_rot
        );
        // The second viewer's camera rode along untouched: the distractor
        // was really in the scene with its own camera, and the getters
        // answered the granter's, not this.
        let other_state = frame
            .camera_state(Uuid::from_u128(CAM_OTHER))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the state was read")
            .unwrap_or_else(|| panic!("the second viewer has no presence to read"));
        assert!(
            same_triple(other_state.camera_center, CAM_CENTER_B),
            "the second viewer's kept camera center is {:?}",
            other_state.camera_center
        );
    }
    if section.departed {
        // The departed granter holds no presence: the read answers `None`,
        // the map state the getter's lookup found empty.
        let state = frame
            .camera_state(granter)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the state was read");
        assert!(
            state.is_none(),
            "the departed granter still holds a presence"
        );
    }
}

/// The no-grant section: the zero granter and the empty mask. Both getters
/// answer the body's own zero with no shout — the pin's null-granter legs
/// (2157-2159, 2173-2175) — and no presence is in the scene.
#[test]
fn the_no_grant_section_matches_the_phlox_recording() {
    let recording = cam_recording();
    run_cam_section(&recording, "no-grant");
}

/// The wrong-bit section: the granter named with the take-controls bit and
/// no camera bit, a presence in the scene with a driven camera the gate
/// must never read. Both getters run the pin's `ScriptShoutError` — the
/// shout text compared here byte for byte, one per call — and answer the
/// zero (2160-2165, 2176-2181).
#[test]
fn the_wrong_bit_section_shouts_the_pins_text_and_answers_zero() {
    let recording = cam_recording();
    run_cam_section(&recording, "wrong-bit");
}

/// The left-region section: the granter named with the camera bit, the
/// presence added with a driven camera and then removed before the pump.
/// The pin's lookup answers null (2166, 2182), so both getters answer the
/// zero with no shout — an implementation that kept the last camera or read
/// a body position would say the driven values here.
#[test]
fn the_left_region_section_matches_the_phlox_recording() {
    let recording = cam_recording();
    run_cam_section(&recording, "left-region");
}

/// The granted section: the granter's own camera — center and rotation —
/// answered to the script and read back bit for bit against the pin's
/// direct reads, with the second viewer's other camera beside it: the
/// answers are the granter's fired words, not the other viewer's and not a
/// body position.
#[test]
fn the_granted_section_answers_the_granters_camera_and_not_the_other_viewers() {
    let recording = cam_recording();
    run_cam_section(&recording, "granted");
}
