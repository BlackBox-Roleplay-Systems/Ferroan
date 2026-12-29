// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q497's ten pose calls against the pin:
//! `fixtures/script-oracle/position.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds three sections, one per part state: the root prim's
//! own pose read and written, the physical prim's `llSetRegionPos` no-op
//! beside its `llSetPos` move, and the linkset child's own pose with the
//! root's turn and the root-rotation product. Every position case's answer
//! is the pin's exact text (the script's own F and V functions), said with
//! `llSay` on channel 0, so an answer one ulp off, a clamp taken to a
//! different bound, a write that landed on the wrong part or nowhere, all
//! fail the compare byte for byte. The three rotation reads ride the
//! engine's `(string)` cast in the said text; the two rotation writes ride
//! the bit-exact `root-rot`/`child-rot` direct reads the recording carries
//! around each run, compared with `to_bits()` — LSL exposes no exact
//! rotation text, so the writes cannot ride the say channel.
//!
//! `position.lsl` is the script the recording is of and `position-cases.txt`
//! the name and expression of every case; the recording's own `script` line
//! ties the two to the said lines, and `position.sha256` covers the
//! recording.
//!
//! The rules the recording cannot carry are tested beside the replay — the
//! gone part's null-host answer (D181), which a recording cannot drive
//! because a part derezzed before its script rezzes never runs it at all.

