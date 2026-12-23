// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480c's replay of `fixtures/script-oracle/camera-params.txt`: the two
//! follow-cam calls, `llSetCameraParams` and `llClearCameraParams`
//! (`LSLSystemAPI.cs` 3637-3667 and 3669-3679 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), through the frame's own
//! region-start path against the pin's Phlox recording.
//!
//! The recording's five sections are the grant's legs — `no-grant`,
//! `wrong-bit`, `left-region`, `child-agent` and `granted` — and every one of
//! them runs the same script, which makes seventeen `llSetCameraParams` calls
//! and one `llClearCameraParams` and then says `done`. Neither body shouts, so
//! every section asserts no DEBUG_CHANNEL line as well as its own send counts;
//! that assertion is the recording's proof of the pin's silence at
//! 3641-3644 and 3672-3677, and a port that shouted would go red on all five.
//!
//! What is compared, and how:
//!
//! * every `set` line against the `SetFollowCamProperties` packets the
//!   granter's viewer received, in emission order, pair by pair — the code as
//!   the packet's `S32` and the value as **the bits the wire carries**, not
//!   the float. The bits are the point: .NET's NaN is `0xffc00000` with its
//!   sign bit set where Rust's is `0x7fc00000`, and the recording's
//!   `code=text@bits` pairs are what tells a port answering Rust's NaN from
//!   the one answering the pin's.
//! * every `clear` line against the `ClearFollowCamProperties` packets, and
//!   each packet's object id against the root UUID of the part the replay's
//!   own scene rezzes — the relation the recording carries as `object root`,
//!   its harness's prim UUID being random (SchedulerHarness.cs 118).
//! * the four refused sections send nothing at all, and the granted section
//!   sends seventeen and one.
//! * the one channel-0 say per section, byte for byte.
//!
//! The grant is injected the way the recording injects it and the way
//! `camera_getters_replay.rs` does: the rezzed item's own `perms_granter` and
//! `perms_mask`, on the part the script runs on. Ferroan's setting half of the
//! grant has no production caller — the gap [docs/found/Q480b.md](../../../../../docs/found/Q480b.md)
//! records for the manager and [docs/found/Q480c.md](../../../../../docs/found/Q480c.md)
//! carries — so neither side gates on it.
//!
//! The child-agent section is not a presence that has not arrived; it is an
//! arrived one whose flag the section flips. Every section logs in and arrives,
//! and then this one sets `IsChildAgent` the way the recording's rig does —
//! `Require(!sp.IsChildAgent, …)` before `sp.IsChildAgent = true`
//! (`Sets/CameraParams.cs` 298-300) — through `TerrainFrame::set_child`, the
//! provisional `IsChildAgent` inbound (`EntityTransferModule.cs` 1418, restored
//! at 1435 when the hop fails) that turns `Motion`'s child flag and nothing
//! else. Skipping the arrival is not that state and was measured not to be:
//! `Body::new` starts `child: false, actor: true` (`motion.rs` 468-470) and the
//! login pose holds it, so a presence that never arrived is a root, sent all
//! seventeen packets and the clear, and failed the count. The section's
//! zero-send assertion is what witnesses the flag: a gate that ignored it sends
//! everything.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RanEvent, RegionNote, SceneArgs};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The pin the recording was written at, as every replay in this folder pins it.
const CAM_PARAM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// How long one section's script run may take. The granted section runs
/// seventeen calls through the scene bridge on the frame thread.
const CAM_PARAM_WAIT: Duration = Duration::from_secs(60);

/// The replay's fixed ids: the part's own UUID, its owner, and the granter the
/// recording's sections hang their grants off. The part's UUID is the root the
/// recorded sends must name.
const CAM_PARAM_PART: u128 = 0x480c_0001;
const CAM_PARAM_OWNER: u128 = 0x2222;
const CAM_PARAM_GRANTER: u128 = 0x480c_0021;

/// The granter's place, far from the origin so a body position cannot be
/// mistaken for a camera word.
const CAM_PARAM_GRANTER_AT: [f32; 3] = [12.5, 62.0, 23.0];

const CAM_PARAM_SECTIONS: [&str; 5] = [
    "no-grant",
    "wrong-bit",
    "left-region",
    "child-agent",
    "granted",
];

/// The one script every section rez's, the recording's own `Inputs`.
const CAM_PARAM_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/camera-params.lsl");

/// One `code=text@bits` pair of a recorded `set` line.
#[derive(Debug, Clone, PartialEq)]
struct CamParamPair {
    code: i32,
    bits: u32,
    text: String,
}

/// One recorded section.
struct CamParamSection {
    name: String,
    granter: Uuid,
    mask: i32,
    item: Uuid,
    asset: Uuid,
    presence: bool,
    child: bool,
    departed: bool,
    /// The `SetFollowCamProperties` packets, in emission order.
    sets: Vec<Vec<CamParamPair>>,
    /// The `ClearFollowCamProperties` packets, in emission order.
    clears: usize,
    /// The channel-0 says, in emission order, as UTF-8 bytes.
    says: Vec<Vec<u8>>,
}

