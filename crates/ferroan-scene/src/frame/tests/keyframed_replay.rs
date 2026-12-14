// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q470's llSetKeyframedMotion recording against the pin:
//! `fixtures/script-oracle/keyframed.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! Every case is self-contained, so the replay runs each on a part of its own.
//! The pin's section rez's them into one part in order and a case that commands
//! a motion clears the part first, which is what makes the order irrelevant on
//! both sides. The recording's `script` line is the SHA-256 of the case's
//! source and `keyframed-scripts.lsl` holds every source behind a
//! `// == <name> ==` marker, so the replay runs the source the recording hashed
//! and not a copy of the tool's builder.
//!
//! The recording holds what the engine leaves on the part — the motion's mode,
//! data format, running flag, loop count, walked frame list and the frame array
//! the body built, each frame's position, rotation and time in milliseconds —
//! and not a trajectory: the harness never starts the keyframe timer
//! (`KeyframeTimer.Add` starts it only when `SceneManager.Instance.AllRegionsReady`
//! is true, `KeyframeMotion.cs` 113-137), so no tick walks a motion on either
//! side and the part never moves. The set's header records the three fields the
//! omission leaves out and why.
//!
//! All three sections replay, the linkset one including: the pin shouts on
//! DEBUG_CHANNEL and runs the script on, and Ferroan's handler answers a
//! non-root part the pin's null-host `Void` with no motion set, so both sides
//! end in the same state and both scripts say the same line. The one line
//! Ferroan does not produce is the shout, which the recording cannot show
//! because the set skips DEBUG_CHANNEL; [docs/found/Q470.md](../../../../../docs/found/Q470.md)
//! names it, and a test below asserts the root rule on the call itself, the
//! bridge's own shape, where no script is involved.

use super::*;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const KEYFRAMED_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note.
const KEYFRAMED_WAIT: Duration = Duration::from_secs(30);

/// The part ids of the replay, distinct per section.
const KEYFRAMED_ROOT_UUID: u128 = 0x4700_0001;
const KEYFRAMED_PHYSICAL_UUID: u128 = 0x4700_0002;
const KEYFRAMED_CHILD_UUID: u128 = 0x4700_0003;
const KEYFRAMED_ROOT_MEMBER: u128 = 0x4700_0004;

/// `PrimFlags.Physics`, the bit `ParentGroup.UsesPhysics` reads and the
/// physical section's part carries.
const KEYFRAMED_PHYSICS: u32 = 1;

/// One recorded frame: the position and rotation the data kind left, `None`
/// where it left neither, and the time in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RecordedFrame {
    position: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    time_ms: i32,
}

/// The motion the engine left on the part.
#[derive(Clone, Debug, PartialEq)]
struct RecordedMotion {
    mode: i32,
    data: i32,
    running: bool,
    iterations: i32,
    frame_list: usize,
    keyframes: Vec<RecordedFrame>,
}

/// One recorded case: its name, the bytes of its said lines, and the motion the
/// part carries after it (`None` is the pin's `motion none`).
#[derive(Debug)]
struct RecordedCase {
    name: String,
    /// The SHA-256 of the source the pin ran, hex.
    script: String,
    says: Vec<Vec<u8>>,
    motion: Option<RecordedMotion>,
}

/// One recorded section.
#[derive(Debug)]
struct RecordedSection {
    name: String,
    cases: Vec<RecordedCase>,
}