use super::*;
use ferroan_scripting::{RanEvent, RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const POSITION_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const POSITION_WAIT: Duration = Duration::from_secs(30);

/// The recorded part ids and item ids of the replay, distinct per section.
const POSITION_ROOT_UUID: u128 = 0x4970_0001;
const POSITION_CHILD_UUID: u128 = 0x4970_0002;
const POSITION_ITEM_ROOT: u128 = 0x4970_0011;
const POSITION_ITEM_PHYSICAL: u128 = 0x4970_0012;
const POSITION_ITEM_CHILD: u128 = 0x4970_0013;

/// The prim's placement (Position.cs `PositionRootAt`), the linkset root's
/// turn (Position.cs `PositionRootRot`, 180 degrees about Z — exact, and its
/// product with the child's normalised rotation stays axis-aligned) and the
/// child's offset (Position.cs `PositionChildOffset`).
const POSITION_ROOT_AT: [f32; 3] = [128.0, 128.0, 30.0];
const POSITION_ROOT_ROT: [f32; 4] = [0.0, 0.0, 1.0, 0.0];
const POSITION_CHILD_OFFSET: [f32; 3] = [4.0, 0.0, 0.0];

/// The flat ground under every section (Position.cs `PositionGround`): the
/// height `llSetRegionPos` clamps to, and the height the just-below case
/// (19.95) is measured against.
const POSITION_GROUND: f32 = 20.0;

/// `PrimFlags.Physics` — the bit the physical section's part carries and
/// `llSetRegionPos`'s no-op reads (stored_scene's own `PHYSICS`).
const POSITION_PHYSICS: u32 = 1;

/// Identity: the rotation every section's part starts at.
const POSITION_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_section(sections: &mut [PositionSection]) -> &mut PositionSection {
    sections
        .last_mut()
        .expect("a position.txt line before any section")
}

/// One recorded section: its name, its said bytes in case order, the part
/// rotations it records around its run, and the queue the run left.
struct PositionSection {
    name: String,
    says: Vec<Vec<u8>>,
    root_before: Option<[f32; 4]>,
    root_after: Option<[f32; 4]>,
    child_before: Option<[f32; 4]>,
    child_after: Option<[f32; 4]>,
    queue: Option<usize>,
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the engine, the script hash per section, and the
/// shape — three sections in the order the oracle runs them, one said line
/// per case per section, an empty queue, the root's rotation around every
/// run and the child's around the linkset's.
struct PositionRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    sections: Vec<PositionSection>,
}

impl PositionRecording {
    fn section(&self, name: &str) -> &PositionSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn position_recording() -> PositionRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/position.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/position.sha256");
    assert_eq!(
        position_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/position.lsl");
    let script_hash = position_sha256(script.as_bytes());
    let cases_text = include_str!("../../../../../fixtures/script-oracle/position-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut sections: Vec<PositionSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(POSITION_PIN),
                    "position.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(PositionSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    root_before: None,
                    root_after: None,
                    child_before: None,
                    child_after: None,
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "position.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "a position.txt section is not the recording of position.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_section(&mut sections).says.push(bytes);
            }
            Some("root-rot") => {
                let when = words
                    .next()
                    .expect("a root-rot line has no before or after");
                let value = rot_quad(&mut words, "root-rot");
                let section = current_section(&mut sections);
                match when {
                    "before" => section.root_before = Some(value),
                    "after" => section.root_after = Some(value),
                    other => panic!("unknown root-rot {other} in position.txt"),
                }
            }
            Some("child-rot") => {
                let when = words
                    .next()
                    .expect("a child-rot line has no before or after");
                let value = rot_quad(&mut words, "child-rot");
                let section = current_section(&mut sections);
                match when {
                    "before" => section.child_before = Some(value),
                    "after" => section.child_after = Some(value),
                    other => panic!("unknown child-rot {other} in position.txt"),
                }
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in position.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        3,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["root", "physical", "linkset"],
        "the recording's sections are not the three part states"
    );
    for (index, section) in sections.iter().enumerate() {
        assert_eq!(
            section.says.len(),
            cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            cases.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        assert!(
            section.root_before.is_some() && section.root_after.is_some(),
            "the {} section does not record the root's rotation around its run",
            section.name
        );
        if index != 2 {
            assert!(
                section.child_before.is_none() && section.child_after.is_none(),
                "the {} section records a child rotation outside the linkset",
                section.name
            );
        }
    }
    let linkset = &sections[2];
    assert!(
        linkset.child_before.is_some() && linkset.child_after.is_some(),
        "the linkset section does not record the child's rotation around its run"
    );
    PositionRecording {
        script,
        cases,
        sections,
    }
}

/// One stored part for the replay: a blank part with the given uuid at the
/// given group position and rotation, the child's offset, and one running LSL
/// item when it names one.
fn position_part(
    uuid: Uuid,
    at: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    flags: u32,
    item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.group_position = at;
    part.rotation = rotation;
    part.offset = offset;
    part.flags = flags;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts over the flat 20.0 terrain
/// and the one-parcel land. The parcel is what the pin's harness allows the
/// in-region moves under from the other side: its `CanObjectEntry` facade has
/// no permissions module registered (`Scene.Permissions.cs` 551-563 returns
/// true with no handler), and the cover parcel carries the same grant on the
/// frame's own path — `PermissionsModule.CanObjectEntry`'s same-parcel grant
/// (`frame.rs`'s `can_object_entry`), which a frame without land would refuse.
fn position_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![POSITION_GROUND; 256 * 256]);
    let parcels = crate::parcels::ParcelMap::test_cover(Uuid::nil(), 0);
    TerrainFrame::with_object_settings(
        Some(map),
        Some(parcels),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
///
/// The start answers **one drive, not the whole sequence**: `ran_state_entry`
/// and `finished` are that drive's readout, and the script thread's scheduler
/// drives the rest. A scene call that leaves the script asleep parks the
/// handler at the next safepoint and ends the drive holding the sleep it
/// wrote — P4.23 (Q275) puts 200 ms behind each of the three pose writes, and
/// the recording's script writes four of them inside one `state_entry` — so
/// the says the section recorded arrive over several drives. The sink is
/// handed the first drive's says and every later drive's, and the end of the
/// run is the state entry's own completion note, so this drains the sink until
/// that note arrives, the shape `camera_replay.rs`, `animation_replay.rs` and
/// `controls_replay.rs` already carry, and both slots of the answer are the
/// sink's list, which is the recording's. A drive the engine does not park is
/// unchanged: its first note is the end of the run and its list is the first
/// drive's.
fn start_position_script(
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
        other => panic!("the section did not start: {other:?}"),
    };
    let mut notes: Vec<HostSay> = Vec::new();
    let mut done = false;
    while !done {
        match rx.recv_timeout(POSITION_WAIT) {
            Ok(RegionNote::Says(says)) => notes.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                done = ran
                    .iter()
                    .any(|&(event, ran_ok)| event == RanEvent::StateEntry && ran_ok);
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!(
                "the section's start did not reach the end of its state entry within \
                 {POSITION_WAIT:?}: {error}"
            ),
        }
    }
    assert!(
        ran_state_entry || !notes.is_empty(),
        "state_entry did not run: the first drive left it unrun and the sink got no say"
    );
    if ran_state_entry {
        assert!(finished, "the region start did not finish");
    }
    // The sink is handed the first drive's says and then every later drive's,
    // so the drive's own list is a prefix of the sink's. A park that dropped
    // one or reordered the two would fail here rather than as a say count.
    assert!(
        notes.starts_with(&first_says),
        "the sink's says do not begin with the first drive's: the two paths disagree"
    );
    (notes.clone(), notes)
}

/// The replay's read of one part's pose, through the stored scene's own read:
/// the same layers the scene calls resolve through — runtime, then the posed
/// overlay, then the admitted snapshot — so a pose the run's writes landed
/// reads back. This is the read `scene_set_region_pos`'s own landing check
/// makes; the frame carries no pose request, and the test is in the crate.
fn read_pose(frame: &TerrainFrame, uuid: Uuid) -> crate::stored_scene::PartPose {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .part_pose(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
}

/// Every said line against the recording, byte for byte, each one named by
/// its case: the answer, the channel and the order are all the pin's.
fn assert_says(what: &str, cases: &[(String, String)], got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "the {what} section's says do not line up with the case list"
    );
    for (((name, _expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The root section: the prim's own pose — read, moved, region-moved and
/// rotated — over the flat ground. The section's answers carry the pin's cap
/// chain (the 10 m the unattached root's move stops at), the region-position
/// answers (inside TRUE, off-region and past-the-edge FALSE without a move,
/// well-below FALSE moved to ground, just-below TRUE moved to ground), all in
/// the script's exact text; the two rotation writes ride the bit-exact
/// after-read, `llSetRot`'s non-unit input being the last state-changing case.
#[test]
fn the_root_section_matches_the_phlox_recording() {
    let recording = position_recording();
    let section = recording.section("root");
    let uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        Some(POSITION_ITEM_ROOT),
    )]);
    let want_before = section
        .root_before
        .expect("the root section records the rotation before the run");
    let before = read_pose(&frame, uuid);
    assert!(
        same_rot(before.local_rotation, want_before),
        "the root's rotation before the run is {}, the recording's is {}",
        rot_text(before.local_rotation),
        rot_text(want_before)
    );
    let (says, notes) = start_position_script(&frame, uuid, POSITION_ITEM_ROOT, recording.script);
    assert_says("root", &recording.cases, &says, &section.says);
    assert_says("root sink", &recording.cases, &notes, &section.says);
    let want_after = section
        .root_after
        .expect("the root section records the rotation after the run");
    let after = read_pose(&frame, uuid);
    assert!(
        same_rot(after.local_rotation, want_after),
        "the root's rotation after the run is {}, the recording's is {}",
        rot_text(after.local_rotation),
        rot_text(want_after)
    );
}

/// The physical section: the pin's `llSetRegionPos` no-op (`group.UsesPhysics`
/// answers FALSE, 2215) beside `llSetPos`, which carries no physics gate
/// (7583-7600) and still moves the root. Every region case answers 0 and
/// leaves the prim where llSetPos put it, so a Ferroan handler that gates
/// llSetPos on physics, or that takes the root section's region answers as the
/// physical ones, fails here and in the root section, by name.
#[test]
fn the_physical_section_matches_the_phlox_recording() {
    let recording = position_recording();
    let section = recording.section("physical");
    let uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        POSITION_PHYSICS,
        Some(POSITION_ITEM_PHYSICAL),
    )]);
    let want_before = section
        .root_before
        .expect("the physical section records the rotation before the run");
    let before = read_pose(&frame, uuid);
    assert!(
        same_rot(before.local_rotation, want_before),
        "the physical part's rotation before the run is {}, the recording's is {}",
        rot_text(before.local_rotation),
        rot_text(want_before)
    );
    let (says, notes) =
        start_position_script(&frame, uuid, POSITION_ITEM_PHYSICAL, recording.script);
    assert_says("physical", &recording.cases, &says, &section.says);
    assert_says("physical sink", &recording.cases, &notes, &section.says);
    let want_after = section
        .root_after
        .expect("the physical section records the rotation after the run");
    let after = read_pose(&frame, uuid);
    assert!(
        same_rot(after.local_rotation, want_after),
        "the physical part's rotation after the run is {}, the recording's is {}",
        rot_text(after.local_rotation),
        rot_text(want_after)
    );
}

/// The linkset section: the script's part is the child, and the pin's `m_host`
/// is the part itself. The child answers its own local position and rotation
/// and the root's; its world position is the root's group position plus its
/// offset turned by the root's 180-degree rotation (AbsolutePosition 1367,
/// the matrix form `obb::rotate_vec` transcribes); `llSetPos` on the child
/// moves its offset within the 256 m cap; `llSetRegionPos` moves the group;
/// `llSetRot` stores the root's rotation times the one given and
/// `llSetLocalRot` the normalised one directly. The recording's root reads
/// before and after and the child's around its run are the replay's four
/// part-rotation compares; an owner that resolved to the root, or a write that
/// hit the group instead of the part, fails here. The child's turn does not
/// single out `obb::rotate_vec` over the rewrite form: its offset (4, 0, 0)
/// under the root's 180-degree Z turn has no cross terms, so both forms agree
/// exactly on these values, and docs/found/Q497.md records the divergence the
/// matrix-form switch is for.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = position_recording();
    let section = recording.section("linkset");
    let root_uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let child_uuid = Uuid::from_u128(POSITION_CHILD_UUID);
    let mut root = position_part(
        root_uuid,
        POSITION_ROOT_AT,
        POSITION_ROOT_ROT,
        [0.0; 3],
        0,
        None,
    );
    root.link_num = 1;
    let mut child = position_part(
        child_uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        POSITION_CHILD_OFFSET,
        0,
        Some(POSITION_ITEM_CHILD),
    );
    child.link_num = 2;
    let frame = position_frame(vec![root, child]);

    let want_root_before = section
        .root_before
        .expect("the linkset section records the root's rotation before the run");
    let want_child_before = section
        .child_before
        .expect("the linkset section records the child's rotation before the run");
    let before_root = read_pose(&frame, root_uuid);
    let before_child = read_pose(&frame, child_uuid);
    assert!(
        same_rot(before_root.local_rotation, want_root_before),
        "the root's rotation before the run is {}, the recording's is {}",
        rot_text(before_root.local_rotation),
        rot_text(want_root_before)
    );
    assert!(
        same_rot(before_child.local_rotation, want_child_before),
        "the child's rotation before the run is {}, the recording's is {}",
        rot_text(before_child.local_rotation),
        rot_text(want_child_before)
    );

    let (says, notes) =
        start_position_script(&frame, child_uuid, POSITION_ITEM_CHILD, recording.script);
    assert_says("linkset", &recording.cases, &says, &section.says);
    assert_says("linkset sink", &recording.cases, &notes, &section.says);

    let want_root_after = section
        .root_after
        .expect("the linkset section records the root's rotation after the run");
    let want_child_after = section
        .child_after
        .expect("the linkset section records the child's rotation after the run");
    let after_root = read_pose(&frame, root_uuid);
    let after_child = read_pose(&frame, child_uuid);
    assert!(
        same_rot(after_root.local_rotation, want_root_after),
        "the root's rotation after the run is {}, the recording's is {}",
        rot_text(after_root.local_rotation),
        rot_text(want_root_after)
    );
    assert!(
        same_rot(after_child.local_rotation, want_child_after),
        "the child's rotation after the run is {}, the recording's is {}",
        rot_text(after_child.local_rotation),
        rot_text(want_child_after)
    );
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(POSITION_WAIT)
        .expect("the frame did not answer")
}