impl CamParamSection {
    fn name(&self) -> &str {
        &self.name
    }
}

/// The whole recording.
struct CamParamRecording {
    pin: String,
    source: String,
    sections: Vec<CamParamSection>,
}

impl CamParamRecording {
    fn section(&self, name: &str) -> &CamParamSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn cam_param_word<'a, T: std::str::FromStr>(
    words: &mut impl Iterator<Item = &'a str>,
    what: &str,
) -> T {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("{what} ran out of words"));
    word.parse()
        .unwrap_or_else(|_| panic!("{what} does not parse: {word}"))
}

fn cam_param_hex_decode(text: &str) -> Vec<u8> {
    // The bytes and not the `&str`'s chars: a hex word is two ASCII digits per
    // byte, and slicing the string at computed offsets would panic on a char
    // boundary rather than answer "not hex".
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "a hex word has an odd length: {text}"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let word = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("a hex word is not hex: {error}"));
            u8::from_str_radix(word, 16)
                .unwrap_or_else(|error| panic!("a hex word is not hex: {error}"))
        })
        .collect()
}

fn cam_param_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One `code=text@bits` word of a `set` line.
fn cam_param_pair(word: &str, what: &str) -> CamParamPair {
    let (code, rest) = word
        .split_once('=')
        .unwrap_or_else(|| panic!("{what} holds no '=': {word}"));
    let (text, bits) = rest
        .split_once('@')
        .unwrap_or_else(|| panic!("{what} holds no '@': {word}"));
    CamParamPair {
        code: code
            .parse()
            .unwrap_or_else(|error| panic!("{what}'s code is not an integer: {error}")),
        bits: u32::from_str_radix(bits, 16)
            .unwrap_or_else(|error| panic!("{what}'s bits are not hex: {error}")),
        text: text.to_owned(),
    }
}