/// The recording and the case list, every tie checked: the digest over the
/// recording, the pin, the section and case order, and the source of every case
/// against the case list.
fn keyframed_recording() -> (Vec<RecordedSection>, Vec<(String, String)>) {
    let text = include_str!("../../../../../fixtures/script-oracle/keyframed.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/keyframed.sha256");
    assert_eq!(
        keyframed_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let listed: Vec<(String, String)> =
        include_str!("../../../../../fixtures/script-oracle/keyframed-cases.txt")
            .lines()
            .map(|line| {
                let (name, body) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (name.to_owned(), body.to_owned())
            })
            .collect();
    assert!(!listed.is_empty(), "the case list is empty");
    let sources = keyframed_sources();
    assert_eq!(
        sources.len(),
        listed.len(),
        "the script fixture holds {} sources, the case list {} cases",
        sources.len(),
        listed.len()
    );
    for (name, _) in &listed {
        assert!(
            sources.contains_key(name),
            "the script fixture holds no source for the case {name}"
        );
    }

    let mut sections: Vec<RecordedSection> = Vec::new();
    let mut case: Option<RecordedCase> = None;
    let mut motion = MotionParse::default();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words.first().copied() {
            Some("pin") => assert_eq!(
                words.get(1),
                Some(&KEYFRAMED_PIN),
                "the recording is of another pin"
            ),
            Some("section") => {
                push(&mut sections, &mut case, &mut motion);
                sections.push(RecordedSection {
                    name: words
                        .get(1)
                        .unwrap_or_else(|| panic!("a section line has no name"))
                        .to_string(),
                    cases: Vec::new(),
                });
            }
            Some("case") => {
                push(&mut sections, &mut case, &mut motion);
                case = Some(RecordedCase {
                    name: words
                        .get(1)
                        .unwrap_or_else(|| panic!("a case line has no name"))
                        .to_string(),
                    script: String::new(),
                    says: Vec::new(),
                    motion: None,
                });
            }
            Some("said") => {
                assert_eq!(
                    words.get(1),
                    Some(&"0"),
                    "the recording carries a say off channel 0"
                );
                case.as_mut()
                    .unwrap_or_else(|| panic!("a said line before any case"))
                    .says
                    .push(keyframed_hex(
                        words
                            .get(2)
                            .copied()
                            .unwrap_or_else(|| panic!("a said line has no bytes")),
                    ));
            }
            Some("motion") => {
                motion = MotionParse::default();
                match words.get(1) {
                    Some(&"none") => {}
                    Some(&"set") => motion.set = true,
                    other => panic!("a motion line is neither none nor set: {other:?}"),
                }
            }
            Some("mode") => motion.mode = keyframed_play_mode(&words),
            Some("data") => motion.data = keyframed_data_format(&words),
            Some("running") => motion.running = keyframed_bool(&words, "running"),
            Some("iterations") => motion.iterations = keyframed_int(&words, "iterations"),
            Some("frame-list") => motion.frame_list = keyframed_int(&words, "frame-list") as usize,
            Some("keyframes") => motion.keyframes = keyframed_int(&words, "keyframes"),
            Some("kf") => motion.frames.push(keyframed_frame_line(&words)),
            // The recorder concatenates the C# bool, so this one is spelled the
            // runtime's way and `running` above the lower-case way.
            Some("timer-armed") => assert_eq!(
                words.get(1),
                Some(&"False"),
                "the pin armed its keyframe timer, so a tick can have moved the part"
            ),
            Some("script") => {
                case.as_mut()
                    .unwrap_or_else(|| panic!("a script line before any case"))
                    .script = words
                    .get(1)
                    .unwrap_or_else(|| panic!("a script line has no hash"))
                    .to_string();
            }
            // The engine's name and the leftover queue are the pin's own
            // readings; the set's header ties them to the run.
            Some("engine") | Some("queue") => {}
            other => panic!("an unknown recording line: {other:?}"),
        }
    }
    push(&mut sections, &mut case, &mut motion);
    assert!(!sections.is_empty(), "the recording holds no section");
    // The replay runs the source the recording hashed, so the two are tied
    // here rather than trusted: every case's `script` line is the SHA-256 of
    // the body `keyframed-scripts.lsl` holds behind its marker.
    for section in &sections {
        for case in &section.cases {
            let source = sources
                .get(&case.name)
                .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
            assert_eq!(
                keyframed_sha256(source.as_bytes()),
                case.script,
                "{} case {}: the fixture's source is not the one the pin ran",
                section.name,
                case.name
            );
        }
    }
    // The loop above ties every case the recording holds to the source the pin
    // ran, and the sources are the case list's (tied by count and by name at
    // the checks above), so the recording names no case outside the list. The
    // direction a count could not carry is the other one: every case the list
    // names is replayed. The physical and linkset sections re-run subsets of
    // the list under physics and as a child prim, so the recording holds more
    // case records than the list has cases; this tie is over names, and with
    // the loop above it makes the two name sets equal, so a case the recording
    // lost fails here rather than passing on the per-case hash alone.
    for (name, _) in &listed {
        assert!(
            sections
                .iter()
                .any(|section| section.cases.iter().any(|case| case.name == *name)),
            "the recording holds no case for the listed case {name}"
        );
    }
    (sections, listed)
}

/// The motion fields one case filled, before it is folded into a case.
#[derive(Default)]
struct MotionParse {
    set: bool,
    mode: i32,
    data: i32,
    running: bool,
    iterations: i32,
    frame_list: usize,
    keyframes: i32,
    frames: Vec<RecordedFrame>,
}