/// The answer the pin's three pose writes give: the void they return with the
/// `ScriptSleep(200)` behind it (`LSLSystemAPI.cs` 1992, 2017 and 2024 at
/// Pin10), which P4.23 (Q275) carries on every path past the null host and,
/// for `llSetRot`, past its null or deleted group. The figure is the
/// production constant because what these runs measure is the write and the
/// branch, not the number; `frame/tests/sleeps_run.rs` anchors the number to
/// `fixtures/script-oracle/sleeps.txt`'s own `moves` section.
fn pose_answer() -> SceneAnswer {
    SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms: crate::sleeps::MOVE_SLEEP_MS,
        shout: None,
    }
}

/// The pin's null-host rule (D181, Q432c) that no recording can carry: a
/// scene call whose part is gone — the owner names no live part, in either
/// owner shape — answers what the pin's null host answers. The position reads
/// give `<0, 0, 0>` (`m_host == null ? Vector3.Zero`, `LSLSystemAPI.cs`
/// 1963 and 1983-1984), the rotation reads identity (1995-1996, 1999-2000),
/// the move and the two rotation writes give nothing, and `llSetRegionPos`
/// gives FALSE (2213),
/// with a live part beside them whose own pose the writes must leave
/// untouched. The harness cannot drive it from a recording: a part derezzed
/// before its script rezzes never runs the script at all.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(POSITION_ROOT_UUID);
    let gone = Uuid::from_u128(POSITION_CHILD_UUID);
    let frame = position_frame(vec![position_part(
        live,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    )]);

    // The position read on a UUID no part carries: the null host's zero.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        "the gone part's position read is not the pin's null host"
    );

    // The rotation read on a local id no live part carries: the identity,
    // through the other owner shape's resolution.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_ROT,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Local(4970),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Rotation(POSITION_IDENTITY)),
        "the gone local id's rotation read is not the pin's null host"
    );

    // The move on the gone part: nothing, and the live part's pose untouched.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                vectors: vec![[9.0, 9.0, 9.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's move is not the pin's null host"
    );
    assert_eq!(
        read_pose(&frame, live).world_position,
        POSITION_ROOT_AT,
        "the gone part's move touched the live part"
    );

    // The region move on the gone part: FALSE, the pin's deleted-group answer.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                vectors: vec![[100.0, 100.0, 25.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the gone part's region move is not the pin's"
    );
}

