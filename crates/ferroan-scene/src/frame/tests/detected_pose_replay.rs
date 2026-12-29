// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q494's detected pose and touch geometry recording against the pin:
//! `fixtures/script-oracle/detected-pose.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge serves (D39: the frame owns the
//! answers, and the script thread blocks for each one while this frame thread
//! answers).
//!
//! The recording holds three sections, and the row's four cases between them:
//! `surface` (a touch on a face with the viewer's surface data), `nosurface`
//! (the same touch with the surface arguments null) and `grab` (a grab update
//! folded onto the repeat already waiting, whose offset the next repeat
//! carries). The first two sections' script reads all ten getters three times —
//! in a `state_entry` before any event has carried a detect array, then at
//! index 0, the record the touch posted, and then at index 1, one past the
//! count — so the row's fourth case, an index past the count, rides inside
//! those sections beside a fifth this row adds — a session with nothing
//! published — and the
//! grab section's reads ride the folded record. The `state_entry`'s ten reads
//! are the row's one reading that runs before any post, and so the one that
//! turns `running_detect`'s absent-session fallback into a refusal red.
//!
//! Every said line is compared byte for byte, and the input is the recording's
//! own detect record: the replay posts the record the pin posted through the
//! public post seam, the script thread publishes it where a drive hands the
//! event's head to its handler (`SharedRuntime::publish_detect`), and the frame
//! answers each of the ten calls from it. So a getter that read the wrong
//! field, answered identity where the pin answers the all-zero quaternion, kept
//! a stale record across an event, or refused a session that published none,
//! fails here by name. The publication is compared against the record that was
//! posted, which is what ties the two halves of the row together.
//!
//! What this replay does not carry is the population side: no Ferroan code
//! builds a detect record from a presence yet, so the record the replay posts is
//! the pin's, read off the file, and `DetectParams.Populate`'s copies — the
//! avatar's absolute position into `Pos`, and the normalising rotation
//! conversion — are recorded and not reproduced. docs/found/Q494.md says so.

use super::*;
use ferroan_scripting::{DetectRecord, DetectVars, ObjectEvent, ObjectPost, RegionNote, SessionId};
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const POSE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a sink note or a frame answer.
const POSE_WAIT: Duration = Duration::from_secs(60);

/// The recorded part and item of the replay. The recording's own prim uuid is
/// the harness's and is not compared: the replay builds its own part, and what
/// it has in common with the run's is the place and the record.
const POSE_ROOT_UUID: u128 = 0x494_0001;
const POSE_ITEM: u128 = 0x494_0011;

/// The frozen clock's base. The grab section's repeats are 100 ms apart from
/// it, as the pin's `TOUCH_INTERVAL` is from its own run's.
const POSE_BASE_MS: u64 = 5_000;

/// The toucher, its place, the prim's place and the folded grab offset, each
/// the recording's own header lines give and each asserted against here. The
/// three stand-ins are what make the record's position tellable from the
/// prim's, and the fold's offset tellable from zero.
const POSE_TOUCHER: &str = "00000000-0000-0000-0000-000000006666";
const POSE_TOUCHER_AT: [f32; 3] = [30.25, 61.5, 44.75];
const POSE_PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];
const POSE_GRAB_OFFSET: [f32; 3] = [1.5, -2.5, 3.5];

/// The surface data the recording's two surface sections injected, and the
/// invalid values a touch with no surface data carries (`initializeSurfaceTouch`,
/// `Helpers.cs` 156-164).
const POSE_FACE: i32 = 2;
const POSE_ST: [f32; 3] = [0.25, 0.75, 0.0];
const POSE_UV: [f32; 3] = [0.5, 0.25, 0.0];
const POSE_NORMAL: [f32; 3] = [0.0, 0.0, 1.0];
const POSE_BINORMAL: [f32; 3] = [-1.0, 0.0, 0.0];
const POSE_TOUCH_POS: [f32; 3] = [13.75, 41.25, 24.5];
const POSE_INVALID_FACE: i32 = -1;
const POSE_INVALID_TEXCOORD: [f32; 3] = [-1.0, -1.0, 0.0];

/// The ten getters' say keys, in the row's own order, as `PoseReads` spells
/// them: the four pose fields, then the six touch-surface ones under the
/// abbreviations the script uses.
const POSE_KEYS: [&str; 10] = [
    "pos",
    "vel",
    "grab",
    "rot",
    "uv",
    "face",
    "tpos",
    "tnormal",
    "tbinormal",
    "st",
];

/// The recording's script file: both halves behind a `// == <name> ==` marker,
/// each hashed into the recording's own `script` line.
const POSE_LSL: &str = include_str!("../../../../../fixtures/script-oracle/detected-pose.lsl");

// ── The recording ────────────────────────────────────────────────────────────

/// One detect record of a section, with the event the engine posted it on.
struct PoseRecord {
    event: String,
    record: DetectRecord,
}