/// Close the case being filled and fold its motion into it.
fn push(
    sections: &mut [RecordedSection],
    case: &mut Option<RecordedCase>,
    motion: &mut MotionParse,
) {
    let Some(open) = case.as_mut() else { return };
    open.motion = if motion.set {
        assert_eq!(
            motion.frames.len() as i32,
            motion.keyframes,
            "case {}: {} frame lines for a count of {}",
            open.name,
            motion.frames.len(),
            motion.keyframes
        );
        assert_eq!(
            motion.frame_list, 0,
            "case {}: the pin walked {} frames, so a tick ran",
            open.name, motion.frame_list
        );
        Some(RecordedMotion {
            mode: motion.mode,
            data: motion.data,
            running: motion.running,
            iterations: motion.iterations,
            frame_list: motion.frame_list,
            keyframes: std::mem::take(&mut motion.frames),
        })
    } else {
        assert!(
            motion.frames.is_empty() && motion.keyframes == 0,
            "case {}: a motion none line carries frames",
            open.name
        );
        None
    };
    *motion = MotionParse::default();
    let filled = case.take().unwrap_or_else(|| panic!("a case vanished"));
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a case before any section"))
        .cases
        .push(filled);
}

/// Every case's source, each behind its `// == <name> ==` marker.
fn keyframed_sources() -> std::collections::BTreeMap<String, String> {
    let scripts = include_str!("../../../../../fixtures/script-oracle/keyframed-scripts.lsl");
    let mut sources = std::collections::BTreeMap::new();
    let mut name: Option<String> = None;
    let mut buffer = String::new();
    for line in scripts.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            if let Some(open) = name.take() {
                sources.insert(open, std::mem::take(&mut buffer));
            }
            name = Some(
                rest.strip_suffix(" ==")
                    .unwrap_or_else(|| panic!("a marker line has no closing ==: {line}"))
                    .to_owned(),
            );
            continue;
        }
        buffer.push_str(line);
        buffer.push('\n');
    }
    if let Some(open) = name {
        sources.insert(open, buffer);
    }
    sources
}

fn keyframed_int(words: &[&str], what: &str) -> i32 {
    words
        .get(1)
        .unwrap_or_else(|| panic!("a {what} line has no value"))
        .parse()
        .unwrap_or_else(|error| panic!("a {what} line is not an integer: {error}"))
}

/// The one value after a line's key, its words rejoined: the engine's enum
/// `ToString` writes a composite flags value as `Rotation, Translation`, which
/// the line's own split cut in two.
fn keyframed_value(words: &[&str], what: &str) -> String {
    let rest = words
        .get(1..)
        .unwrap_or_else(|| panic!("a {what} line has no value"));
    assert!(!rest.is_empty(), "a {what} line has no value");
    rest.join(" ")
}

/// The play mode, named by the engine's own `PlayMode` (`KeyframeMotion.cs`
/// 174-180), which is what the recorder writes. The numbers are the pin's own
/// literals and not `crate::keyframe`'s constants: those are what the handler
/// under test writes, so decoding with them would make the compare tautological
/// and a swapped mapping would pass. `keyframe::tests::the_engine_numbers_are_the_pins_own`
/// ties the constants to these same literals.
fn keyframed_play_mode(words: &[&str]) -> i32 {
    match keyframed_value(words, "mode").as_str() {
        "Forward" => 0,
        "Reverse" => 1,
        "Loop" => 2,
        "PingPong" => 3,
        other => panic!("a mode line is not a PlayMode name: {other}"),
    }
}

/// The data format, named by the engine's `DataFormat` composite
/// (`KeyframeMotion.cs` 183-187, `Rotation = 1` and `Translation = 2`): one
/// name per set bit, ascending, and `0` for none. Summed rather than ordered, so
/// a runtime that named them the other way round still reads as the same flags.
/// The numbers are the pin's literals for the reason `keyframed_play_mode`
/// gives.
fn keyframed_data_format(words: &[&str]) -> i32 {
    let text = keyframed_value(words, "data");
    if let Ok(value) = text.parse::<i32>() {
        assert_eq!(value, 0, "a data line is neither 0 nor a name: {text}");
        return 0;
    }
    let mut flags = 0;
    for name in text.split(',') {
        let name = name.trim();
        flags |= match name {
            "Rotation" => 1,
            "Translation" => 2,
            other => panic!("a data line names no DataFormat flag: {other}"),
        };
    }
    flags
}