/// The pin's two further `llSetRegionPos` refusals the recording cannot
/// carry: a position above 4096 m and a NaN component (`LSLSystemAPI.cs`
/// 2217-2220, `position.Z > 4096f || float.IsNaN(position.X) ||
/// float.IsNaN(position.Y) || float.IsNaN(position.Z)`), each answering
/// FALSE with the object left in place. The oracle's five region cases are
/// the pin's own test geometry — all far below the ceiling and finite — so
/// the scene-call channel drives these beside the replay, as it drives the
/// gone part's null-host answers.
///
/// The NaN case rides the z slot on purpose: a NaN in x or y is refused
/// identically with or without its `is_nan` test, because the position then
/// fails the in-region test and the no-region answer returns the same FALSE
/// without a move, while a NaN z otherwise flows on into the position the
/// move writes. The z slot is therefore the one whose guard the pose
/// read-back can tell from a NaN landing; the x and y tests are the pin's
/// own redundancy, carried for parity and untestable by construction.
#[test]
fn the_region_pos_ceiling_and_nan_guards_refuse_and_do_not_move() {
    let live = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        live,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    )]);

    // Above the pin's 4096 m ceiling: FALSE, and the part stays where it is.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                vectors: vec![[100.0, 100.0, 5000.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "a position above the pin's 4096 m ceiling is not refused"
    );
    assert_eq!(
        read_pose(&frame, live).world_position,
        POSITION_ROOT_AT,
        "the refused ceiling move touched the part"
    );

    // A NaN component: FALSE, and the part stays where it is.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                vectors: vec![[100.0, 100.0, f32::NAN]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "a NaN-component region move is not refused"
    );
    assert_eq!(
        read_pose(&frame, live).world_position,
        POSITION_ROOT_AT,
        "the refused NaN move touched the part"
    );
}