/// The recording, parsed line by line. Every line the file holds is one this
/// parser knows, so an unrecognised line fails the run rather than being
/// skipped: the file is the expectation, and a line it grew would otherwise be
/// silently unmatched. The digest comes first and ahead of every caller's own
/// assertions, as the sibling set's loader does (`camera_getters_replay.rs`
/// 177-185): a recording edited by hand without its `.sha256` being rewritten
/// then fails here rather than replaying bytes the pin never sent.
fn cam_param_recording() -> CamParamRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/camera-params.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/camera-params.sha256");
    assert_eq!(
        cam_param_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut pin = String::new();
    let mut source = String::new();
    let mut sections: Vec<CamParamSection> = Vec::new();
    let mut current: Option<CamParamSection> = None;
    for (number, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        let Some(head) = words.next() else {
            continue;
        };
        match head {
            "pin" => {
                assert!(sections.is_empty(), "a pin line follows a section");
                pin = cam_param_word(&mut words, "a pin line");
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                let name = cam_param_word::<String>(&mut words, "a section line");
                assert!(words.next().is_none(), "a section line has extra words");
                assert!(
                    CAM_PARAM_SECTIONS.contains(&name.as_str()),
                    "line {}: the section `{name}` is not one of the recording's five",
                    number + 1
                );
                // The previous section closes here: a recording's sections do
                // not nest, so an open one at a new `section` line is the one
                // just finished.
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(CamParamSection {
                    name,
                    granter: Uuid::nil(),
                    mask: 0,
                    item: Uuid::nil(),
                    asset: Uuid::nil(),
                    presence: false,
                    child: false,
                    departed: false,
                    sets: Vec::new(),
                    clears: 0,
                    says: Vec::new(),
                });
            }
            "engine" | "item" | "presence" | "object" | "child-agent" | "departed" => {
                let section = current.as_mut().expect("a line outside a section");
                match head {
                    "engine" => {
                        let _: String = cam_param_word(&mut words, "an engine line");
                        assert!(words.next().is_none(), "an engine line has extra words");
                    }
                    "item" => {
                        section.item = cam_param_word::<Uuid>(&mut words, "an item line's item id");
                        assert_eq!(
                            words.next(),
                            Some("asset"),
                            "an item line's second word is not `asset`"
                        );
                        section.asset =
                            cam_param_word::<Uuid>(&mut words, "an item line's asset id");
                        assert!(words.next().is_none(), "an item line has extra words");
                    }
                    "presence" => {
                        let who = cam_param_word::<Uuid>(&mut words, "a presence line's id");
                        assert_eq!(
                            who, section.granter,
                            "a presence line names {who}, not the section's granter"
                        );
                        section.presence = true;
                        assert!(words.next().is_none(), "a presence line has extra words");
                    }
                    "object" => {
                        let relation = cam_param_word::<String>(&mut words, "an object line");
                        assert_eq!(relation, "root", "an object line is not `object root`");
                        assert!(words.next().is_none(), "an object line has extra words");
                    }
                    "child-agent" => {
                        section.child = true;
                        assert!(words.next().is_none(), "a child-agent line has extra words");
                    }
                    "departed" => {
                        section.departed = true;
                        assert!(words.next().is_none(), "a departed line has extra words");
                    }
                    // Unreachable: the arm above lists the six heads this group
                    // takes. It is here so a seventh head added to that list
                    // fails loudly instead of being read as a departure.
                    group_head => panic!(
                        "line {}: `{group_head}` is in the section-line group and has no arm",
                        number + 1
                    ),
                }
            }
            "grant" => {
                let section = current.as_mut().expect("a line outside a section");
                section.granter = cam_param_word(&mut words, "a grant line's granter");
                section.mask = cam_param_word(&mut words, "a grant line's mask");
                assert!(words.next().is_none(), "a grant line has extra words");
            }
            "script" => {
                // Every section rez's the one source, so the line is the same
                // in all five and the parser keeps the last; the per-section
                // check in the drive compares it against the file the replay
                // itself compiles in.
                current.as_mut().expect("a line outside a section");
                source = cam_param_word(&mut words, "a script line");
                assert!(words.next().is_none(), "a script line has extra words");
            }
            "set" => {
                let section = current.as_mut().expect("a line outside a section");
                let mut pairs = Vec::new();
                for word in words {
                    pairs.push(cam_param_pair(
                        word,
                        &format!("a set line of {}", section.name),
                    ));
                }
                section.sets.push(pairs);
            }
            "clear" => {
                let section = current.as_mut().expect("a line outside a section");
                let relation = cam_param_word::<String>(&mut words, "a clear line");
                assert_eq!(relation, "root", "a clear line is not `clear root`");
                assert!(words.next().is_none(), "a clear line has extra words");
                section.clears += 1;
            }
            "said" => {
                let section = current.as_mut().expect("a line outside a section");
                let channel: i32 = cam_param_word(&mut words, "a said line's channel");
                assert_eq!(channel, 0, "a said line is not on channel 0");
                let hex: String = cam_param_word(&mut words, "a said line's hex");
                section.says.push(cam_param_hex_decode(&hex));
            }
            other => panic!("line {}: unrecognised recording line `{other}`", number + 1),
        }
    }
    assert!(!pin.is_empty(), "the recording holds no pin line");
    assert!(!source.is_empty(), "the recording holds no script line");
    if let Some(done) = current.take() {
        sections.push(done);
    }
    assert_eq!(
        sections.len(),
        CAM_PARAM_SECTIONS.len(),
        "the recording holds {} sections, the row's five",
        sections.len()
    );
    for (index, name) in CAM_PARAM_SECTIONS.iter().enumerate() {
        assert_eq!(
            sections[index].name, *name,
            "the recording's section {index} is `{}`",
            sections[index].name
        );
    }
    CamParamRecording {
        pin,
        source,
        sections,
    }
}

/// The section's part, under the section's own grant: the rezzed item's
/// `perms_granter` and `perms_mask`, the words the pin's `GetInventorySelf`
/// (527-555) reads off the task-inventory row.
fn cam_param_part(section: &CamParamSection) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(CAM_PARAM_PART);
    part.owner_id = Uuid::from_u128(CAM_PARAM_OWNER);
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
fn cam_param_frame(section: &CamParamSection) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![cam_param_part(section)],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// The section's script through the frame's region-start path: the start's own
/// answer, every say the sink handed over, and the receiver left open so the
/// caller can drain the notes a settle window adds. The two say lists are not
/// additive — a synchronous drive leaves the answer's says in the sink's
/// channel before its reply, so the answer is the head of the run and not a
/// part of it (`camera_getters_replay.rs` 813-819 reads it the same way, and
/// concatenating the two was measured to double every say).
fn run_cam_param_script(
    frame: &TerrainFrame,
    section: &CamParamSection,
) -> (
    Vec<HostSay>,
    Vec<HostSay>,
    std::sync::mpsc::Receiver<RegionNote>,
) {
    let item = RegionScriptItem {
        item_id: section.item,
        part_id: Uuid::from_u128(CAM_PARAM_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            CAM_PARAM_SOURCE.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the {} section did not start: {other:?}", section.name()),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + CAM_PARAM_WAIT;
    while !finished {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => run.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                finished = ran
                    .iter()
                    .any(|&(event, ran_ok)| event == RanEvent::StateEntry && ran_ok)
            }
            Ok(other) => panic!("the {} section's sink got {other:?}", section.name()),
            Err(error) => panic!(
                "the {} section's start did not finish within {CAM_PARAM_WAIT:?}: {error}, \
                 after {} said lines",
                section.name(),
                run.len()
            ),
        }
    }
    (answer, run, rx)
}