fn keyframed_bool(words: &[&str], what: &str) -> bool {
    match words.get(1) {
        Some(&"true") => true,
        Some(&"false") => false,
        other => panic!("a {what} line is not a bool: {other:?}"),
    }
}

/// One `kf` line: the index, then `pos` with three floats or `none`, then `rot`
/// with four floats or `none`, then `time` with an integer.
fn keyframed_frame_line(words: &[&str]) -> RecordedFrame {
    assert_eq!(words.first(), Some(&"kf"), "not a frame line");
    let index: usize = words
        .get(1)
        .unwrap_or_else(|| panic!("a kf line has no index"))
        .parse()
        .unwrap_or_else(|error| panic!("a kf line's index is not an integer: {error}"));
    let at = words
        .iter()
        .position(|word| *word == "pos")
        .unwrap_or_else(|| panic!("frame {index} has no pos"));
    let position = keyframed_triple(words, at + 1);
    let at = words
        .iter()
        .position(|word| *word == "rot")
        .unwrap_or_else(|| panic!("frame {index} has no rot"));
    let rotation = keyframed_quad(words, at + 1);
    let at = words
        .iter()
        .position(|word| *word == "time")
        .unwrap_or_else(|| panic!("frame {index} has no time"));
    let time_ms = words
        .get(at + 1)
        .unwrap_or_else(|| panic!("frame {index} has no time value"))
        .parse()
        .unwrap_or_else(|error| panic!("frame {index}'s time is not an integer: {error}"));
    RecordedFrame {
        position,
        rotation,
        time_ms,
    }
}

/// Three floats or the word `none`, from `start`.
fn keyframed_triple(words: &[&str], start: usize) -> Option<[f32; 3]> {
    if words.get(start) == Some(&"none") {
        return None;
    }
    Some([
        keyframed_f32(words, start, "pos"),
        keyframed_f32(words, start + 1, "pos"),
        keyframed_f32(words, start + 2, "pos"),
    ])
}

/// Four floats or the word `none`, from `start`.
fn keyframed_quad(words: &[&str], start: usize) -> Option<[f32; 4]> {
    if words.get(start) == Some(&"none") {
        return None;
    }
    Some([
        keyframed_f32(words, start, "rot"),
        keyframed_f32(words, start + 1, "rot"),
        keyframed_f32(words, start + 2, "rot"),
        keyframed_f32(words, start + 3, "rot"),
    ])
}

fn keyframed_f32(words: &[&str], at: usize, what: &str) -> f32 {
    words
        .get(at)
        .unwrap_or_else(|| panic!("a {what} component is missing"))
        .parse()
        .unwrap_or_else(|error| panic!("a {what} component is not a float: {error}"))
}

fn keyframed_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a hex line has an odd length: {text}"
    );
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
                .unwrap_or_else(|error| panic!("a hex line is not hex: {error}"))
        })
        .collect()
}

fn keyframed_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The part one case runs on: a blank part with the given uuid and flags,
/// holding one running LSL item.
fn keyframed_part(uuid: Uuid, flags: u32, item: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.flags = flags;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding one group with the given parts.
fn keyframed_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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

/// One case's run: the region start of its source into the part, the says it
/// produced, and the motion the part carries after it.
fn run_case(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) -> (bool, bool, Vec<HostSay>, Option<crate::KeyframeMotion>) {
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
    let (ran_state_entry, finished, says) = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => (ran_state_entry, finished, says),
        other => panic!("the case did not start: {other:?}"),
    };
    match rx.recv_timeout(KEYFRAMED_WAIT) {
        Ok(ferroan_scripting::RegionNote::Says(notes)) => {
            assert_eq!(
                notes.len(),
                says.len(),
                "the sink's says and the answer's disagree"
            )
        }
        Ok(other) => panic!("the sink got {other:?}"),
        // A start that said nothing need not raise the note at all.
        Err(_) if says.is_empty() => {}
        Err(error) => panic!("no say note arrived: {error}"),
    }
    let local = frame
        .objects
        .local_id_of_uuid(part)
        .unwrap_or_else(|| panic!("no live part carries {part}"));
    let motion = frame.part_keyframe(local).unwrap().blocking_wait().unwrap();
    (ran_state_entry, finished, says, motion)
}