/// The attachment root's no-move, a rule no recording can carry: every
/// section of the recording rezzes into an unattached part
/// (docs/found/Q497.md), so the scene-call channel drives the worn root
/// beside the replay, through the writer P2.13c's attach path will drive
/// (Q571a). The pin's `UpdateGroupPosition` (`SceneObjectGroup.cs`
/// 5861-5863) writes the capped vector to the root's `AttachedPos` and not
/// to the group position, and the `AttachedPos` write target is the attach
/// row's (P2.13c): the handler answers the pin's void and writes nothing.
/// The move here sits inside the pin's 3.5 m cap on purpose — a handler
/// that applied it through the group-position change would replace the
/// group's region position with an attach-point offset, and the
/// `world_position` read below is what refuses that write.
#[test]
fn an_attached_root_takes_no_move_until_the_attach_row_lands() {
    let live = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        live,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    )]);
    let local = frame
        .objects
        .local_id_of_uuid(live)
        .expect("the live part has a local id");
    frame.objects.set_attachment(local, 4);
    assert!(
        frame.objects.describe(local).expect("facts").attachment,
        "the part is not marked an attachment"
    );

    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                vectors: vec![[2.0, 0.5, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        pose_answer(),
        "the worn root's move is not the pin's void with its sleep"
    );
    let pose = read_pose(&frame, live);
    assert_eq!(
        pose.world_position, POSITION_ROOT_AT,
        "the worn root's move wrote the group position"
    );
    assert_eq!(
        pose.attached_pos, [0.0; 3],
        "the worn root's move wrote the attach point"
    );
    assert!(pose.attachment, "the no-move lifted the attachment fact");
}