/// One recorded section: its says in order, the detect records in order, and
/// the two header lines that say what the run injected.
struct PoseSection {
    name: String,
    surface: Option<bool>,
    grab_offset: Option<[f32; 3]>,
    says: Vec<Vec<u8>>,
    records: Vec<PoseRecord>,
    queue: Option<usize>,
}

/// The parsed recording.
struct PoseRecording {
    pin: String,
    engine: String,
    sections: Vec<PoseSection>,
}

/// The recording, parsed; its digest, its two script hashes and every section's
/// shape asserted.
fn pose_recording() -> PoseRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/detected-pose.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/detected-pose.sha256");
    let want = digest
        .trim()
        .trim_start_matches("SHA-256 (")
        .trim_end_matches(')');
    assert_eq!(
        pose_sha256(bytes),
        want,
        "the recording's digest does not cover it"
    );

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut sections: Vec<PoseSection> = Vec::new();
    let mut scripts: Vec<(String, String)> = Vec::new();

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.first().copied() {
            Some("pin") => pin = pose_word(&words, "pin").to_owned(),
            Some("engine") => engine = pose_word(&words, "engine").to_owned(),
            Some("script") => {
                assert_eq!(words.len(), 3, "a script line has extra words: {line}");
                scripts.push((words[1].to_owned(), words[2].to_owned()));
            }
            Some("toucher") => {
                assert_eq!(
                    words[1], POSE_TOUCHER,
                    "the recording's toucher is not the one the replay touches with"
                );
                assert_eq!(
                    pose_at(&words, "toucher"),
                    POSE_TOUCHER_AT,
                    "the recording's toucher is not where the record says it is"
                );
            }
            Some("prim") => {
                assert_eq!(
                    pose_at(&words, "prim"),
                    POSE_PRIM_AT,
                    "the recording's prim is not at the place the replay builds it"
                );
            }
            Some("section") => {
                assert_eq!(words.len(), 2, "a section line has extra words: {line}");
                sections.push(PoseSection {
                    name: words[1].to_owned(),
                    surface: None,
                    grab_offset: None,
                    says: Vec::new(),
                    records: Vec::new(),
                    queue: None,
                });
            }
            Some("surface") if words.len() == 2 && words[1] == "none" => {
                pose_current(&mut sections).surface = Some(false);
            }
            // `surface face <n> st <v> uv <v> normal <v> binormal <v>
            // position <v>`, each vector one comma-separated token.
            Some("surface") => {
                let section = pose_current(&mut sections);
                section.surface = Some(true);
                assert_eq!(words[1], "face", "a surface line does not name the face");
                let face: i32 = words[2].parse().expect("the surface face is a number");
                assert_eq!(
                    face, POSE_FACE,
                    "the run touched face {face}, not {POSE_FACE}"
                );
                let mut index = 3;
                for (key, want) in [
                    ("st", POSE_ST),
                    ("uv", POSE_UV),
                    ("normal", POSE_NORMAL),
                    ("binormal", POSE_BINORMAL),
                    ("position", POSE_TOUCH_POS),
                ] {
                    assert_eq!(
                        words[index], key,
                        "a surface line's {index}th word is not {key}"
                    );
                    assert_eq!(
                        pose_triple(words[index + 1]),
                        want,
                        "the run injected {want:?} as {key}, and not that"
                    );
                    index += 2;
                }
                assert_eq!(index, words.len(), "a surface line has extra words: {line}");
            }
            // The offset the run folded, written with the shared `V` — three
            // space-separated floats, as the toucher and prim lines are, and not
            // with the record lines' comma-separated `V3`.
            Some("grab-offset") => {
                assert_eq!(words.len(), 4, "a grab-offset line has extra words: {line}");
                let mut at = [0.0f32; 3];
                for (offset, part) in at.iter_mut().enumerate() {
                    *part = words[1 + offset]
                        .parse()
                        .unwrap_or_else(|error| panic!("the grab offset is not a float: {error}"));
                }
                pose_current(&mut sections).grab_offset = Some(at);
            }
            // The engine's own event trace, free text this replay does not read:
            // what it compares is the says and the records.
            Some("event") => {}
            Some("detect") => pose_detect(&mut sections, &words, line),
            Some("said") => {
                assert_eq!(words.len(), 3, "a said line has extra words: {line}");
                let channel: i32 = words[1].parse().expect("the said channel is a number");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                pose_current(&mut sections)
                    .says
                    .push(pose_hex_decode(words[2]));
            }
            Some("queue") => {
                assert_eq!(words.len(), 2, "a queue line has extra words: {line}");
                let count: usize = words[1].parse().expect("the queue count is a number");
                pose_current(&mut sections).queue = Some(count);
            }
            other => panic!("unknown line in detected-pose.txt: {other:?}"),
        }
    }

    assert_eq!(pin, POSE_PIN, "the recording is not of the project's pin");
    assert_eq!(engine, "InWorldz.Phlox", "the recording ran on {engine}");
    assert_eq!(
        scripts,
        vec![
            (String::from("pose"), pose_script_hash("pose")),
            (String::from("grab"), pose_script_hash("grab")),
        ],
        "the recording's script hashes are not the file's"
    );
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        ["surface", "nosurface", "grab"],
        "the recording's sections are not the row's three"
    );
    for section in &sections {
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events queued",
            section.name
        );
        assert!(
            !section.says.is_empty(),
            "the {} section recorded no says",
            section.name
        );
        assert!(
            !section.records.is_empty(),
            "the {} section recorded no detect record",
            section.name
        );
    }
    PoseRecording {
        pin,
        engine,
        sections,
    }
}