/// Two optional positions, compared component by component as bits, so a `-0`
/// against a `0` fails as the health replay's compare does.
fn same_triple(got: Option<[f32; 3]>, want: Option<[f32; 3]>) -> bool {
    match (got, want) {
        (None, None) => true,
        (Some(left), Some(right)) => left
            .iter()
            .zip(right)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        _ => false,
    }
}

/// Two optional rotations, compared the same way.
fn same_quad(got: Option<[f32; 4]>, want: Option<[f32; 4]>) -> bool {
    match (got, want) {
        (None, None) => true,
        (Some(left), Some(right)) => left
            .iter()
            .zip(right)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        _ => false,
    }
}

/// Compare one recorded case against Ferroan's motion, every field the pin
/// records and nothing collapsed.
fn assert_motion(
    what: &str,
    name: &str,
    want: &Option<RecordedMotion>,
    got: &Option<crate::KeyframeMotion>,
) {
    let (Some(want), Some(got)) = (want, got) else {
        assert_eq!(
            want.is_some(),
            got.is_some(),
            "{what} case {name}: Ferroan left {} a motion, the pin recorded one",
            if got.is_some() { "no" } else { "" }
        );
        return;
    };
    assert_eq!(got.mode, want.mode, "{what} case {name}: the play mode");
    assert_eq!(got.data, want.data, "{what} case {name}: the data format");
    assert_eq!(
        got.running, want.running,
        "{what} case {name}: the running flag"
    );
    assert_eq!(
        got.iterations, want.iterations,
        "{what} case {name}: the loop count"
    );
    assert_eq!(
        got.frames.len(),
        want.frame_list,
        "{what} case {name}: the walked frame list"
    );
    let keyframes = got
        .keyframes
        .as_deref()
        .unwrap_or_else(|| panic!("{what} case {name}: Ferroan stored no frame array"));
    assert_eq!(
        keyframes.len(),
        want.keyframes.len(),
        "{what} case {name}: the frame count"
    );
    for (index, (got, want)) in keyframes.iter().zip(&want.keyframes).enumerate() {
        assert!(
            same_triple(got.position, want.position),
            "{what} case {name} frame {index}: the position {:?}, the pin recorded {:?}",
            got.position,
            want.position
        );
        assert!(
            same_quad(got.rotation, want.rotation),
            "{what} case {name} frame {index}: the rotation {:?}, the pin recorded {:?}",
            got.rotation,
            want.rotation
        );
        assert_eq!(
            got.time_ms, want.time_ms,
            "{what} case {name} frame {index}: the time in milliseconds"
        );
    }
}

/// Replay one section: every case on a part of its own, its source from the
/// script fixture, its says and its motion against the recording.
fn replay_section(section: &RecordedSection, uuid: u128, flags: u32) {
    assert!(
        !section.cases.is_empty(),
        "the {} section holds no case",
        section.name
    );
    let sources = keyframed_sources();
    for (index, case) in section.cases.iter().enumerate() {
        let source = sources
            .get(&case.name)
            .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
        let part_uuid = Uuid::from_u128(uuid);
        let item = KEYFRAMED_ITEM_BASE + index as u128;
        let frame = keyframed_frame(vec![keyframed_part(part_uuid, flags, item)]);
        let (ran_state_entry, finished, says, motion) = run_case(&frame, part_uuid, item, source);
        assert!(
            ran_state_entry,
            "{} case {}: state_entry did not run",
            section.name, case.name
        );
        assert!(
            finished,
            "{} case {}: the region start did not finish",
            section.name, case.name
        );
        assert_eq!(
            says.len(),
            case.says.len(),
            "{} case {}: Ferroan said {} lines, the pin recorded {}",
            section.name,
            case.name,
            says.len(),
            case.says.len()
        );
        for (say, want) in says.iter().zip(&case.says) {
            assert_eq!(
                say.channel, 0,
                "{} case {}: not on channel 0",
                section.name, case.name
            );
            assert_eq!(
                &say.message,
                want,
                "{} case {}: Ferroan says {:?}, the pin recorded {:?}",
                section.name,
                case.name,
                String::from_utf8_lossy(&say.message),
                String::from_utf8_lossy(want)
            );
        }
        assert_motion(&section.name, &case.name, &case.motion, &motion);
    }
}

/// The item id base of the replay, distinct per case.
const KEYFRAMED_ITEM_BASE: u128 = 0x4700_0100;