/// One section's whole replay: the part under the recorded grant, the viewer
/// logged in and arrived when the section has one and marked a child agent
/// after the arrival when the section says so, the departure when the section
/// carries one, the script run through the region-start path, the viewer's
/// packets read off its feed, and every count and byte against the recording.
fn run_cam_param_section(recording: &CamParamRecording, name: &str) {
    let section = recording.section(name);
    assert_eq!(
        recording.source,
        cam_param_sha256(CAM_PARAM_SOURCE.as_bytes()),
        "the {} section's script hash is not the recording's",
        name
    );
    // The recording's own fixed ids, checked before anything runs: the
    // granter every section but the zero-granter one hangs its grant off, and
    // each section's item and asset pair derived from its ordinal — the ids
    // the rig numbers its sections with, so a recording that renumbered them
    // would not replay against the part this drive rezzes.
    assert_eq!(
        section.granter,
        if name == "no-grant" {
            Uuid::nil()
        } else {
            Uuid::from_u128(CAM_PARAM_GRANTER)
        },
        "the {} section's granter is not the one the rig granted",
        name
    );
    let ordinal = CAM_PARAM_SECTIONS
        .iter()
        .position(|held| *held == name)
        .expect("a section the recording's five does not hold") as u128;
    assert_eq!(
        section.item,
        Uuid::from_u128(0x480c_0100 + ordinal + 1),
        "the {} section's item id is not the pinned one",
        name
    );
    assert_eq!(
        section.asset,
        Uuid::from_u128(0x480c_0200 + ordinal + 1),
        "the {} section's asset id is not the pinned one",
        name
    );
    let frame = cam_param_frame(section);
    let granter = section.granter;
    let mut feed: Option<Arc<ViewerFeed>> = None;
    if section.presence {
        login(&frame, granter, pose_at(CAM_PARAM_GRANTER_AT));
        // Every section arrives before it runs, the rig asserting the presence
        // is a root first (`Require(!sp.IsChildAgent, …)`,
        // `Sets/CameraParams.cs` 298). `Body::new` starts `child: false`, so an
        // arrival is what the pin's rig reads as a root; skipping it here leaves
        // the flag down and the gate sending.
        reuse(&frame, granter);
        let (_local_id, attached, _seeds) = attach(&frame, granter);
        if section.child {
            // The rig's own `sp.IsChildAgent = true` (300) on an arrived
            // presence: the provisional inbound that turns the body's child
            // flag and nothing else (`EntityTransferModule.cs` 1418).
            frame
                .set_child(granter, true)
                .expect("the frame is running");
            wait_frames(&frame, 2);
        }
        feed = Some(attached);
    }
    if section.departed {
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
    let (answer, mut run, rx) = run_cam_param_script(&frame, section);
    wait_frames(&frame, 3);
    // The notes the settle window added, drained after it and not before: a say
    // the frame emits past the run's end lands here, where the compare below
    // refuses it, instead of going unseen.
    while let Ok(note) = rx.try_recv() {
        if let RegionNote::Says(says) = note {
            run.extend(says);
        }
    }
    assert!(
        run.starts_with(&answer),
        "the {} section's answer is not the head of its run: the answer holds {} \
         lines, the run {}",
        name,
        answer.len(),
        run.len()
    );

    let (mut sets, mut clears) = (Vec::new(), Vec::new());
    if let Some(feed) = feed.as_ref() {
        for packet in feed.take_avatar_packets(usize::MAX) {
            match packet {
                AvatarPacket::SetFollowCamProperties(packet) => sets.push(packet),
                AvatarPacket::ClearFollowCamProperties(packet) => clears.push(packet),
                _ => {}
            }
        }
    }
    let root = Uuid::from_u128(CAM_PARAM_PART);

    assert_eq!(
        sets.len(),
        section.sets.len(),
        "the {} section sent {} SetFollowCamProperties, the pin recorded {}",
        name,
        sets.len(),
        section.sets.len()
    );
    for (index, (got, want)) in sets.iter().zip(&section.sets).enumerate() {
        assert_eq!(
            got.object_data.object_id, root,
            "set {index} of the {} section names {} as its object, not the root {}",
            name, got.object_data.object_id, root
        );
        assert_eq!(
            got.camera_property.len(),
            want.len(),
            "set {index} of the {} section carries {} pairs, the pin recorded {}",
            name,
            got.camera_property.len(),
            want.len()
        );
        for (pair, recorded) in got.camera_property.iter().zip(want) {
            assert_eq!(
                pair.type_, recorded.code,
                "set {index} of the {} section: the pair's code",
                name
            );
            assert_eq!(
                pair.value.to_bits(),
                recorded.bits,
                "set {index} of the {} section: the pair's bits are {:08x}, \
                 the pin recorded {} at {:08x}",
                name,
                pair.value.to_bits(),
                recorded.text,
                recorded.bits
            );
        }
    }
    assert_eq!(
        clears.len(),
        section.clears,
        "the {} section sent {} ClearFollowCamProperties, the pin recorded {}",
        name,
        clears.len(),
        section.clears
    );
    for (index, got) in clears.iter().enumerate() {
        assert_eq!(
            got.object_data.object_id, root,
            "clear {index} of the {} section names {} as its object, not the root {}",
            name, got.object_data.object_id, root
        );
    }

    let says: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| say.message.clone())
        .collect();
    assert_eq!(
        says, section.says,
        "the {} section's channel-0 says are not the recording's",
        name
    );
    let shouted: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| say.message.clone())
        .collect();
    assert!(
        shouted.is_empty(),
        "the {} section shouted {:?}; neither body runs ScriptShoutError",
        name,
        shouted
    );
}