/// The section the parse is filling. Every line but the five header ones
/// belongs to the section above it.
fn pose_current(sections: &mut [PoseSection]) -> &mut PoseSection {
    sections
        .last_mut()
        .expect("a detected-pose.txt line before any section")
}

/// The one value a two-word header line holds.
fn pose_word<'a>(words: &'a [&'a str], what: &str) -> &'a str {
    assert_eq!(words.len(), 2, "a {what} line has extra words");
    words[1]
}

/// The `<x> <y> <z>` a `toucher` or `prim` line ends with, space separated.
fn pose_at(words: &[&str], what: &str) -> [f32; 3] {
    let at = words
        .iter()
        .position(|word| *word == "at")
        .unwrap_or_else(|| panic!("a {what} line has no `at`"));
    assert_eq!(
        words.len(),
        at + 4,
        "a {what} line has extra words after its position"
    );
    let mut parts = [0.0f32; 3];
    for (offset, part) in parts.iter_mut().enumerate() {
        *part = words[at + 1 + offset]
            .parse()
            .unwrap_or_else(|error| panic!("a {what} position is not a float: {error}"));
    }
    parts
}

/// A `detect` line: either the event's count line or one record's fields.
fn pose_detect(sections: &mut [PoseSection], words: &[&str], line: &str) {
    let event = words
        .get(1)
        .unwrap_or_else(|| panic!("a detect line has no event"))
        .to_string();
    assert!(
        words.len() >= 3,
        "a detect line has neither a count nor an index: {line}"
    );
    if words.len() == 3 {
        // The count line. A null array is recorded as `null` and not as the
        // empty one, because the engine's post path always carries an array
        // (`ConvertDetectParams` turns even a null into `Array.Empty`,
        // `PhloxEngine.cs` 2477-2479), so a null here would mean the post did
        // not come through that path.
        assert_ne!(
            words[2], "null",
            "the recorded {event} post carried no detect array"
        );
        let count: usize = words[2].parse().expect("the detect count is a number");
        assert_eq!(
            count, 1,
            "the recorded {event} carries {count} records, not one"
        );
        return;
    }
    assert_eq!(
        words[2], "0",
        "the recorded {event} carries more than one record"
    );
    assert_eq!(
        (words.len() - 3) % 2,
        0,
        "a detect record line has a bare word: {line}"
    );
    let section = pose_current(sections);
    section.records.push(PoseRecord {
        event: event.clone(),
        record: pose_record(&words[3..]),
    });
    assert_eq!(
        section.records.last().map(|r| r.event.as_str()),
        Some(event.as_str())
    );
}

/// One detect record line's fields, in the order `Sets/DetectedPose.cs` writes
/// them: alternating key and value, every vector one comma-separated token.
fn pose_record(words: &[&str]) -> DetectRecord {
    let mut key = String::new();
    let mut owner = String::new();
    let mut group = String::new();
    let mut kind = 0;
    let mut link_number = 0;
    let mut pos = [0.0f32; 3];
    let mut rot = [0.0f32; 4];
    let mut vel = [0.0f32; 3];
    let mut grab = [0.0f32; 3];
    let mut touch_face = 0;
    let mut touch_st = [0.0f32; 3];
    let mut touch_uv = [0.0f32; 3];
    let mut touch_pos = [0.0f32; 3];
    let mut touch_normal = [0.0f32; 3];
    let mut touch_binormal = [0.0f32; 3];
    let mut index = 0;
    while index < words.len() {
        let field = words[index];
        let value = *words
            .get(index + 1)
            .unwrap_or_else(|| panic!("the detect field {field} has no value"));
        index += 2;
        match field {
            "key" => key = value.to_owned(),
            "owner" => owner = value.to_owned(),
            "group" => group = value.to_owned(),
            "type" => kind = value.parse().expect("the record's type is a number"),
            "linknum" => link_number = value.parse().expect("the record's link number is a number"),
            "pos" => pos = pose_triple(value),
            "rot" => rot = pose_quad(value),
            "vel" => vel = pose_triple(value),
            "grab" => grab = pose_triple(value),
            "face" => touch_face = value.parse().expect("the record's face is a number"),
            "st" => touch_st = pose_triple(value),
            "uv" => touch_uv = pose_triple(value),
            "touchpos" => touch_pos = pose_triple(value),
            "touchnormal" => touch_normal = pose_triple(value),
            "touchbinormal" => touch_binormal = pose_triple(value),
            other => panic!("unknown field in a detect record line: {other}"),
        }
    }
    DetectRecord {
        key,
        owner,
        group,
        // The record's name is not on the line: it is a presence's first and
        // last name with a space between them, and this file's lines are
        // whitespace-separated, so a space inside a field would split a line no
        // reader could put back. It is Q493's field (llDetectedName) and not
        // this row's, so nothing here reads it.
        name: String::new(),
        kind,
        pos,
        rot,
        grab,
        vel,
        link_number,
        touch_face,
        touch_st,
        touch_uv,
        touch_pos,
        touch_normal,
        touch_binormal,
    }
}

/// Three comma-separated floats, the recording's `V3`.
fn pose_triple(text: &str) -> [f32; 3] {
    let mut parts = text.split(',');
    let mut next = || {
        parts
            .next()
            .unwrap_or_else(|| panic!("{text} holds fewer than three floats"))
            .parse()
            .unwrap_or_else(|error| panic!("{text} is not three floats: {error}"))
    };
    [next(), next(), next()]
}

/// Four comma-separated floats, the recording's rotation quad.
fn pose_quad(text: &str) -> [f32; 4] {
    let mut parts = text.split(',');
    let mut next = || {
        parts
            .next()
            .unwrap_or_else(|| panic!("{text} holds fewer than four floats"))
            .parse()
            .unwrap_or_else(|error| panic!("{text} is not four floats: {error}"))
    };
    [next(), next(), next(), next()]
}

fn pose_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One recorded `said` line's hex, decoded over the **bytes** and not over
/// string offsets. A byte-offset slice into a `str` panics with "not a char
/// boundary" when an offset lands inside a multi-byte character, which names
/// nothing about the token; the tool writes these as the hex of the say's own
/// bytes, so ASCII is what they are by construction and anything else is a
/// damaged fixture that should say so.
fn pose_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

/// One half of `detected-pose.lsl`, by the marker line the tool writes — the
/// exact text the run hashed into the recording's `script` line.
fn pose_script(name: &str) -> Vec<u8> {
    let marker = format!("// == {name} ==");
    let mut source = String::new();
    let mut inside = false;
    for line in POSE_LSL.lines() {
        if line == marker {
            inside = true;
            continue;
        }
        if inside && line.starts_with("// == ") {
            break;
        }
        if inside {
            source.push_str(line);
            source.push('\n');
        }
    }
    assert!(inside, "detected-pose.lsl holds no {name} script");
    source.into_bytes()
}

/// The hash of one half, as the recording's `script` line holds it.
fn pose_script_hash(name: &str) -> String {
    pose_sha256(&pose_script(name))
}

// ── The frame, the thread and the drive ──────────────────────────────────────

/// One stored part for the replay: a blank part with the replay's uuid, holding
/// one running LSL item — the start's own re-read requires it.
fn pose_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(POSE_ROOT_UUID);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(POSE_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The region ini the frame opens on: the startup keys the probes' frames
/// carry, and no zone key — this row reads no clock.
fn pose_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding the replay's one part.
fn pose_frame() -> TerrainFrame {
    let groups = Arc::new(vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![pose_part()],
    }]);
    TerrainFrame::with_object_settings(
        None,
        None,
        groups,
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        pose_config(),
    )
    .expect("the frame opened")
}