#[test]
fn the_root_section_matches_the_phlox_recording() {
    let (sections, _listed) = keyframed_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "root")
        .expect("the recording holds no root section");
    replay_section(section, KEYFRAMED_ROOT_UUID, 0);
}

#[test]
fn the_physical_section_matches_the_phlox_recording() {
    let (sections, _listed) = keyframed_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "physical")
        .expect("the recording holds no physical section");
    replay_section(section, KEYFRAMED_PHYSICAL_UUID, KEYFRAMED_PHYSICS);
}

#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let (sections, _listed) = keyframed_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "linkset")
        .expect("the recording holds no linkset section");
    assert!(
        !section.cases.is_empty(),
        "the linkset section holds no case"
    );
    let sources = keyframed_sources();
    for (index, case) in section.cases.iter().enumerate() {
        let source = sources
            .get(&case.name)
            .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
        // What the pin recorded, tied to the case list rather than only read:
        // the child carries no motion, and the script ran on past the shout to
        // say its own name on channel 0. The recorder skips the shout's own line
        // (the set's header), so that name is the only say the section holds.
        assert_eq!(
            case.motion, None,
            "linkset case {}: the pin recorded a motion on the child",
            case.name
        );
        assert_eq!(
            case.says,
            vec![case.name.as_bytes().to_vec()],
            "linkset case {}: the pin recorded {} says and not its own name",
            case.name,
            case.says.len()
        );

        let child = Uuid::from_u128(KEYFRAMED_CHILD_UUID);
        let root = Uuid::from_u128(KEYFRAMED_ROOT_MEMBER);
        let mut root_part = keyframed_part(root, 0, 0);
        root_part.link_num = 1;
        let mut child_part = keyframed_part(child, 0, KEYFRAMED_ITEM_BASE + index as u128);
        child_part.link_num = 2;
        let frame = keyframed_frame(vec![root_part, child_part]);
        let (ran_state_entry, finished, says, motion) =
            run_case(&frame, child, KEYFRAMED_ITEM_BASE + index as u128, source);
        assert!(
            ran_state_entry,
            "linkset case {}: state_entry did not run",
            case.name
        );
        // The pin shouts on DEBUG_CHANNEL and runs the script on, so the start
        // reaches its end here too. Ferroan's handler answers a non-root part
        // the pin's null-host `Void` and sets no motion, which is the state the
        // pin ends in; the one line it does not produce is the shout, and the
        // recording cannot show it because the set skips DEBUG_CHANNEL. That is
        // the whole divergence, docs/found/Q470.md names it, and the scene
        // bridge has no answer that could carry it: `SceneAnswer` is `Value`
        // and `Failed` alone, and `Failed` stops the script.
        assert!(
            finished,
            "linkset case {}: the region start did not finish",
            case.name
        );
        assert_eq!(
            says.len(),
            case.says.len(),
            "linkset case {}: Ferroan said {} lines, the pin recorded {}",
            case.name,
            says.len(),
            case.says.len()
        );
        for (say, want) in says.iter().zip(&case.says) {
            assert_eq!(
                say.channel, 0,
                "linkset case {}: not on channel 0",
                case.name
            );
            assert_eq!(
                &say.message,
                want,
                "linkset case {}: Ferroan says {:?}, the pin recorded {:?}",
                case.name,
                String::from_utf8_lossy(&say.message),
                String::from_utf8_lossy(want)
            );
        }
        assert_motion("linkset", &case.name, &case.motion, &motion);
    }
}