#[test]
fn the_recording_is_the_pins_and_the_one_source() {
    let recording = cam_param_recording();
    assert_eq!(recording.pin, CAM_PARAM_PIN, "the recording's pin");
    assert_eq!(
        recording.sections.len(),
        CAM_PARAM_SECTIONS.len(),
        "the recording's section count"
    );
    // The one source every section rez's, as the hash the recording carries.
    // Without this the four drive tests would each be replaying a script the
    // recording never ran, and their counts would still match.
    assert_eq!(
        recording.source,
        cam_param_sha256(CAM_PARAM_SOURCE.as_bytes()),
        "the recording's script hash is not the source this replay compiles in"
    );
}

#[test]
fn the_no_grant_section_sends_nothing() {
    run_cam_param_section(&cam_param_recording(), "no-grant");
}

#[test]
fn the_wrong_bit_section_sends_nothing_and_shouts_nothing() {
    run_cam_param_section(&cam_param_recording(), "wrong-bit");
}

#[test]
fn the_left_region_section_sends_nothing() {
    run_cam_param_section(&cam_param_recording(), "left-region");
}

#[test]
fn the_child_agent_section_sends_nothing() {
    run_cam_param_section(&cam_param_recording(), "child-agent");
}

#[test]
fn the_granted_section_matches_the_recording_pair_by_pair() {
    run_cam_param_section(&cam_param_recording(), "granted");
}

// ── The wire bytes against the two protocol fixtures ────────────────────────
//
// `fixtures/oracle/packet/` already holds both packets, and the protocol's
// manifest-driven round trip re-encodes each. What neither proves is that the
// packet **this row builds** encodes to them, so these two feed the fixture
// file's own inputs through the frame's builders and compare every byte from
// the message number on.
//
// Their provenance is a C# library's and not a server's, and the directory says
// so: `fixtures/oracle/README.md` opens "Bytes produced by `cargo xtask oracle
// generate` from the libopenmetaverse revision named in `manifest.json`", which
// is `a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b` — `docs/REFERENCES.md` 13's
// "The OpenMetaverse build Tranquillity ships (NuGet `UtopiaSkye.OpenMetaverse`
// 1.2.9) … byte-level oracle for packets and LLSD". Both files were added by
// `0ab726cf48`, the protocol codegen's own commit (#9), and are two of the
// manifest's 686 cases, so they are pre-existing and not this row's. This file
// keeps the shorter word "capture" for the two fixture datagrams, and what the
// two tests witness is that Ferroan's builder agrees with the C# encoder
// Tranquillity ships for messages 159 and 160 — not that a running OpenSim
// region wrote these bytes. No such capture is in the tree and taking one needs
// a live grid (AGENTS.md §4), so the row's wire-byte evidence stops here and
// its behavioural evidence is the pin's own recording.
//
// The layout is read off the two files and off `packet.rs`, and named here so
// a reader can check it against them by eye. Both datagrams carry the
// six-byte header the circuit writes — flags `0x40` reliable at 0, a zero
// sequence at 1..5 and a zero extra length at 5 — and then the message number,
// which the template marks `Low` for both (159 and 160) and `MsgId::Low`
// writes as `ff ff` plus the number big-endian, four bytes at 6..10. The
// object id, `m_host.ParentUUID`, is the next sixteen bytes at 10..26 and is
// `00112233-4455-6677-8899-aabbccddeeff` in both. The setter then carries the
// `CameraProperty` block: a one-byte count of one at 26, the pair's type as
// four little-endian bytes at 27..31 and its value as four more at 31..35,
// which is the whole of its 35 bytes. The clearer's body ends at the object,
// its 26 bytes.
//
// The sequence is the viewer's, so the compare starts at the message number
// and the header's flags are asserted separately.

/// The fixture `SetFollowCamProperties` datagram, 35 bytes.
const CAM_PARAM_SET_CAPTURE: &[u8] =
    include_bytes!("../../../../../fixtures/oracle/packet/SetFollowCamProperties.bin");

/// The fixture `ClearFollowCamProperties` datagram, 26 bytes.
const CAM_PARAM_CLEAR_CAPTURE: &[u8] =
    include_bytes!("../../../../../fixtures/oracle/packet/ClearFollowCamProperties.bin");