/// The script thread's handle, as the replay drives it: the frozen clock and
/// the posted object events run on the thread, as the pin's harness runs them.
fn pose_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The region start of the replay item through the frame, frozen at the base
/// before it runs. Returns the start's says and the sink's channel.
fn start_pose_script(
    frame: &TerrainFrame,
    script: &str,
) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(POSE_ITEM),
        part_id: Uuid::from_u128(POSE_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let source = pose_script(script);
    let outcome = frame
        .start_region_script(item, &source, true, sink, shipped_layout())
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    let says = match outcome {
        RegionScriptOutcome::Started { says, finished, .. } => {
            // Whether the start's own event ran a handler is the caller's to
            // check, not this helper's: the pose script carries a `state_entry`
            // and says its ten reads, and the grab script carries none and says
            // nothing, and each test compares the start's says with its own
            // section's first lines.
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and drain. A capped drain would leave the
/// comparison resting on a half-run session.
fn pose_pump(thread: &ScriptThread, item: Uuid, now: u64, what: &str) {
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the {what} pump failed: {error}"));
    assert!(
        !report.capped,
        "the {what} drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread.session_state(item).unwrap().is_some(),
        "the {what} session is not held at {now}"
    );
}

/// Every say the sink hands over, up to `want` lines, in order.
fn pose_collect_says(rx: &mpsc::Receiver<RegionNote>, want: usize, what: &str) -> Vec<Vec<u8>> {
    let mut got = Vec::new();
    while got.len() < want {
        match rx.recv_timeout(POSE_WAIT) {
            Ok(RegionNote::Says(says)) => {
                for say in says {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} drive said on channel {}",
                        say.channel
                    );
                    got.push(say.message);
                }
            }
            // The event trace rides the same sink and is not a say.
            Ok(RegionNote::Ran(_)) => continue,
            Ok(other) => panic!("the {what} note is not a say: {other:?}"),
            Err(error) => panic!(
                "only {} of the {what} {} says arrived: {error}",
                got.len(),
                want
            ),
        }
    }
    got
}

/// Post one object event through the public seam, as the pin's grab path posts
/// it.
fn pose_post(thread: &ScriptThread, post: ObjectPost, what: &str) {
    thread
        .post_object(Uuid::from_u128(POSE_ITEM), post)
        .unwrap_or_else(|error| panic!("the {what} post was refused: {error}"));
}

/// The detect array the session's running event published, which is what the
/// frame answers the ten reads from.
fn pose_published(thread: &ScriptThread, item: Uuid) -> DetectVars {
    thread
        .shared_runtime()
        .detect(SessionId::Item(item))
        .unwrap_or_else(|| panic!("the session published no detect array"))
        .as_ref()
        .clone()
}

/// A `touch_start` post carrying one record.
fn pose_touch_start(record: &DetectRecord) -> ObjectPost {
    ObjectPost {
        event: ObjectEvent::TouchStart,
        grab_update: false,
        pos: [0.0; 3],
        detect: DetectVars::one(record.clone()),
    }
}

/// Compare a run's says with the recording's, line for line and byte for byte.
fn pose_compare(got: &[Vec<u8>], want: &[Vec<u8>], what: &str) {
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        want.len()
    );
    for (index, (want, got)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            got,
            want,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(got),
            String::from_utf8_lossy(want)
        );
    }
}