/// One `llSetKeyframedMotion` scene call owned by `local`, answered by the
/// frame, carrying the two lists the pin's own test builds
/// (`VehicleMassKeyframeTests.cs` 142-145).
fn keyframed_call(frame: &TerrainFrame, local: u32) -> SceneAnswer {
    let call = SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_SET_KEYFRAMED_MOTION,
        owner: ferroan_scripting::SceneOwner::Local(local as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            lists: vec![
                vec![
                    ferroan_scripting::ListValue::Vector([1.0, 0.0, 0.0]),
                    ferroan_scripting::ListValue::Float(1.0),
                ],
                vec![
                    ferroan_scripting::ListValue::Int(2),
                    ferroan_scripting::ListValue::Int(2),
                ],
            ],
            ..Default::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .unwrap();
    rx.recv_timeout(KEYFRAMED_WAIT).expect("the frame answered")
}

/// The root rule on the call itself, the bridge's own shape: a scene call whose
/// owner is a linkset member leaves the member's motion alone, does not touch
/// the root's, and answers the pin's null-host `Void`. The recording's linkset
/// section shows the same rule through a script, but not the shout the pin
/// sends with it.
#[test]
fn a_child_prim_carries_no_motion_and_leaves_the_root_alone() {
    let child = Uuid::from_u128(KEYFRAMED_CHILD_UUID);
    let root = Uuid::from_u128(KEYFRAMED_ROOT_MEMBER);
    let mut root_part = keyframed_part(root, 0, 0);
    root_part.link_num = 1;
    let mut child_part = keyframed_part(child, 0, 0);
    child_part.link_num = 2;
    let frame = keyframed_frame(vec![root_part, child_part]);
    let child_local = frame
        .objects
        .local_id_of_uuid(child)
        .expect("the child is live");
    let root_local = frame
        .objects
        .local_id_of_uuid(root)
        .expect("the root is live");

    // Seed the root with a motion of its own before the child calls. Reading
    // the child alone proves nothing about the root: a handler that resolved
    // the owner to the group root — exactly the mistake the pin's
    // `RootPart != m_host` guard (2684-2688) prevents — would set the motion on
    // the root and leave the child at none, which is the state the child alone
    // reads as the rule holding.
    assert_eq!(
        keyframed_call(&frame, root_local),
        SceneAnswer::Value(SceneValue::Void),
        "the root's seeding call"
    );
    let seeded = frame
        .part_keyframe(root_local)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let Some(seeded) = seeded else {
        panic!("the root's seeding call left no motion");
    };

    assert_eq!(
        keyframed_call(&frame, child_local),
        SceneAnswer::Value(SceneValue::Void),
        "the child call's answer"
    );
    let motion = frame
        .part_keyframe(child_local)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(motion.is_none(), "a child prim carries a keyframed motion");

    let after = frame
        .part_keyframe(root_local)
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        after,
        Some(seeded),
        "the child call moved the motion the root carries"
    );
}

/// One `llSetKeyframedMotion` scene call carrying only a command pair: an
/// empty frame list and `[KFM_COMMAND, command]` as the options. That is the
/// shape the pin's command cases run (2709-2721): the options loop reads the
/// first pair, acts on the motion already on the part and returns without
/// reading the frame list, and a call is the stop-and-clear one only when both
/// lists are empty (2692-2699).
fn keyframed_command_call(frame: &TerrainFrame, local: u32, command: i32) -> SceneAnswer {
    let call = SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_SET_KEYFRAMED_MOTION,
        owner: ferroan_scripting::SceneOwner::Local(local as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: ferroan_scripting::SceneArgs {
            lists: vec![
                vec![],
                vec![
                    // KFM_COMMAND (LSL_Constants.cs 966), then the command's
                    // own number as its value.
                    ferroan_scripting::ListValue::Int(0),
                    ferroan_scripting::ListValue::Int(command),
                ],
            ],
            ..Default::default()
        },
    };
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .unwrap();
    rx.recv_timeout(KEYFRAMED_WAIT).expect("the frame answered")
}

/// Move the root through the production edit path — the `apply_change` the
/// frame's own prim-edit handler runs (frame.rs 9465, `ClientChangeObject`
/// after its per-viewer decisions) — so the anchor a `STOP` re-reads is a pose
/// the stored scene really holds and not one the test typed into it. The kind
/// is `ObjectChangeType.Position | Rotation` (0x01 | 0x02, the two consts are
/// private to `object_change` and the store's own edit test names the position
/// kind by its literal too), the decision a full edit, and the scale untouched
/// at the part's own.
fn move_part(frame: &TerrainFrame, local: u32, position: [f32; 3], rotation: [f32; 4]) {
    let decision = crate::object_change::EditDecision {
        can_edit: true,
        can_move: true,
        can_entry: true,
    };
    let change = crate::object_change::Change {
        kind: 0x01 | 0x02,
        position,
        rotation,
        scale: [1.0, 1.0, 1.0],
    };
    assert!(
        frame.objects.apply_change(local, change, decision).changed,
        "the edit did not move the part to {position:?}"
    );
}