/// The pin's `llSetRegionPos` refuses an attachment with FALSE and no move —
/// the `group.IsAttachment` half of 2215, the line whose `UsesPhysics` half
/// the physical section replays — so a root marked an attachment answers
/// Int(0) to an in-region move that every later guard passes, and its pose,
/// the attachment fact included, is untouched. This is the mutation guard on
/// the handler's `|| pose.attachment` term: the two `llSetPos` attachment
/// tests drive the move call, the ceiling/NaN and crossing tests drive a
/// plain root, and the recording cannot carry the case — the harness would
/// have to mark the attach before the script runs, a `Position.cs` change and
/// a re-verify — so the scene-call channel drives it beside the replay, as it
/// drives the refusals the recording cannot carry.
#[test]
fn an_attached_root_takes_no_region_move() {
    let live = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        live,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    )]);
    let local = frame
        .objects
        .local_id_of_uuid(live)
        .expect("the live part has a local id");
    frame.objects.set_attachment(local, 4);
    assert!(
        frame.objects.describe(local).expect("facts").attachment,
        "the part is not marked an attachment"
    );

    // The recording's own in-region case geometry — `set_region_in`'s
    // `<100, 100, 25>` against a root at (128, 128, 30): inside the region,
    // above the flat 20 m ground, on the cover parcel, the one move the
    // recording shows TRUE for — which the attachment refusal must answer
    // FALSE to, so dropping the term fails here on the answer alone.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                vectors: vec![[100.0, 100.0, 25.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the attachment's region move is not the pin's FALSE"
    );
    let pose = read_pose(&frame, live);
    assert_eq!(
        pose.world_position, POSITION_ROOT_AT,
        "the refused region move moved the attachment"
    );
    assert!(
        pose.attachment,
        "the refused region move lifted the attachment fact"
    );
}