/// The ten say lines of one read, checked against the ten values a record's
/// fields answer: the four pose fields as the record holds them, the six
/// touch-surface ones as the record holds them, every one through the LSL
/// string forms the script's own casts produce.
fn pose_expect_reads(prefix: &str, record: &DetectRecord, says: &[Vec<u8>], what: &str) {
    assert_eq!(
        says.len(),
        10,
        "the {what} read is not ten lines: {}",
        says.len()
    );
    let want = [
        format!("{prefix}{} <{}>", POSE_KEYS[0], pose_lsl_vec(record.pos)),
        format!("{prefix}{} <{}>", POSE_KEYS[1], pose_lsl_vec(record.vel)),
        format!("{prefix}{} <{}>", POSE_KEYS[2], pose_lsl_vec(record.grab)),
        format!("{prefix}{} {}", POSE_KEYS[3], pose_lsl_rot(record.rot)),
        format!(
            "{prefix}{} <{}>",
            POSE_KEYS[4],
            pose_lsl_vec(record.touch_uv)
        ),
        format!("{}{} {}", prefix, POSE_KEYS[5], record.touch_face),
        format!(
            "{prefix}{} <{}>",
            POSE_KEYS[6],
            pose_lsl_vec(record.touch_pos)
        ),
        format!(
            "{prefix}{} <{}>",
            POSE_KEYS[7],
            pose_lsl_vec(record.touch_normal)
        ),
        format!(
            "{prefix}{} <{}>",
            POSE_KEYS[8],
            pose_lsl_vec(record.touch_binormal)
        ),
        format!(
            "{prefix}{} <{}>",
            POSE_KEYS[9],
            pose_lsl_vec(record.touch_st)
        ),
    ];
    for (index, (line, want)) in says.iter().zip(&want).enumerate() {
        let line = String::from_utf8_lossy(line).into_owned();
        assert_eq!(
            line, *want,
            "the {what} read's line {index} ({}) is not the record's field's answer",
            POSE_KEYS[index]
        );
    }
}