/// The fixture packets' object id: `m_host.ParentUUID`, the object's root,
/// the sixteen bytes at 10..26 — after the six-byte header and the four-byte
/// message number.
fn cam_param_captured_object(capture: &[u8]) -> Uuid {
    assert!(
        capture.len() >= 26,
        "a captured follow-cam datagram is {} bytes, too short to hold an object id",
        capture.len()
    );
    Uuid::from_slice(&capture[10..26]).expect("the captured object id is sixteen bytes")
}

/// Encode one message the way the circuit's `encode_payload` does — the
/// message number, then the body — and answer the bytes from the number on.
fn cam_param_encode<M: ferroan_protocol::Msg>(message: &M) -> Vec<u8> {
    let mut writer = ferroan_protocol::Writer::new();
    M::ID.encode(&mut writer.buf);
    message.encode_body(&mut writer);
    writer.buf
}

#[test]
fn the_set_packet_encodes_to_the_captured_datagram() {
    assert_eq!(
        CAM_PARAM_SET_CAPTURE[0], 0x40,
        "the captured packet's flags"
    );
    assert_eq!(
        CAM_PARAM_SET_CAPTURE[1..6],
        [0, 0, 0, 0, 0],
        "the captured packet's sequence and extra length"
    );
    let object = cam_param_captured_object(CAM_PARAM_SET_CAPTURE);
    let mut parameters = std::collections::BTreeMap::new();
    // The fixture's own pair, read off its bytes at 27..35: the type as the
    // four little-endian bytes `04 03 02 01` and the value as `00 00 c0 3f`,
    // which little-endian is `1.5f32`. The type is the file's and not a camera
    // code this row chose, and the object id is read off the same file at
    // 10..26, so the test names neither: `fixtures/oracle/README.md` puts the
    // field values in `docs/PROTOCOL.md` and the packet files as "one datagram
    // per message in libopenmetaverse's template". The claim stays the one the
    // brief asks for — these bytes out of Ferroan's builder are the bytes the
    // C# encoder Tranquillity ships writes for this message.
    parameters.insert(
        i32::from_le_bytes([0x04, 0x03, 0x02, 0x01]),
        f32::from_le_bytes([0x00, 0x00, 0xc0, 0x3f]),
    );
    let packet = crate::frame::scene_camera_params::follow_cam_set_packet(object, &parameters);
    assert_eq!(
        cam_param_encode(&packet),
        &CAM_PARAM_SET_CAPTURE[6..],
        "Ferroan's SetFollowCamProperties is not the fixture datagram's bytes"
    );
}

#[test]
fn the_clear_packet_encodes_to_the_captured_datagram() {
    assert_eq!(
        CAM_PARAM_CLEAR_CAPTURE[0], 0x40,
        "the captured packet's flags"
    );
    assert_eq!(
        CAM_PARAM_CLEAR_CAPTURE[1..6],
        [0, 0, 0, 0, 0],
        "the captured packet's sequence and extra length"
    );
    let object = cam_param_captured_object(CAM_PARAM_CLEAR_CAPTURE);
    let packet = crate::frame::scene_camera_params::follow_cam_clear_packet(object);
    assert_eq!(
        cam_param_encode(&packet),
        &CAM_PARAM_CLEAR_CAPTURE[6..],
        "Ferroan's ClearFollowCamProperties is not the fixture datagram's bytes"
    );
}

// ── The one bound no recording carries ──────────────────────────────────────
//
// The cap is driven through the frame's own request path on the recording's
// `granted` setup rather than read off a second scene state, so what it
// measures is the path the recording measures. It cannot come from a
// recording: the largest list the pin's own set writes names 23 codes, and
// the pin caps no walk at all (AGENTS.md §6 bounds every size that comes from
// outside, and this is the one the wire's own one-byte count forces —
// `docs/limits/script.scene-camera-params.md`).
//
// The vector rule's wrapping keys are not here and cannot be. The arm admits
// only 9, 13 and 17 (`LSLSystemAPI.cs` 3654), so its three keys are 12, 16
// and 20 on every input the walk can reach, and `wrapping_add` and `+` answer
// identically there. A test for the wrap would be a test of an unreachable
// branch, which is why the code keeps the wrapping form as a guard and the
// row's docs say so rather than listing it as a behaviour.

/// The recording's `granted` section's setup as a handle: the part under the
/// camera-bit grant, its granter logged in and arrived — the rig asserting
/// the presence is a root before it runs (`Sets/CameraParams.cs` 298) — and
/// attached, so the viewer's feed is where a send lands.
fn cam_param_driving_frame(section: &CamParamSection) -> (TerrainFrame, Arc<ViewerFeed>) {
    let frame = cam_param_frame(section);
    let granter = section.granter;
    login(&frame, granter, pose_at(CAM_PARAM_GRANTER_AT));
    reuse(&frame, granter);
    let (_local_id, feed, _seeds) = attach(&frame, granter);
    (frame, feed)
}