/// The re-anchor a `STOP` alone makes, read through the frame's own state.
/// The recording cannot carry it: the harness never moves the part, so
/// `m_basePosition` and the part's position are equal on every case and the
/// set's header records that equivalence as the gap it is
/// ([docs/found/Q470.md](../../../../../docs/found/Q470.md)). This moves the
/// part through the production edit path between the two commands and reads
/// the motion back each time, so a port that made `Pause` re-anchor like
/// `Stop` (580-581 against 593-607) — or made `Stop` leave the base where the
/// build anchored it — fails: the pause would read the moved pose, and the
/// stop would read a pose the part has since left. Two moves, one before each
/// command, so the two commands never see the same pose and a port that
/// swapped them cannot match either read.
#[test]
fn stop_reanchors_the_base_and_pause_does_not() {
    let part_uuid = Uuid::from_u128(KEYFRAMED_ROOT_UUID);
    let frame = keyframed_frame(vec![keyframed_part(part_uuid, 0, KEYFRAMED_ITEM_BASE)]);
    let local = frame
        .objects
        .local_id_of_uuid(part_uuid)
        .expect("the root is live");

    // The pose the motion is built at, read and not assumed.
    let seeded = frame.objects.view(local).expect("the view answers").part;
    let pose0 = seeded.group_position;
    let rotation0 = seeded.rotation;

    // A one-frame motion: the base is the part's pose and it starts running.
    assert_eq!(
        keyframed_call(&frame, local),
        SceneAnswer::Value(SceneValue::Void),
        "the build call's answer"
    );
    let built = frame
        .part_keyframe(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the build call left a motion");
    assert_eq!(
        built.base_position.map(f32::to_bits),
        pose0.map(f32::to_bits),
        "the motion was not anchored where the part is"
    );
    assert!(built.running, "the one-frame motion does not run");

    // Move before the pause, so a pause that re-anchored would write a pose
    // the build never anchored at.
    let pose1 = [10.0, 20.0, 30.0];
    // A quarter turn about x, distinct from the identity the part is built at
    // and from the second move's quarter turn about z. `FRAC_1_SQRT_2` is the
    // constant rather than a literal, so neither the approximate-constant nor
    // the excessive-precision lint fires on it.
    let rotation1 = [
        std::f32::consts::FRAC_1_SQRT_2,
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    move_part(&frame, local, pose1, rotation1);
    let moved = frame.objects.view(local).expect("the view answers").part;
    assert_eq!(
        moved.group_position.map(f32::to_bits),
        pose1.map(f32::to_bits),
        "the edit did not place the part where the test moved it"
    );
    assert_eq!(
        moved.rotation.map(f32::to_bits),
        rotation1.map(f32::to_bits),
        "the edit did not rotate the part where the test rotated it"
    );

    // Pause: stopped, and the base still where the build anchored it.
    assert_eq!(
        keyframed_command_call(&frame, local, crate::keyframe::KFM_CMD_PAUSE),
        SceneAnswer::Value(SceneValue::Void),
        "the pause call's answer"
    );
    let paused = frame
        .part_keyframe(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the pause left the motion");
    assert!(!paused.running, "a pause runs");
    assert_eq!(
        paused.base_position.map(f32::to_bits),
        pose0.map(f32::to_bits),
        "a pause re-anchored the base to where the part is"
    );
    assert_eq!(
        paused.base_rotation.map(f32::to_bits),
        rotation0.map(f32::to_bits),
        "a pause re-anchored the rotation"
    );

    // Move again, so a stop that re-anchored to the pose the pause left would
    // still read wrong.
    let pose2 = [30.0, 40.0, 50.0];
    // A quarter turn about z, the other axis from the first move's.
    let rotation2 = [
        0.0,
        0.0,
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    ];
    move_part(&frame, local, pose2, rotation2);

    // Stop: stopped, and the base re-anchored to where the part is now.
    assert_eq!(
        keyframed_command_call(&frame, local, crate::keyframe::KFM_CMD_STOP),
        SceneAnswer::Value(SceneValue::Void),
        "the stop call's answer"
    );
    let stopped = frame
        .part_keyframe(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the stop left the motion");
    let now = frame.objects.view(local).expect("the view answers").part;
    assert!(!stopped.running, "a stop runs");
    assert_eq!(
        stopped.base_position.map(f32::to_bits),
        now.group_position.map(f32::to_bits),
        "a stop did not re-anchor the base to where the part is"
    );
    assert_eq!(
        stopped.base_rotation.map(f32::to_bits),
        now.rotation.map(f32::to_bits),
        "a stop did not re-anchor the rotation"
    );
    assert_ne!(
        stopped.base_position, pose0,
        "the stop re-anchored to the pose the motion was built at"
    );
}