/// A vector as LSL's `(string)` spells it: five decimals, comma and a space.
fn pose_lsl_vec(value: [f32; 3]) -> String {
    [value[0], value[1], value[2]]
        .iter()
        .map(|part| format!("{part:.5}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A rotation as LSL's `(string)` spells it, brackets included: the same four
/// terms and the same five decimals, which is where the pin's two quaternion
/// conversions show — the invalid record's all-zero default reads back as
/// `(0, 0, 0, 0)` and a presence's identity as `(0, 0, 0, 1)`.
fn pose_lsl_rot(value: [f32; 4]) -> String {
    let terms = [value[0], value[1], value[2], value[3]]
        .iter()
        .map(|term| format!("{term:.5}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("<{terms}>")
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording is the pin's, its two scripts are the file's, and each section
/// carries the facts the row names: the surface section's six injected surface
/// fields, the no-surface section's invalid ones, and the grab section's folded
/// offset. The past-the-count case is asserted on the says, where the pin's own
/// script put it, beside the in-range rotation that tells the pin's two
/// quaternion conversions apart.
#[test]
fn the_detected_pose_recording_carries_the_rows_four_cases() {
    let recording = pose_recording();
    assert_eq!(recording.pin, POSE_PIN);
    assert_eq!(recording.engine, "InWorldz.Phlox");

    let surface = &recording.sections[0];
    let nosurface = &recording.sections[1];
    let grab = &recording.sections[2];

    // A touch on a face: the six surface fields are the ones the run injected,
    // and the record's position is the toucher's and not the prim's, which the
    // two constants stand far enough apart to tell apart.
    assert_eq!(surface.surface, Some(true), "the surface section's line");
    assert_eq!(surface.records[0].event, "TOUCH_START");
    let record = &surface.records[0].record;
    assert_eq!(record.touch_face, POSE_FACE, "the touched face");
    assert_eq!(record.touch_st, POSE_ST, "the touch ST");
    assert_eq!(record.touch_uv, POSE_UV, "the touch UV");
    assert_eq!(record.touch_normal, POSE_NORMAL, "the touch normal");
    assert_eq!(record.touch_binormal, POSE_BINORMAL, "the touch binormal");
    assert_eq!(record.touch_pos, POSE_TOUCH_POS, "the touch position");
    assert_eq!(
        record.pos, POSE_TOUCHER_AT,
        "the record's position is not the toucher's"
    );
    assert_ne!(
        record.pos, POSE_PRIM_AT,
        "the record's position is the prim's"
    );
    assert_eq!(
        record.key, POSE_TOUCHER,
        "the record's key is not the toucher's"
    );
    assert_eq!(
        record.owner, POSE_TOUCHER,
        "the record's owner is not the toucher's"
    );
    assert_eq!(
        record.grab, [0.0f32; 3],
        "touch_start carries a grab offset"
    );
    // The section's first ten says are the `state_entry`'s, made before any
    // event has carried a detect array: the invalid record's ten answers, and
    // the script not killed — which is what tells an answered absent record
    // from a refused call, the row's fifth case.
    pose_expect_reads(
        "s ",
        &DetectRecord::default(),
        &surface.says[..10],
        "state_entry reads",
    );
    pose_expect_reads("", record, &surface.says[10..20], "surface");

    // A touch with no surface data: the six surface fields are the pin's
    // invalid defaults, and the pose fields are still the toucher's — which is
    // what tells this case apart from an index past the count, where all ten
    // answers are the invalid record's.
    assert_eq!(
        nosurface.surface,
        Some(false),
        "the no-surface section's line"
    );
    let bare = &nosurface.records[0].record;
    assert_eq!(bare.touch_face, POSE_INVALID_FACE, "the invalid face");
    assert_eq!(bare.touch_st, POSE_INVALID_TEXCOORD, "the invalid ST");
    assert_eq!(bare.touch_uv, POSE_INVALID_TEXCOORD, "the invalid UV");
    assert_eq!(
        [bare.touch_normal, bare.touch_binormal, bare.touch_pos],
        [[0.0f32; 3], [0.0; 3], [0.0; 3]],
        "the no-surface record's normal, binormal and touch position are not zero"
    );
    assert_eq!(
        bare.pos, record.pos,
        "the two touches disagree on the position"
    );
    assert_eq!(bare.key, record.key, "the two touches disagree on the key");
    pose_expect_reads(
        "s ",
        &DetectRecord::default(),
        &nosurface.says[..10],
        "state_entry reads",
    );
    pose_expect_reads("", bare, &nosurface.says[10..20], "no-surface");

    // A grab: the folded offset is on the record that carries it and not on the
    // touch's own, which names zero.
    assert_eq!(
        grab.grab_offset,
        Some(POSE_GRAB_OFFSET),
        "the grab-offset line"
    );
    assert_eq!(
        grab.records[0].record.grab, [0.0f32; 3],
        "the touch_start carried an offset"
    );
    assert!(
        grab.records
            .iter()
            .any(|r| r.record.grab == POSE_GRAB_OFFSET),
        "no recorded event carries the folded grab offset"
    );
    assert!(
        grab.records.iter().any(|r| r.event == "TOUCH"),
        "the grab section recorded no touch repeat"
    );
    pose_expect_reads(
        "t ",
        &grab.records[0].record,
        &grab.says[1..11],
        "the grab touch",
    );
    pose_expect_reads(
        "g ",
        &grab.records[1].record,
        &grab.says[12..22],
        "the first repeat",
    );
    // The second repeat's reads answer the folded record, whose grab is the
    // offset the run injected: the one reading the whole section turns on.
    pose_expect_reads(
        "g ",
        &grab.records[2].record,
        &grab.says[23..33],
        "the second repeat",
    );

    // An index past the count, on the surface section's second ten reads: they
    // answer the invalid record, and among them the rotation answers the
    // all-zero quaternion `DetectVariables.Rot` defaults to
    // (`DetectVariables.cs` 292) and not the identity the presence's own
    // rotation is normalised into (`LSL_Types.cs` 722-731). That pair of
    // readings is the asymmetry `detect.rs`'s `DETECT_ZERO_ROTATION` names, and
    // the one that tells an absent record from a present one whose rotation is
    // zero.
    let invalid = DetectRecord::default();
    pose_expect_reads(
        "far ",
        &invalid,
        &surface.says[20..30],
        "the far surface reads",
    );
    let far_rot = String::from_utf8_lossy(&surface.says[23]).into_owned();
    assert!(
        far_rot.starts_with("far rot <0.00000, 0.00000, 0.00000, 0.00000>"),
        "the far rotation said {far_rot:?}, not the all-zero quaternion"
    );
    // The in-range rotation is the presence's own and not the out-of-range
    // record's default: the recorded `rot` field is `0, 0, 0.021197397,
    // 0.9997753`, whose terms square and sum to one, so the pin stored it
    // normalised. That is the measured half of the asymmetry — the identity
    // branch of the normalising conversion is not reached, because the rotation
    // on the way in was not all zeros, which is why `detect.rs` names the
    // identity value in prose and carries no constant for it.
    let near_rot = String::from_utf8_lossy(&surface.says[13]).into_owned();
    assert_ne!(
        near_rot, "rot <0.00000, 0.00000, 0.00000, 0.00000>",
        "the in-range rotation answered the out-of-range record's default"
    );
    let norm: f32 = record
        .rot
        .iter()
        .map(|term| term * term)
        .sum::<f32>()
        .sqrt();
    assert!(
        (norm - 1.0).abs() < 1e-6,
        "the recorded rotation's norm is {norm}, not one: the pin stored it \
         normalised, and the record the replay posts must hold what it stored"
    );
    // The section holds exactly one event's worth beside the start's: the pose
    // script has no `touch` handler, so nothing repeats, and the three ten-line
    // reads are the `state_entry`'s, the touch's in-range reads and its far
    // ones.
    assert_eq!(
        surface.says.len(),
        30,
        "the surface section recorded {} says, not thirty",
        surface.says.len()
    );
    assert_eq!(
        nosurface.says.len(),
        30,
        "the no-surface section recorded {} says, not thirty",
        nosurface.says.len()
    );
}

/// The surface section on the frame: the pin's record posted through the public
/// seam, the script's thirty says compared byte for byte with the recording's,
/// and the published array checked against the record that was posted.
#[test]
fn the_surface_section_matches_the_phlox_recording() {
    let recording = pose_recording();
    let section = &recording.sections[0];
    let record = section.records[0].record.clone();

    let frame = pose_frame();
    let thread = pose_thread(&frame);
    let item = Uuid::from_u128(POSE_ITEM);
    thread
        .set_region_clock(Some(POSE_BASE_MS))
        .expect("the clock froze");
    let (says, rx) = start_pose_script(&frame, "pose");
    // The start's own ten says: the `state_entry` reading all ten getters with
    // no detect array in hand, which the frame answers from the invalid record
    // and does not refuse. This is the row's one reading that runs before any
    // post, so it is the one that turns a fallback into a refusal red.
    let start: Vec<Vec<u8>> = says.iter().map(|say| say.message.clone()).collect();
    pose_compare(&start, &section.says[..10], "state_entry reads");

    pose_post(&thread, pose_touch_start(&record), "surface touch");
    pose_pump(&thread, item, POSE_BASE_MS, "surface touch");

    // The publication: the array the frame answers is the record the post
    // carried, which is what ties the two halves of the row together.
    assert_eq!(
        pose_published(&thread, item).get(0),
        Some(&record),
        "the published detect array is not the record the post carried"
    );

    let got = pose_collect_says(&rx, section.says.len(), "surface");
    pose_compare(&got, &section.says, "surface");
}

/// The no-surface section: the same script and the same thirty reads over the
/// record a touch with no surface data gives, where the six surface getters
/// answer the pin's invalid defaults and the four pose ones still answer the
/// toucher's.
#[test]
fn the_nosurface_section_matches_the_phlox_recording() {
    let recording = pose_recording();
    let section = &recording.sections[1];
    let record = section.records[0].record.clone();

    let frame = pose_frame();
    let thread = pose_thread(&frame);
    let item = Uuid::from_u128(POSE_ITEM);
    thread
        .set_region_clock(Some(POSE_BASE_MS))
        .expect("the clock froze");
    let (says, rx) = start_pose_script(&frame, "pose");
    let start: Vec<Vec<u8>> = says.iter().map(|say| say.message.clone()).collect();
    pose_compare(&start, &section.says[..10], "state_entry reads");

    pose_post(&thread, pose_touch_start(&record), "no-surface touch");
    pose_pump(&thread, item, POSE_BASE_MS, "no-surface touch");
    assert_eq!(
        pose_published(&thread, item).get(0),
        Some(&record),
        "the published detect array is not the record the post carried"
    );

    let got = pose_collect_says(&rx, section.says.len(), "no-surface");
    pose_compare(&got, &section.says, "no-surface");
}

/// The grab section: the touch, the first repeat with the touch's own zero
/// offset, the grab update folded onto the repeat waiting for it — which runs
/// nothing and says nothing — and the second repeat carrying the folded offset.
/// All three drives' says are compared with the recording's, so a fold that took
/// the offset but not the re-arm, a publication that kept the first record
/// across the second repeat, or an update run as an event of its own all fail
/// here.
#[test]
fn the_grab_section_matches_the_phlox_recording() {
    let recording = pose_recording();
    let section = &recording.sections[2];

    // The recording's records in the engine's order: the touch, the first
    // repeat with the touch's own zero offset, the folded update with the new
    // one, and the second repeat with that same one.
    let touch = section
        .records
        .first()
        .expect("the grab section recorded no event")
        .record
        .clone();
    let folded = section
        .records
        .iter()
        .find(|r| r.record.grab == POSE_GRAB_OFFSET)
        .unwrap_or_else(|| panic!("the grab section recorded no folded offset"))
        .record
        .clone();
    assert_eq!(
        touch.grab, [0.0f32; 3],
        "the recorded touch carried an offset"
    );
    assert_eq!(
        section.says.len(),
        33,
        "the grab section recorded {} says",
        section.says.len()
    );

    let frame = pose_frame();
    let thread = pose_thread(&frame);
    let item = Uuid::from_u128(POSE_ITEM);
    thread
        .set_region_clock(Some(POSE_BASE_MS))
        .expect("the clock froze");
    let (says, rx) = start_pose_script(&frame, "grab");
    assert!(says.is_empty(), "the grab script said lines at the start");

    // The grab: `touch_start` with the zero offset opens the sequence and arms
    // the first repeat.
    pose_post(&thread, pose_touch_start(&touch), "grab touch");
    pose_pump(&thread, item, POSE_BASE_MS, "grab touch");
    assert_eq!(
        pose_published(&thread, item).get(0),
        Some(&touch),
        "the touch's publication is not the record it carried"
    );
    let start = pose_collect_says(&rx, 11, "the grab touch");
    pose_compare(&start, &section.says[0..11], "the grab touch");

    // The first repeat, with the touch's own zero offset.
    let at = POSE_BASE_MS + 100;
    pose_pump(&thread, item, at, "the first repeat");
    let first = pose_collect_says(&rx, 11, "the first repeat");
    pose_compare(&first, &section.says[11..22], "the first repeat");

    // The grab update, folded onto the repeat waiting for +200. Nothing runs
    // and nothing says: the post completes without an event, so the twenty-two
    // says so far are all this phase may carry. The running event is still the
    // first repeat's, and so is the published array — the pin's fold replaces
    // `CurrentTouchDetectVars` and re-arms (`FoldGrabUpdate`,
    // `PhloxExecutionScheduler.cs` 1691-1699) and leaves `RunningEvent` alone,
    // so the folded record belongs to the *next* repeat and not to this instant.
    let mut update = pose_touch_start(&folded);
    update.event = ObjectEvent::Touch;
    update.grab_update = true;
    thread.set_region_clock(Some(at)).expect("the clock held");
    pose_post(&thread, update, "grab update");
    pose_pump(&thread, item, at, "grab update");
    assert_eq!(
        pose_published(&thread, item).get(0),
        Some(&touch),
        "the fold replaced the running event's records, which the pin's does not"
    );

    // The second repeat, carrying it: the wake synthesises the repeat out of the
    // touch state's current records (`PhloxExecutionScheduler.cs` 1611-1616), so
    // this is the reading the fold exists for, and the publication follows it.
    let at = at + 100;
    pose_pump(&thread, item, at, "the second repeat");
    assert_eq!(
        pose_published(&thread, item).get(0),
        Some(&folded),
        "the second repeat does not carry the folded record"
    );
    let second = pose_collect_says(&rx, 11, "the second repeat");
    pose_compare(&second, &section.says[22..33], "the second repeat");

    // The one reading the whole section turns on: the second repeat's grab is
    // the folded offset, and its marker say is the one that ties these eleven
    // lines to that event.
    let marker = String::from_utf8_lossy(&second[0]).into_owned();
    assert_eq!(marker, "touch", "the second repeat's marker is {marker:?}");
    let grab_line = String::from_utf8_lossy(&second[3]).into_owned();
    assert_eq!(
        grab_line, "g grab <1.50000, -2.50000, 3.50000>",
        "the second repeat's grab is not the folded offset"
    );
}

/// The decoder's three failure modes, each a message that names the token and
/// not a panic that does not. The fourth case, a multi-byte character, is the
/// one the byte-offset slice this replaced could not survive: an odd length
/// trips the parity assert first, but a three-byte character followed by one
/// ASCII byte is four bytes, passes it, and lands the pairing inside the
/// character, where a slice panics on the boundary and says nothing.
#[test]
#[should_panic(expected = "half byte")]
fn an_odd_length_hex_token_fails_with_its_own_message() {
    pose_hex_decode("abc");
}

#[test]
#[should_panic(expected = "not a byte")]
fn a_non_digit_hex_token_fails_with_its_own_message() {
    pose_hex_decode("zz");
}

#[test]
#[should_panic(expected = "not ASCII")]
fn a_multi_byte_hex_token_fails_with_its_own_message() {
    // A euro sign, three bytes, then one ASCII byte: four bytes, so the
    // parity assert passes and the first pair is the character's first two
    // bytes. Written as an escape because the point is the byte shape and not
    // the glyph.
    pose_hex_decode("\u{20ac}a");
}