/// One `llSetCameraParams` call through the frame's request path, answered
/// the way the script thread's would be.
fn cam_param_set_call(
    frame: &TerrainFrame,
    section: &CamParamSection,
    list: Vec<ListValue>,
) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_SET_CAMERA_PARAMS,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(CAM_PARAM_PART)),
                item: Some(section.item),
                args: SceneArgs {
                    lists: vec![list],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(CAM_PARAM_WAIT)
        .expect("the frame did not answer")
}

/// A flat `[code, value, code, value, ...]` list, the shape the engine
/// marshals an LSL list of an integer and a float into.
fn cam_param_flat_list(codes: impl Iterator<Item = i32>) -> Vec<ListValue> {
    codes
        .flat_map(|code| [ListValue::Int(code), ListValue::Float(1.5)])
        .collect()
}

/// The follow-cam packets one viewer's feed holds, in emission order: the
/// setter's and the clearer's. Both are drained off the feed rather than
/// counted, so a test that drives one call after another reads only its own.
fn cam_param_follow_cam_packets(
    feed: &ViewerFeed,
) -> (
    Vec<ferroan_protocol::msgs::SetFollowCamProperties>,
    Vec<ferroan_protocol::msgs::ClearFollowCamProperties>,
) {
    let (mut sets, mut clears) = (Vec::new(), Vec::new());
    for packet in feed.take_avatar_packets(usize::MAX) {
        match packet {
            AvatarPacket::SetFollowCamProperties(packet) => sets.push(*packet),
            AvatarPacket::ClearFollowCamProperties(packet) => clears.push(*packet),
            _ => {}
        }
    }
    (sets, clears)
}

/// The wire's parameter cap through the frame's own answer: 255 distinct codes
/// send all 255 pairs in one packet and report nothing, and the 256th is past
/// the cap, so the call is refused on `script.scene-camera-params` with the
/// count the walk would have reached, puts nothing on the granter's viewer and
/// answers the script the refusal's text. A port that truncated the packet at
/// the count byte instead of refusing would pass every test the recording
/// alone gives this row — its largest list names 23 codes.
#[test]
fn the_parameter_cap_sends_at_255_and_refuses_at_256() {
    let recording = cam_param_recording();
    let section = recording.section("granted");
    // Codes 100 and up. 9, 13 and 17 are the pin's three vector rules, and a
    // float at one of them is dropped and charged nothing (3656), which would
    // put three of the codes under the cap and measure the wrong thing.
    let codes = 100..356;
    let (frame, feed) = cam_param_driving_frame(section);
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_SCENE_CAMERA_PARAMS,
    );

    let answer = cam_param_set_call(
        &frame,
        section,
        cam_param_flat_list(codes.clone().take(255)),
    );
    wait_frames(&frame, 2);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the 255-pair call is not the pin's silent answer"
    );
    let (sets, clears) = cam_param_follow_cam_packets(&feed);
    assert_eq!(
        (sets.len(), clears.len()),
        (1, 0),
        "the 255-pair call sent {} sets and {} clears",
        sets.len(),
        clears.len()
    );
    assert_eq!(
        sets[0].camera_property.len(),
        255,
        "the 255-pair call's packet carries {} pairs, so the cap is below 255",
        sets[0].camera_property.len()
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_SCENE_CAMERA_PARAMS
        ),
        before,
        "the 255-pair call reported a refusal"
    );

    let answer = cam_param_set_call(&frame, section, cam_param_flat_list(codes));
    wait_frames(&frame, 2);
    assert_eq!(
        answer,
        SceneAnswer::Failed("llSetCameraParams passed the camera parameter cap".into()),
        "the capped call is not the frame's refusal"
    );
    let (sets, clears) = cam_param_follow_cam_packets(&feed);
    assert_eq!(
        (sets.len(), clears.len()),
        (0, 0),
        "the capped call sent {} sets and {} clears",
        sets.len(),
        clears.len()
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_SCENE_CAMERA_PARAMS
        ) - before,
        1,
        "the capped call did not report the refusal on its id"
    );
}

// ── The object id is the group's root, not the calling part ─────────────────
//
// Every section above rez's a solo prim, so `describe`'s `root_local_id` is the
// calling part's own local id and the packet names that part's UUID whether the
// handler resolves the root or not. The tree-shape self-review at `35b21328a4`
// named the hole: a port naming the calling part would pass every test the
// recording and the cap give this row, and the behaviour it would break is the
// pin's `m_host.ParentUUID` (`LSLSystemAPI.cs` 3666 and 3678) on a script
// running on a child prim of a linkset. No recording can carry it —
// `SchedulerHarness.cs` 118 rez's one prim — so this drives the frame's own
// request path on a two-part group, the shape `prim_media_replay.rs` 400-416
// sets up for the same reason, and reads the object id off the packets the
// granter's viewer receives.
//
// The expectation is the pin's and not decoded from the drive: the group's root
// is `ObjectGroup`'s `parts.first()`, which is what `describe`'s `root_local_id`
// carries (`stored_scene.rs` 2000 and 2018), and the packet names that part's
// UUID.