/// The child of an attachment still takes its move: the pin routes a child
/// through `UpdateOffSet` whatever the group is (`LSLSystemAPI.cs`
/// 7594-7597), capped to 54 m on an attachment, and the handler's offset
/// write is that call's target. This is the mutation guard on the root's
/// no-move above — a handler that refused every move of an attachment,
/// root or child, fails here — and its second drive pins the attachment's
/// own 54 m cap on the same zero anchor the plain child's test below names.
#[test]
fn a_child_of_an_attachment_still_takes_its_offset_move() {
    let root_uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let child_uuid = Uuid::from_u128(POSITION_CHILD_UUID);
    let mut root = position_part(
        root_uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    );
    root.link_num = 1;
    let mut child = position_part(
        child_uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        POSITION_CHILD_OFFSET,
        0,
        None,
    );
    child.link_num = 2;
    let frame = position_frame(vec![root, child]);
    let root_local = frame
        .objects
        .local_id_of_uuid(root_uuid)
        .expect("the root has a local id");
    frame.objects.set_attachment(root_local, 4);
    assert!(
        read_pose(&frame, child_uuid).attachment,
        "the child does not read its group's attachment fact"
    );

    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child_uuid),
            item: None,
            args: SceneArgs {
                vectors: vec![[2.0, 0.0, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        pose_answer(),
        "the attached child's move is not the pin's void with its sleep"
    );
    let child_pose = read_pose(&frame, child_uuid);
    assert_eq!(
        child_pose.local_position,
        [2.0, 0.0, 0.0],
        "the attached child's move did not write its offset"
    );
    assert_eq!(
        child_pose.world_position,
        [
            POSITION_ROOT_AT[0] + 2.0,
            POSITION_ROOT_AT[1],
            POSITION_ROOT_AT[2]
        ],
        "the attached child's move did not turn through the root's frame"
    );
    assert_eq!(
        read_pose(&frame, root_uuid).world_position,
        POSITION_ROOT_AT,
        "the attached child's move touched the root"
    );

    // The attachment's own cap on the same zero anchor: over the 54 m the
    // pin allows a child of an attachment (`LSLSystemAPI.cs` 7590), the
    // offset stops at 54 — 512 in, the factor 54/512 exact in binary
    // (27/256), 54 out. A handler that carried the plain child's 256 here
    // would land [256, 0, 0] and fail.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child_uuid),
            item: None,
            args: SceneArgs {
                vectors: vec![[512.0, 0.0, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        pose_answer(),
        "the attached child's capped move is not the pin's void with its sleep"
    );
    assert_eq!(
        read_pose(&frame, child_uuid).local_position,
        [54.0, 0.0, 0.0],
        "the attached child's over-cap move did not stop at the pin's 54 m"
    );
}

/// The child's cap measures the offset against the pin's zero anchor:
/// `SetPrimLocalPos` anchors a child's cap at `Vector3.Zero`
/// (`LSLSystemAPI.cs` 7589 — the `AbsolutePosition` anchor belongs to the
/// unattached root alone) and the capped vector is the offset
/// `UpdateOffSet` (7597) stores, so the cap is the offset's length — the
/// child's distance from the root — and not a region-space distance from
/// the root's position. The recording cannot carry an over-cap child case
/// (its `llSetPos` cases stay under the limit under either anchor), so the
/// scene-call channel drives one beside the replay: the child asked for
/// <512, 0, 0> — length 512, the factor 256/512 the one exact half —
/// comes back with the offset [256, 0, 0] exactly. The value a
/// root-position anchor would write for the same input is nothing like
/// it: that form caps the 405.9 m vector from the root at (128, 128, 30)
/// to 256 m of region distance and stores the near (370, 47, 11) region
/// point as the offset, landing the child some 373 m from its root.
#[test]
fn the_child_cap_stops_the_offset_at_the_pins_zero_anchor() {
    let root_uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let child_uuid = Uuid::from_u128(POSITION_CHILD_UUID);
    let mut root = position_part(
        root_uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    );
    root.link_num = 1;
    let mut child = position_part(
        child_uuid,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        POSITION_CHILD_OFFSET,
        0,
        None,
    );
    child.link_num = 2;
    let frame = position_frame(vec![root, child]);

    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child_uuid),
            item: None,
            args: SceneArgs {
                vectors: vec![[512.0, 0.0, 0.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        pose_answer(),
        "the child's capped move is not the pin's void with its sleep"
    );
    let pose = read_pose(&frame, child_uuid);
    assert_eq!(
        pose.local_position,
        [256.0, 0.0, 0.0],
        "the child's offset is not the pin's capped vector"
    );
    assert_eq!(
        pose.world_position,
        [
            POSITION_ROOT_AT[0] + 256.0,
            POSITION_ROOT_AT[1],
            POSITION_ROOT_AT[2]
        ],
        "the child's world position is not the capped offset through the root's frame"
    );
}

/// The parcel-crossing rez refusal the recording cannot carry: every replay
/// frame is built over the one cover parcel and the recording's region cases
/// all stay on it, so `here.id != there.id` (`LSLSystemAPI.cs` 2232) is never
/// true in any test until this one. The scene-call channel drives the pin's
/// check (2230-2234) on a two-parcel frame — the west and east halves, both
/// carrying only the primitive-entry flag (1 << 27), which is what lets any
/// agent through the entry gate across the border; what separates the two
/// drives is the rez check alone: the estate owner matches the parcel's owner,
/// a stranger matches nothing (`CREATE_OBJECTS` is 1 << 6, not carried, and
/// the estate land's group is nil). The owner's root crossing west to east
/// lands the move and answers TRUE; the stranger's root crossing the same
/// line is refused FALSE with its world position untouched. Deleting the
/// whole refusal or inverting the parcel comparison turns this test red —
/// the stranger's crossing would land `Int(1)` — and refusing every crossing
/// turns it red on the owner's drive.
#[test]
fn the_parcel_crossing_rez_check_refuses_a_stranger_and_allows_the_owner() {
    let owner = Uuid::from_u128(0x4970_00A1);
    let stranger = Uuid::from_u128(0x4970_00A2);
    let owned_uuid = Uuid::from_u128(POSITION_ROOT_UUID);
    let foreign_uuid = Uuid::from_u128(POSITION_CHILD_UUID);
    let map = Heightmap::from_cells(256, 256, vec![POSITION_GROUND; 256 * 256]);
    let parcels = crate::parcels::ParcelMap::test_east_west(owner, 1 << 27);
    let mut owned = position_part(
        owned_uuid,
        [100.0, 128.0, 30.0],
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    );
    owned.owner_id = owner;
    let mut foreign = position_part(
        foreign_uuid,
        [60.0, 128.0, 30.0],
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    );
    foreign.owner_id = stranger;
    let frame = TerrainFrame::with_object_settings(
        Some(map),
        Some(parcels),
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![owned],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![foreign],
            },
        ]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();

    // The owner's crossing: the entry gate passes on the flag, the parcel
    // halves differ, and the rez check grants — the move lands and the
    // landing tolerance answers TRUE.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(owned_uuid),
            item: None,
            args: SceneArgs {
                vectors: vec![[150.0, 128.0, 25.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the owner's parcel crossing was not allowed"
    );
    assert_eq!(
        read_pose(&frame, owned_uuid).world_position,
        [150.0, 128.0, 25.0],
        "the owner's parcel crossing did not land the move"
    );

    // The stranger's crossing of the same line: the entry gate passes on the
    // flag, the parcel halves differ, and the rez check refuses — FALSE and
    // the root stays where it is.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_REGION_POS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(foreign_uuid),
            item: None,
            args: SceneArgs {
                vectors: vec![[150.0, 128.0, 25.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the stranger's parcel crossing was not refused"
    );
    assert_eq!(
        read_pose(&frame, foreign_uuid).world_position,
        [60.0, 128.0, 30.0],
        "the refused crossing moved the stranger's root"
    );
}

/// The root's `llSetLocalRot` stores the written `NormalizedRot` output — the
/// pin's own root read of the identical write. `llSetLocalRot` runs
/// `m_host.UpdateRotation(NormalizedRot(rot))` (2023), and on the root
/// `m_host` is the root part: the very call `UpdateGroupRotationR` makes for
/// `llSetRot` (`SceneObjectGroup.cs` 5973-5976), so the two handlers make the
/// identical write and store the identical value (docs/found/Q497.md). The
/// recording's `root-rot after` for `llSetRot(<0, 0, 2, 2>)` fixes that
/// write's bits: `0 0 0.70710677 0.70710677`, `0x3F3504F3` in z and w. The
/// input is the recording's own case-15 rotation, and it is the one that
/// tells the two normalise forms apart at the root — the setter's second
/// normalise pass, the form `pin_normalize` and the child branch carry,
/// rounds the same vector one ulp up to `0x3F3504F4` (the second assertion
/// below pins that the difference is still there) — so a root branch that
/// re-normalises fails here where every recorded case passes. The recording
/// cannot carry the case itself: case 14's read is the engine's
/// five-fractional-digit `(string)` cast, which cannot tell the two forms
/// apart, and case 15's `llSetRot` overwrites the root before the bit-exact
/// after-read — so the scene-call channel drives it beside the replay, as it
/// drives the gone part and the refusals.
#[test]
fn the_root_local_rot_stores_the_written_normalised_rotation() {
    let root = Uuid::from_u128(POSITION_ROOT_UUID);
    let frame = position_frame(vec![position_part(
        root,
        POSITION_ROOT_AT,
        POSITION_IDENTITY,
        [0.0; 3],
        0,
        None,
    )]);

    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_LOCAL_ROT,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(root),
            item: None,
            args: SceneArgs {
                rotations: vec![[0.0, 0.0, 2.0, 2.0]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        pose_answer(),
        "the root's llSetLocalRot is not the pin's void answer with its sleep"
    );

    // The recording's root read of the identical llSetRot write: z and w at
    // 0x3F3504F3, one ulp below the second normalise pass.
    let written = [
        0.0f32,
        0.0,
        f32::from_bits(0x3F35_04F3),
        f32::from_bits(0x3F35_04F3),
    ];
    let stored = read_pose(&frame, root).local_rotation;
    assert!(
        same_rot(stored, written),
        "the root's llSetLocalRot stored {}, the recording's root read of the \
         identical write is (0, 0, 0.70710677, 0.70710677)",
        rot_text(stored)
    );

    // The compare above kills a re-normalising revert only while the two
    // forms really differ at this input: assert the difference is still
    // there, so a later arithmetic change that collapses the forms cannot
    // turn the test into one that cannot fail.
    assert!(
        !same_rot(pin_normalize(normalized_rot([0.0, 0.0, 2.0, 2.0])), written),
        "the second normalise pass no longer differs from the written output \
         at <0, 0, 2, 2>; the compare above stops killing the revert"
    );
}

/// One rotation as the recording's R text names it, for a failure message.
fn rot_text(rot: [f32; 4]) -> String {
    format!("({}, {}, {}, {})", rot[0], rot[1], rot[2], rot[3])
}

/// Bit equality of two rotations, every NaN equal to every NaN: the
/// recording's text cannot tell one NaN from another.
fn same_rot(got: [f32; 4], want: [f32; 4]) -> bool {
    got.into_iter().zip(want).all(|(g, w)| same_float(g, w))
}

fn same_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

/// The four values of one `root-rot` or `child-rot` line. The tool writes them
/// with its `F` — the harness's .NET round-trip text, as scale.txt's
/// root-scale lines carry — and every one of those texts parses back to the
/// exact float it names: .NET's `R` format is round-trippable and Rust's
/// parser is correctly rounded.
fn rot_quad<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut rot = [0f32; 4];
    for (index, slot) in rot.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    rot
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn position_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