/// The linkset's root: a part carrying no script, first in `ObjectGroup`'s
/// `parts` and therefore the root the frame's own resolution takes.
const CAM_PARAM_LINK_ROOT: u128 = 0x480c_0031;

/// The linkset's child and the part the drive names: `CAM_PARAM_PART`'s own
/// UUID, so the grant and the script row the recording's `granted` section
/// writes are on the part that runs, and the only difference between the two
/// parts is which one is the root.
const CAM_PARAM_LINK_CHILD: u128 = 0x480c_0001;

/// A frame whose group holds a root carrying no script and the section's part
/// as its child, with the granter logged in, arrived and attached exactly as
/// `cam_param_driving_frame` leaves them.
fn cam_param_linkset_frame(section: &CamParamSection) -> (TerrainFrame, Arc<ViewerFeed>) {
    let mut root = crate::xml::blank_part();
    root.uuid = Uuid::from_u128(CAM_PARAM_LINK_ROOT);
    root.owner_id = Uuid::from_u128(CAM_PARAM_OWNER);
    root.link_num = 1;
    let mut child = cam_param_part(section);
    child.uuid = Uuid::from_u128(CAM_PARAM_LINK_CHILD);
    child.link_num = 2;
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, child],
        }]),
        None,
    )
    .expect("the frame starts");
    let granter = section.granter;
    login(&frame, granter, pose_at(CAM_PARAM_GRANTER_AT));
    reuse(&frame, granter);
    let (_local_id, feed, _seeds) = attach(&frame, granter);
    (frame, feed)
}

/// One follow-cam call through the frame's request path, named on `owner` and
/// answered the way the script thread's would be. `list` is `None` for the
/// clearer, which takes no argument and reads none.
fn cam_param_call_from(
    frame: &TerrainFrame,
    section: &CamParamSection,
    owner: Uuid,
    func: i32,
    list: Option<Vec<ListValue>>,
) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(owner),
                item: Some(section.item),
                args: SceneArgs {
                    lists: list.map(|one| vec![one]).unwrap_or_default(),
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(CAM_PARAM_WAIT)
        .expect("the frame did not answer")
}

/// Both sends name the group's root and not the part the script runs on: the
/// setter's `m_host.ParentUUID` (3666) and the clearer's (3678), the same
/// relation the recording's `object root` line records for the pin's own solo
/// prim and which a solo prim cannot tell apart from the calling part.
#[test]
fn the_packet_names_the_group_root_and_not_the_calling_child() {
    let recording = cam_param_recording();
    let section = recording.section("granted");
    let (frame, feed) = cam_param_linkset_frame(section);
    let root = Uuid::from_u128(CAM_PARAM_LINK_ROOT);
    let child = Uuid::from_u128(CAM_PARAM_LINK_CHILD);
    assert_ne!(
        root, child,
        "the fixture's two parts share a UUID, so nothing tells the root from the child"
    );

    // The setter: one packet, and codes 0 through 3 are four of the pin's float
    // rules, so the walk keeps all four and the packet is not an empty one.
    let answer = cam_param_call_from(
        &frame,
        section,
        child,
        SCENE_SET_CAMERA_PARAMS,
        Some(cam_param_flat_list(0..4)),
    );
    wait_frames(&frame, 2);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "a granted call from a child part is not the pin's silent answer"
    );
    let (sets, clears) = cam_param_follow_cam_packets(&feed);
    assert_eq!(
        (sets.len(), clears.len()),
        (1, 0),
        "the setter sent {} sets and {} clears",
        sets.len(),
        clears.len()
    );
    assert_eq!(
        sets[0].camera_property.len(),
        4,
        "the setter's packet carries {} pairs, so the walk refused one of 0 through 3",
        sets[0].camera_property.len()
    );
    assert_eq!(
        sets[0].object_data.object_id, root,
        "the setter's packet names {} and not the group's root {}",
        sets[0].object_data.object_id, root
    );

    // The clearer: the same relation, and a call carrying no argument.
    let answer = cam_param_call_from(&frame, section, child, SCENE_CLEAR_CAMERA_PARAMS, None);
    wait_frames(&frame, 2);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "a granted clear from a child part is not the pin's silent answer"
    );
    let (sets, clears) = cam_param_follow_cam_packets(&feed);
    assert_eq!(
        (sets.len(), clears.len()),
        (0, 1),
        "the clear sent {} sets and {} clears",
        sets.len(),
        clears.len()
    );
    assert_eq!(
        clears[0].object_data.object_id, root,
        "the clearer's packet names {} and not the group's root {}",
        clears[0].object_data.object_id, root
    );
}
