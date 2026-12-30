// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q480d's four part-camera write bindings against the pin: `llSetCameraEyeOffset`,
//! `llSetCameraAtOffset`, `llSetLinkCamera` and `llForceMouselook`.
//! `fixtures/script-oracle/part-camera.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin at Pin10
//! 7dbaf74dd6, replayed here on the Ferroan frame through the region-start
//! path — the entry the production region start runs and the entry the
//! bridge's part owner serves (D39: the frame owns the scene state, and the
//! script thread blocks for the answer while this frame thread answers its own
//! request loop).
//!
//! The seven sections are the host forms on the root and on a child, the two
//! link-constant sections (the root host and the first child as host, over a
//! three-prim group), `set-reach` — the same three prims with the same script in
//! the root and the two set-shaped constants the other way round, LINK_SET
//! last, the one arrangement in which its reach on a child survives to the
//! read — the non-finite offsets — a NaN, a positive infinity and a negative
//! infinity, one in each of three fields the after-lines carry, the third
//! reached through the link form because the two direct setters write only the
//! part the script rezzed into — and the `changed` section whose script carries
//! a `changed()` handler and an `llSetScale` control.
//!
//! No said line of the first five sections carries a value, because no LSL
//! function reads the three fields back: the pin's only readers are the sit
//! response (`ScenePresence.cs` 3530-3533, 3556-3558) and the part's own
//! columns (`PGSQLSimulationData.cs` 1901-1912). Every value the recording
//! carries is therefore a scene-side line the harness reads off the parts the
//! scene holds after the run, and every value this test compares is read off
//! the stored part through the frame (`TerrainFrame::part_camera_state`), the
//! two ends of the same three fields. A write that landed on the wrong part,
//! on the wrong field, or nowhere at all fails one of those lines; so does a
//! link filter that selected a different part, which is what the three
//! selector-shaped sections are for. `LINK_ALL_OTHERS` and `LINK_ALL_CHILDREN`
//! answer differently on the same group once the host is a child; in
//! `selectors`, where `LINK_SET` writes first and `LINK_ALL_CHILDREN` after it,
//! the two constants differ in the one part only the set takes, the root; and
//! because that order leaves `LINK_SET`'s value on the two children
//! overwritten before the read, `set-reach` runs the same two the other way
//! round so the pair `LINK_SET` writes last is on all three after-lines — a
//! filter that answered the root alone, or the children alone, or part of the
//! group, leaves one of them at a pair no other case wrote.
//!
//! The `changed` section is the row's absence proof with its control. The
//! pin's three camera setters and `SetForceMouselook` (`SceneObjectPart.cs`
//! 5504-5517) assign the field and nothing else, so they raise no
//! `TriggerScriptChangedEvent` (4751-4756) and the script's handler hears
//! nothing from them; the control `llSetScale` does raise one (1273,
//! `Changed.SCALE` = 8), so the recording carries the start's own mask (1024,
//! `CHANGED_REGION_START`) and the control's and no camera write's. Without
//! the control the section would prove only that this frame delivers no
//! changed events, which `changed_replay.rs` already rules out.
//!
//! The two absences the row names are proved here and not only in the
//! recording, and the two readers the write has to reach are proved beside
//! them, because a packet, a saved column and a sit response are none of them
//! a said line and no recording can carry one. Five tests past the seven
//! sections drive them: three over the same four writes the bridge sends, the
//! fourth over an owner the scene resolves no part for, and the fifth over a
//! range of the flag no section of the recording writes:
//!
//! - `a_part_camera_write_offers_the_viewer_nothing` is the packet absence. A
//!   viewer is logged in, the arrival pass is drained, a colour write of the
//!   shape `colour_replay.rs` pins must offer a full update naming the part it
//!   addressed over that same feed, and then each of the four writes must answer
//!   the pin's void and leave the feed with nothing at all — the pin's colour
//!   body calling `SendFullUpdateToAllClients` unconditionally at
//!   `LSLSystemAPI.cs` 7262 while none of the four camera bodies does. The
//!   part's stored fields are read back after the four, so the absence is a
//!   setter that stores quietly and not one that stored nothing, and the control
//!   is what keeps the four from passing on a feed that never carried an offer.
//! - `a_part_camera_write_rides_the_groups_next_backup` is the save. The pin
//!   stores a group only when `HasGroupChanged` (`SceneObjectGroup.cs` 3291)
//!   and `isTimeToPersist` answers false without it (293-298), and none of the
//!   four setters sets it, so a camera write causes no save of its own; what it
//!   leaves behind is the field, and the writer reads the part's current values
//!   when the group is next stored (`PGSQLSimulationData.cs` 1901-1912). The
//!   test asserts the frame holds nothing to save as built, writes the four and
//!   asserts the backup still holds nothing — the half an arm that marked the
//!   group would fail — then dirties the group with an unrelated description
//!   edit and asserts the collected backup carries the written values on the
//!   stored part together with that edit, which is what says the backup is of
//!   the part as it stands and not of a queued delta.
//! - `a_part_camera_write_reaches_the_next_viewer_who_sits` is the seat.
//!   `ScenePresence.cs` 3530-3533 reads the three fields off the seated part,
//!   3541-3544 falls back to the linkset root's two offsets when the part's own
//!   are both zero, and 3556-3558 sends them; `sit_response_values`
//!   (`sit.rs` 226-269) is that composition and the frame's sit path calls it
//!   (`frame.rs` 14513). The test writes the four onto the root and runs the
//!   composition over the stored part twice: once seating the root, whose
//!   `parent_id` is zero so the rotation and offset arms do not run and the
//!   written values come through verbatim — not an expectation computed the way
//!   the code under test computes it — and once seating a child the script never
//!   wrote, whose two offsets are both zero, which is the 3541-3544 arm taking
//!   the root's written values.
//! - `a_gone_host_answers_the_way_each_of_the_four_bodies_does` is the null
//!   host, which is not one answer over the four: the three host forms
//!   dereference `m_host` with no check (`LSLSystemAPI.cs` 3629, 3634 and 3693)
//!   and so answer `Failed` as the pin's body throws, while `llSetLinkCamera`
//!   reaches `GetLinkParts`, whose first statement is `m_host?.ParentGroup` with
//!   a null break (7052-7053) and so answers Void. No section of the recording
//!   rezzes into a part the scene let go, so nothing else holds that asymmetry.
//! - `the_mouselook_flag_stores_every_non_zero_integer` is a range the
//!   recording cannot carry and the handler's doc claims: `llForceMouselook`'s
//!   body is `mouselook != 0` (`LSLSystemAPI.cs` 3693), so both ends of `i32`
//!   and the negatives either side of zero store true and zero alone stores
//!   false. No section writes anything but `1` and `0`, because no LSL function
//!   reads the flag back and a section could carry the value only through the
//!   same scene-side readback; this test drives the range over the bridge
//!   instead and alternates true and false three times, so a one-way write, a
//!   `> 0` or `== 1` test and a low-bit coercion each fail.

use super::*;
use crate::terse::{ViewerFeed, ViewerUpdate};
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The longest the replay waits for one direct scene call's answer. The frame
/// answers on its own thread (D39) and the box runs many lanes at once, so the
/// wait is the same 30 s `colour_replay.rs` and `lookat_replay.rs` give theirs.
const PART_CAMERA_WAIT: Duration = Duration::from_secs(30);

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PART_CAMERA_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The recorded part and item ids of the replay, Q480d's block's own.
const HOST_ROOT_UUID: u128 = 0x480d_0001;
const HOST_CHILD_UUID: u128 = 0x480d_0002;
const HOST_ROOT_ITEM: u128 = 0x480d_0003;
const HOST_CHILD_ITEM: u128 = 0x480d_0004;
const SEL_ROOT_UUID: u128 = 0x480d_0011;
const SEL_CHILD_UUID: u128 = 0x480d_0012;
const SEL_GRANDCHILD_UUID: u128 = 0x480d_0013;
const SEL_ROOT_ITEM: u128 = 0x480d_0014;
const SEL_CHILD_ITEM: u128 = 0x480d_0015;
const SEL_SET_REACH_ROOT_UUID: u128 = 0x480d_0016;
const SEL_SET_REACH_CHILD_UUID: u128 = 0x480d_0017;
const SEL_SET_REACH_GRANDCHILD_UUID: u128 = 0x480d_0018;
const SEL_SET_REACH_ITEM: u128 = 0x480d_0019;
const NONFINITE_ROOT_UUID: u128 = 0x480d_0021;
const NONFINITE_CHILD_UUID: u128 = 0x480d_0022;
const NONFINITE_ROOT_ITEM: u128 = 0x480d_0023;
const CHANGED_UUID: u128 = 0x480d_0031;
const CHANGED_ITEM: u128 = 0x480d_0032;

/// One scene-side line's field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Eye,
    At,
    Mouselook,
}

/// One scene-side line: the `what` name the harness wrote, the field, and the
/// value it carries.
#[derive(Clone, Debug, PartialEq)]
struct SceneLine {
    what: String,
    field: Field,
    vector: [f32; 3],
    flag: bool,
}

/// One recorded section: its name, the script it ran, its said lines in the
/// pin's order, and its scene-side lines in the order the harness wrote them.
struct PartCameraSection {
    name: String,
    script: &'static str,
    says: Vec<Vec<u8>>,
    lines: Vec<SceneLine>,
}

impl PartCameraSection {
    /// The section's scene-side line for one part and field, by its `what`
    /// name with the before/after suffix.
    fn line(&self, what: &str, field: Field) -> Option<&SceneLine> {
        self.lines
            .iter()
            .find(|line| line.what == what && line.field == field)
    }
}

/// The recording: every tie checked — the digest over the recording, the pin,
/// the engine, each section's script hash against the script this file
/// replays, and the shape: seven sections in the tool's order, every said line
/// on channel 0, and every scene-side line's three words.
fn part_camera_recording() -> Vec<PartCameraSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/part-camera.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/part-camera.sha256");
    assert_eq!(
        part_camera_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let host = include_str!("../../../../../fixtures/script-oracle/part-camera.lsl");
    let selectors = include_str!("../../../../../fixtures/script-oracle/part-camera-selectors.lsl");
    let selectors_child =
        include_str!("../../../../../fixtures/script-oracle/part-camera-selectors-child.lsl");
    let set_reach = include_str!("../../../../../fixtures/script-oracle/part-camera-set-reach.lsl");
    let non_finite =
        include_str!("../../../../../fixtures/script-oracle/part-camera-non-finite.lsl");
    let changed = include_str!("../../../../../fixtures/script-oracle/part-camera-changed.lsl");

    let mut sections: Vec<PartCameraSection> = Vec::new();
    let mut current: Option<PartCameraSection> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(PART_CAMERA_PIN),
                    "part-camera.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
                assert!(current.is_none(), "a pin line came after a section");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"))
                    .to_string();
                assert!(words.next().is_none(), "a section line has extra words");
                // A recording holds no explicit section terminator, so the next
                // `section` line is what closes the one before it.
                if let Some(closed) = current.take() {
                    sections.push(closed);
                }
                let script = match name.as_str() {
                    "host" | "child" => host,
                    "selectors" => selectors,
                    "selectors-child-host" => selectors_child,
                    "set-reach" => set_reach,
                    "non-finite" => non_finite,
                    "changed" => changed,
                    other => panic!("part-camera.txt holds an unknown section {other}"),
                };
                current = Some(PartCameraSection {
                    name,
                    script,
                    says: Vec::new(),
                    lines: Vec::new(),
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "part-camera.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let section = current
                    .as_mut()
                    .expect("a script line came before a section");
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash,
                    part_camera_sha256(section.script.as_bytes()),
                    "part-camera.txt's {} section is not the recording of {}",
                    section.name,
                    section.script_path_hint()
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = part_camera_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current
                    .as_mut()
                    .expect("a said line came before a section")
                    .says
                    .push(bytes);
            }
            Some("queue") => {
                panic!(
                    "part-camera.txt carries a queue line, which its set's header says it does not: {line}"
                );
            }
            // A scene-side line: `<what> eye <x> <y> <z>`,
            // `<what> at <x> <y> <z>` or `<what> mouselook <flag>`. The match
            // has already taken the line's first word, so `what` is the value
            // it bound and not another `next()` — asking for one here reads the
            // field as the `what` and the first component as the field.
            Some(what) => {
                let field = match words
                    .next()
                    .unwrap_or_else(|| panic!("a scene line has no field"))
                {
                    "eye" => Field::Eye,
                    "at" => Field::At,
                    "mouselook" => Field::Mouselook,
                    other => panic!("unknown field {other} in part-camera.txt: {line}"),
                };
                let (vector, flag) = match field {
                    Field::Mouselook => {
                        let word = words
                            .next()
                            .unwrap_or_else(|| panic!("a mouselook line has no flag"));
                        let flag = match word {
                            "true" => true,
                            "false" => false,
                            other => panic!("a mouselook line's flag is {other}"),
                        };
                        ([0f32; 3], flag)
                    }
                    _ => {
                        let mut vector = [0f32; 3];
                        for slot in vector.iter_mut() {
                            let word = words
                                .next()
                                .unwrap_or_else(|| panic!("a vector line has no component"));
                            *slot = part_camera_float(word);
                        }
                        (vector, false)
                    }
                };
                assert!(
                    words.next().is_none(),
                    "a scene line has extra words: {line}"
                );
                current
                    .as_mut()
                    .expect("a scene line came before a section")
                    .lines
                    .push(SceneLine {
                        what: what.to_string(),
                        field,
                        vector,
                        flag,
                    });
            }
            None => panic!("part-camera.txt holds a blank line"),
        }
    }
    let last = current.expect("part-camera.txt closed without a section");
    sections.push(last);
    assert_eq!(
        sections.len(),
        7,
        "part-camera.txt holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "host",
            "child",
            "selectors",
            "selectors-child-host",
            "set-reach",
            "non-finite",
            "changed"
        ],
        "part-camera.txt's sections are not the seven the set names, in the tool's order"
    );
    sections
}

impl PartCameraSection {
    /// The fixture this section's script came from, for a failure message.
    fn script_path_hint(&self) -> &'static str {
        match self.name.as_str() {
            "host" | "child" => "part-camera.lsl",
            "selectors" => "part-camera-selectors.lsl",
            "selectors-child-host" => "part-camera-selectors-child.lsl",
            "set-reach" => "part-camera-set-reach.lsl",
            "non-finite" => "part-camera-non-finite.lsl",
            _ => "part-camera-changed.lsl",
        }
    }
}

/// One stored part for the replay: a blank part with the given uuid and link
/// number, holding one running LSL item when it names one.
fn part_camera_part(uuid: Uuid, link_num: i32, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = link_num;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts.
fn part_camera_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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

/// Every note the sink has already handed over: a synchronous drive leaves its
/// notes in the channel before its reply, so a drain after one is complete.
fn drain_ready_notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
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

/// The replay's read of one part's three camera fields, through the frame: the
/// stored scene's own read, on the frame thread, after the run's writes landed.
fn read_camera(frame: &TerrainFrame, uuid: Uuid) -> crate::stored_scene::PartCameraState {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .part_camera_state(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
}

/// One section driven through the region start: the frame is built from the
/// parts the recording's scene lines name, the script runs, and every said
/// line and every scene-side line is compared against the recording.
///
/// `host` is the index into `parts` of the part the script is rezzed into, and
/// `item` its item id; `uuids` names the parts in the order the recording's
/// `what` names read them (root, child, grandchild).
fn run_section(
    section: &PartCameraSection,
    uuids: &[Uuid],
    host: usize,
    item: u128,
) -> TerrainFrame {
    let parts: Vec<ObjectPart> = uuids
        .iter()
        .enumerate()
        .map(|(index, &uuid)| {
            part_camera_part(
                uuid,
                i32::try_from(index + 1).expect("a link number fits an i32"),
                (index == host).then_some(item),
            )
        })
        .collect();
    let frame = part_camera_frame(parts);

    // Every before-line: the fixture starts where the oracle's scene started.
    for line in &section.lines {
        if !line.what.ends_with("-before") {
            continue;
        }
        let name = line.what.strip_suffix("-before").expect("a before suffix");
        let uuid = uuid_for(&section.name, uuids, name);
        let state = read_camera(&frame, uuid);
        compare_line(line, &state, "before the run");
    }

    let host_uuid = uuids[host];
    let region_item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: host_uuid,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            region_item,
            section.script.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The first drive's own readout is bound and not asserted here: the eight
    // slices of work the drive budgets (Q630a) can leave it parked, so
    // `ran_state_entry` is false for a run that did happen. The run is judged
    // on the whole say stream below, which every drive hands to the sink.
    let ran_state_entry = match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry, ..
        } => ran_state_entry,
        other => panic!("the {} section did not start: {other:?}", section.name),
    };

    let thread = frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread");
    let mut all = drain_ready_notes(&rx);
    let report = thread.set_region_clock(None).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    all.extend(drain_ready_notes(&rx));

    assert!(
        ran_state_entry || !all.is_empty(),
        "the {} section's state_entry did not run: the first drive left it unrun and the run said nothing",
        section.name
    );
    assert_eq!(
        all.len(),
        section.says.len(),
        "the {} section said {} lines, the pin recorded {}",
        section.name,
        all.len(),
        section.says.len()
    );
    for (index, (say, want)) in all.iter().zip(&section.says).enumerate() {
        assert_eq!(say.channel, 0, "said line {index} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "the {} section's said line {index}: Ferroan says {:?}, the pin recorded {:?}",
            section.name,
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }

    // Every after-line: the stored part holds what the pin's part held.
    for line in &section.lines {
        if !line.what.ends_with("-after") {
            continue;
        }
        let name = line.what.strip_suffix("-after").expect("an after suffix");
        let uuid = uuid_for(&section.name, uuids, name);
        let state = read_camera(&frame, uuid);
        compare_line(line, &state, "after the run");
    }
    frame
}

/// The uuid a `what` name resolves to, by the position the recording's own
/// names give it: root, child, grandchild.
fn uuid_for(section: &str, uuids: &[Uuid], name: &str) -> Uuid {
    let index = match name {
        "root" => 0,
        "child" => 1,
        "grandchild" => 2,
        other => panic!(
            "the {section} section reads a part named {other}, which the replay's group does not hold"
        ),
    };
    uuids.get(index).copied().unwrap_or_else(|| {
        panic!("the {section} section reads {name}, which its group does not hold")
    })
}

/// One scene-side line against the stored part's state.
fn compare_line(line: &SceneLine, state: &crate::stored_scene::PartCameraState, when: &str) {
    match line.field {
        Field::Eye => assert!(
            same_vector(state.camera_eye, line.vector),
            "the recording's {} eye {when} is {}, the stored part holds {}",
            line.what,
            vector_text(line.vector),
            vector_text(state.camera_eye)
        ),
        Field::At => assert!(
            same_vector(state.camera_at, line.vector),
            "the recording's {} at {when} is {}, the stored part holds {}",
            line.what,
            vector_text(line.vector),
            vector_text(state.camera_at)
        ),
        Field::Mouselook => assert_eq!(
            state.force_mouselook, line.flag,
            "the recording's {} mouselook {when} is {}, the stored part holds {}",
            line.what, line.flag, state.force_mouselook
        ),
    }
}

/// Bit equality of two vectors, every NaN equal to every NaN: the recording's
/// text cannot tell one NaN from another.
fn same_vector(got: [f32; 3], want: [f32; 3]) -> bool {
    got.into_iter().zip(want).all(|(g, w)| same_float(g, w))
}

fn same_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

/// A vector as the recording's `V` text names it, for a failure message.
fn vector_text(vector: [f32; 3]) -> String {
    format!(
        "{} {} {}",
        part_camera_float_text(vector[0]),
        part_camera_float_text(vector[1]),
        part_camera_float_text(vector[2])
    )
}

/// .NET's `float.ToString("R")` spelling of one component, the text the
/// harness's `V` writes: `NaN`, `Infinity`, `-Infinity`, or the shortest
/// round-trip decimal.
fn part_camera_float_text(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        }
    } else {
        format!("{value}")
    }
}

/// One component of the recording's `V` text: the same four spellings the
/// harness writes, read back as the float they name.
fn part_camera_float(word: &str) -> f32 {
    match word {
        "NaN" => f32::NAN,
        "Infinity" => f32::INFINITY,
        "-Infinity" => f32::NEG_INFINITY,
        other => other.parse().unwrap_or_else(|error| {
            panic!("a scene line's component is not a number: {other}: {error}")
        }),
    }
}

fn part_camera_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn part_camera_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The seven sections ───────────────────────────────────────────────────────

/// The host forms on the root: the three writes land on the root's own three
/// fields and leave the child's alone.
#[test]
fn the_host_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "host")
        .expect("part-camera.txt holds no host section");
    let root = Uuid::from_u128(HOST_ROOT_UUID);
    let child = Uuid::from_u128(HOST_CHILD_UUID);
    run_section(section, &[root, child], 0, HOST_ROOT_ITEM);
    // The child's three fields are the ones the host form must not touch, and
    // the recording says so: a write that followed the group's root would
    // leave this section's child line at the root's value.
    let after = section
        .line("child-after", Field::Mouselook)
        .expect("the host section records the child's mouselook after the run");
    assert!(
        !after.flag,
        "the child's mouselook is set, but the host form writes m_host only"
    );
}

/// The same script on a child host: the three writes follow `m_host`, so the
/// child's three fields carry them and the root's stay at the defaults.
#[test]
fn the_child_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "child")
        .expect("part-camera.txt holds no child section");
    let root = Uuid::from_u128(HOST_ROOT_UUID);
    let child = Uuid::from_u128(HOST_CHILD_UUID);
    run_section(section, &[root, child], 1, HOST_CHILD_ITEM);
    let after = section
        .line("root-after", Field::Eye)
        .expect("the child section records the root's eye after the run");
    assert!(
        same_vector(after.vector, [0.0, 0.0, 0.0]),
        "the root's eye is {}, but the host form writes m_host and the host was the child",
        vector_text(after.vector)
    );
}

/// The two set-shaped link constants and the two numbers that select nothing,
/// on a three-prim group with the script in the root.
#[test]
fn the_selectors_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "selectors")
        .expect("part-camera.txt holds no selectors section");
    let root = Uuid::from_u128(SEL_ROOT_UUID);
    let child = Uuid::from_u128(SEL_CHILD_UUID);
    let grandchild = Uuid::from_u128(SEL_GRANDCHILD_UUID);
    run_section(section, &[root, child, grandchild], 0, SEL_ROOT_ITEM);
    // LINK_SET is the one constant that reaches the root here: LINK_ALL_CHILDREN
    // leaves it, and the two numbers past the selection leave all three.
    let root_after = section
        .line("root-after", Field::Eye)
        .expect("the selectors section records the root's eye after the run");
    let child_after = section
        .line("child-after", Field::Eye)
        .expect("the selectors section records the child's eye after the run");
    assert!(
        !same_vector(root_after.vector, child_after.vector),
        "the root and the child hold the same eye {}, so the section cannot tell LINK_SET from LINK_ALL_CHILDREN",
        vector_text(root_after.vector)
    );
}

/// `LINK_THIS`, `LINK_ALL_OTHERS`, `LINK_ROOT` and a positive link number on
/// the same three-prim group with the script in the first child — the host
/// whose own number `LINK_ALL_OTHERS` must skip.
#[test]
fn the_selectors_child_host_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "selectors-child-host")
        .expect("part-camera.txt holds no selectors-child-host section");
    let root = Uuid::from_u128(SEL_ROOT_UUID);
    let child = Uuid::from_u128(SEL_CHILD_UUID);
    let grandchild = Uuid::from_u128(SEL_GRANDCHILD_UUID);
    run_section(section, &[root, child, grandchild], 1, SEL_CHILD_ITEM);
    // The host keeps `LINK_THIS`'s value while `LINK_ALL_OTHERS` gave the other
    // two theirs and the two root-targeted cases overwrote the root's: three
    // different values on three parts, so a filter that took the host, or that
    // skipped the second child, fails one of them.
    let root_after = section
        .line("root-after", Field::At)
        .expect("the section records the root's at after the run");
    let child_after = section
        .line("child-after", Field::At)
        .expect("the section records the child's at after the run");
    let grandchild_after = section
        .line("grandchild-after", Field::At)
        .expect("the section records the grandchild's at after the run");
    assert!(
        !same_vector(root_after.vector, child_after.vector)
            && !same_vector(child_after.vector, grandchild_after.vector)
            && !same_vector(root_after.vector, grandchild_after.vector),
        "the three parts hold {}, {}, {} — the section cannot tell the four constants apart",
        vector_text(root_after.vector),
        vector_text(child_after.vector),
        vector_text(grandchild_after.vector)
    );
}

/// `LINK_SET` last over the same three prims and the same root host: the pair
/// it writes is the last thing on every part, so the children's after-lines
/// carry it. That is the one arrangement in which `LINK_SET`'s reach on a child
/// is in the recording at all — `selectors` runs `LINK_SET` first so that
/// `LINK_ALL_CHILDREN`'s own reach stays visible in the root's after-line, and
/// the constant that writes last is the one whose reach on every part the
/// after-lines show, so no order carries both proofs and the set needs the two
/// sections. A filter that answered the root alone (`GetLinkParts`'
/// `case 0: case LINK_ROOT:` twin, `LSLSystemAPI.cs` 7068-7069) leaves the two
/// children at the pair `LINK_ALL_CHILDREN` wrote first, one that answered the
/// children alone leaves the root at the value its before-line carries, and one
/// that took part of the group leaves the part it missed at one of those two;
/// each of the three reddens the comparison below and not only the recording's
/// own lines.
#[test]
fn the_set_reach_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "set-reach")
        .expect("part-camera.txt holds no set-reach section");
    let root = Uuid::from_u128(SEL_SET_REACH_ROOT_UUID);
    let child = Uuid::from_u128(SEL_SET_REACH_CHILD_UUID);
    let grandchild = Uuid::from_u128(SEL_SET_REACH_GRANDCHILD_UUID);
    run_section(section, &[root, child, grandchild], 0, SEL_SET_REACH_ITEM);
    // One eye and one at on all three parts, and neither the value the
    // before-lines carry: `LINK_SET` reached every part of the group and wrote
    // both of the call's vectors to each.
    for field in [Field::Eye, Field::At] {
        let root_after = section
            .line("root-after", field)
            .expect("the set-reach section records the root's after value");
        let child_after = section
            .line("child-after", field)
            .expect("the set-reach section records the child's after value");
        let grandchild_after = section
            .line("grandchild-after", field)
            .expect("the set-reach section records the grandchild's after value");
        let root_before = section
            .line("root-before", field)
            .expect("the set-reach section records the root's before value");
        assert!(
            same_vector(child_after.vector, root_after.vector)
                && same_vector(grandchild_after.vector, root_after.vector),
            "the three parts hold {}, {} and {} as {:?}, so LINK_SET did not reach every part of the group",
            vector_text(root_after.vector),
            vector_text(child_after.vector),
            vector_text(grandchild_after.vector),
            field
        );
        assert!(
            !same_vector(root_after.vector, root_before.vector),
            "the root's {:?} after the run is still {}, the value its before-line carries, so the section's write landed nowhere",
            field,
            vector_text(root_after.vector)
        );
    }
    // The call's two vectors are different values, and a write that put one of
    // them in both fields would still answer the recording's own lines for the
    // part it reached: the root's eye and its at are not the same pair.
    let root_eye = section
        .line("root-after", Field::Eye)
        .expect("the set-reach section records the root's eye after the run");
    let root_at = section
        .line("root-after", Field::At)
        .expect("the set-reach section records the root's at after the run");
    assert!(
        !same_vector(root_eye.vector, root_at.vector),
        "the root holds {} as its eye and {} as its at, which is one value in both fields",
        vector_text(root_eye.vector),
        vector_text(root_at.vector)
    );
}

/// The three non-finite values, each one in the field an after-line carries:
/// the root's eye the NaN, the root's at the positive infinity and the child's
/// eye the negative infinity, the last through the link form. The pin's setters
/// assign the vector and test nothing, so the bits are the recording's and not
/// a clamp's — a Ferroan that replaced a NaN component with zero, or bounded an
/// infinity, would answer a different line here. Every NaN counts as equal to
/// every NaN (`same_float`), because the recording's text cannot tell one NaN
/// from another.
#[test]
fn the_non_finite_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "non-finite")
        .expect("part-camera.txt holds no non-finite section");
    let root = Uuid::from_u128(NONFINITE_ROOT_UUID);
    let child = Uuid::from_u128(NONFINITE_CHILD_UUID);
    run_section(section, &[root, child], 0, NONFINITE_ROOT_ITEM);
    let root_eye = section
        .line("root-after", Field::Eye)
        .expect("the non-finite section records the root's eye after the run");
    let root_at = section
        .line("root-after", Field::At)
        .expect("the non-finite section records the root's at after the run");
    let child_eye = section
        .line("child-after", Field::Eye)
        .expect("the non-finite section records the child's eye after the run");
    let child_at = section
        .line("child-after", Field::At)
        .expect("the non-finite section records the child's at after the run");

    // `llSqrt(-1.0)` reached the root's eye X and nothing wrote that field
    // again, so the NaN is in the recording and not only in the script.
    assert!(
        root_eye.vector[0].is_nan(),
        "the root's eye X is {}, the recording's is a NaN",
        part_camera_float_text(root_eye.vector[0])
    );
    assert!(
        same_float(root_at.vector[1], f32::INFINITY),
        "the root's at Y is {}, the recording's is a positive infinity",
        part_camera_float_text(root_at.vector[1])
    );
    assert!(
        same_vector(child_eye.vector, [f32::NEG_INFINITY, 1.0, 2.0]),
        "the child's eye is {}, the recording's is a negative infinity with 1 and 2 beside it",
        vector_text(child_eye.vector)
    );

    // The finite components beside each non-finite one, so a setter that wrote
    // a whole vector from one case could not pass on the non-finite half alone,
    // and the link form's second field: the child's at is finite because
    // `llSetLinkCamera` assigns both of them (LSLSystemAPI.cs 3684-3688).
    assert!(
        same_vector(root_eye.vector, [f32::NAN, 1.0, 2.0]),
        "the root's eye is {}, the recording's is a NaN with 1 and 2 beside it",
        vector_text(root_eye.vector)
    );
    assert!(
        same_vector(root_at.vector, [1.0, f32::INFINITY, 2.0]),
        "the root's at is {}, the recording's is 1, a positive infinity and 2",
        vector_text(root_at.vector)
    );
    assert!(
        same_vector(child_at.vector, [3.0, 4.0, 5.0]),
        "the child's at is {}, the link form's second vector wrote <3, 4, 5>",
        vector_text(child_at.vector)
    );
}

/// The changed section: the six case lines, then the start's own mask and the
/// control scale write's, and no camera write's.
#[test]
fn the_changed_section_matches_the_phlox_recording() {
    let recording = part_camera_recording();
    let section = recording
        .iter()
        .find(|s| s.name == "changed")
        .expect("part-camera.txt holds no changed section");
    let lone = Uuid::from_u128(CHANGED_UUID);
    let frame = run_section(section, &[lone], 0, CHANGED_ITEM);
    // The four camera writes are in this script and the recording carries no
    // mask for any of them, so the part's own fields are the ones the run left
    // and the flag is off again after `llForceMouselook(0)`.
    let state = read_camera(&frame, lone);
    assert!(
        same_vector(state.camera_eye, [1.5, 2.5, 3.5]),
        "the lone part's eye after the run is {}, the script wrote <1.5, 2.5, 3.5>",
        vector_text(state.camera_eye)
    );
    assert!(
        same_vector(state.camera_at, [4.5, 5.5, 6.5]),
        "the lone part's at after the run is {}, the script wrote <4.5, 5.5, 6.5>",
        vector_text(state.camera_at)
    );
    assert!(
        !state.force_mouselook,
        "the lone part's mouselook is set, but the script's last write was llForceMouselook(0)"
    );
}
// ── The two absences, and the two readers ────────────────────────────────────

/// The four ids the absence, reader and null-host proofs use, past every one
/// the recording's own sections name.
const ABSENT_ROOT_UUID: u128 = 0x480d_0041;
const ABSENT_CHILD_UUID: u128 = 0x480d_0042;
const ABSENT_AGENT: u128 = 0x480d_0043;
/// An owner no part carries: the pin's null host.
const ABSENT_GHOST_UUID: u128 = 0x480d_0044;

/// The part the mouselook flag's range proof drives, past every id above.
const MOUSELOOK_UUID: u128 = 0x480d_0051;

/// One viewer attached to the frame and its feed returned: the same attach,
/// seeds, handshake, login, reuse and frame wait `colour_replay.rs`'s
/// `colour_viewer` runs. Every name it needs comes from `frame.rs` through
/// `use super::*`, as it does in that file.
fn part_camera_viewer(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame
        .attach(agent, link)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the attach answered");
    seeds.store(true, Ordering::Release);
    frame
        .handshake_reply(agent, 0x7)
        .expect("the handshake answered");
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn part_camera_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(PART_CAMERA_WAIT)
        .expect("the frame did not answer")
}

/// The backup the frame would collect right now, under a forced periodic
/// policy: the same arguments `persist.rs`'s own round-trip tests pass, so the
/// selection is about what is dirty and not about the window.
fn part_camera_backup(frame: &TerrainFrame) -> crate::persist::PreparedBackup {
    frame.objects.collect_backup(
        i64::MAX,
        &crate::persist::BackupPolicy {
            use_backup: true,
            periodic: true,
            every_n_frames: 200,
            min_ticks: 1,
            max_ticks: 1,
        },
        true,
        true,
        &mut || 0,
    )
}

/// The linkset roots the frame would save right now, in the batch's order.
fn part_camera_saved(frame: &TerrainFrame) -> Vec<Uuid> {
    part_camera_backup(frame)
        .batch
        .save
        .iter()
        .map(|group| group.parts.first().map_or(Uuid::nil(), |part| part.uuid))
        .collect()
}

/// What the viewer's feed was left holding, as the local ids of the full
/// updates it names, draining it. A feed carrying any other kind of update
/// fails here rather than in the caller, as `colour_replay.rs`'s
/// `offered_fulls` does.
fn part_camera_offered(feed: &ViewerFeed) -> Vec<u32> {
    let mut ids = Vec::new();
    while let Some(update) = feed.take_update() {
        match update {
            ViewerUpdate::Full { part, .. } => ids.push(part.local_id),
            // `ViewerUpdate` implements no `Debug`, so the kind is named rather
            // than printed.
            ViewerUpdate::Probe { .. } => panic!("the feed holds a probe, not a full update"),
            ViewerUpdate::Kill { .. } => panic!("the feed holds a kill"),
            ViewerUpdate::Terse(_) | ViewerUpdate::PrimTerse { .. } => {
                panic!("the feed holds a terse block")
            }
        }
    }
    ids
}

/// The four writes of the row as the bridge sends them, all on one host: the
/// eye, the at, the pair over `LINK_SET`, and the flag on.
fn part_camera_calls(host: SceneOwner) -> [SceneCall; 4] {
    let call = |func, ints: Vec<i32>, vectors: Vec<[f32; 3]>| SceneCall {
        func,
        owner: host,
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            ints,
            floats: Vec::new(),
            vectors,
            ..SceneArgs::default()
        },
    };
    [
        call(
            SCENE_SET_CAMERA_EYE_OFFSET,
            Vec::new(),
            vec![[1.5, 2.5, 3.5]],
        ),
        call(
            SCENE_SET_CAMERA_AT_OFFSET,
            Vec::new(),
            vec![[4.5, 5.5, 6.5]],
        ),
        call(
            SCENE_SET_LINK_CAMERA,
            vec![-1],
            vec![[1.0, 2.0, 3.0], [7.0, 8.0, 9.0]],
        ),
        call(SCENE_FORCE_MOUSELOOK, vec![1], Vec::new()),
    ]
}

/// **The packet absence.** The pin's three camera setters and
/// `SetForceMouselook` (`SceneObjectPart.cs` 5504-5517 at Pin10) assign their
/// field and nothing else: no `HasGroupChanged`, no `ScheduleFullUpdate` and
/// no `SendFullUpdateToAllClients`, where the colour write beside them calls
/// the last one unconditionally (`LSLSystemAPI.cs` 7262) and the scale write
/// posts a changed event (`SceneObjectPart.cs` 1273). So a viewer already on
/// the region hears nothing from any of the four.
///
/// This is the half of the claim the recording cannot carry: a script oracle
/// records what the script says and what the scene holds, and a packet is
/// neither. The test drives the frame's own offer path instead — a viewer is
/// logged in, the arrival pass is drained, a colour write of the shape
/// `colour_replay.rs` pins must offer a full update naming the part it
/// addressed over the same feed, and then each of the four writes must leave
/// the feed with nothing at all.
///
/// The control is what keeps the four absences from passing on a feed that
/// never carried an offer, and it is the only sound half of that pair: an empty
/// arrival drain proves no audience. Measured here, the arrival pass leaves
/// nothing in this viewer's feed at all — the same drain `colour_replay.rs`
/// runs over the same `with_objects` frame and the same `blank_part` linkset at
/// the same agent pose is empty — so a test that counted the drain and asserted
/// it non-zero would be red for a reason that has nothing to do with this row,
/// and one that asserted nothing would be vacuous. The control answers that: a
/// feed that carried no offer reddens on the colour write and not on the four.
#[test]
fn a_part_camera_write_offers_the_viewer_nothing() {
    let root = Uuid::from_u128(ABSENT_ROOT_UUID);
    let child = Uuid::from_u128(ABSENT_CHILD_UUID);
    let frame = part_camera_frame(vec![
        part_camera_part(root, 1, None),
        part_camera_part(child, 2, None),
    ]);
    let feed = part_camera_viewer(&frame, Uuid::from_u128(ABSENT_AGENT));
    // The arrival pass, drained: the test is about what the writes add to the
    // feed, not about what the arrival left in it.
    while feed.take_update().is_some() {}

    // The positive control, in the same test and over the same feed.
    let host = SceneOwner::Part(root);
    let colour = SceneCall {
        func: SCENE_SET_COLOUR,
        owner: host,
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            ints: vec![0],
            floats: Vec::new(),
            vectors: vec![[0.25, 0.5, 0.75]],
            ..SceneArgs::default()
        },
    };
    assert_eq!(
        part_camera_call_answer(&frame, colour),
        SceneAnswer::Value(SceneValue::Void),
        "the control colour write does not answer the pin's void"
    );
    let root_local = frame
        .objects
        .local_id_of_uuid(root)
        .expect("the frame holds the root");
    assert_eq!(
        part_camera_offered(&feed),
        vec![root_local],
        "the control colour write did not offer the root's full update, so this feed carries no offer and the four absences below prove nothing"
    );

    for (index, call) in part_camera_calls(host).into_iter().enumerate() {
        assert_eq!(
            part_camera_call_answer(&frame, call),
            SceneAnswer::Value(SceneValue::Void),
            "write {index} does not answer the pin's void"
        );
        let left = feed.take_update();
        let kind = match left {
            None => continue,
            Some(ViewerUpdate::Full { .. }) => "a full update",
            Some(ViewerUpdate::Probe { .. }) => "a probe",
            Some(ViewerUpdate::Kill { .. }) => "a kill",
            Some(ViewerUpdate::Terse(_)) | Some(ViewerUpdate::PrimTerse { .. }) => "a terse block",
        };
        panic!(
            "write {index} left the viewer holding {kind}; the pin's camera setters send no packet"
        );
    }
    // The writes landed: the absence above is a setter that stores quietly, not
    // one that stored nothing.
    let state = read_camera(&frame, root);
    assert!(
        same_vector(state.camera_eye, [1.0, 2.0, 3.0]),
        "the root's eye after the four writes is {}, the link write's",
        vector_text(state.camera_eye)
    );
    assert!(
        state.force_mouselook,
        "the root's mouselook is off after llForceMouselook(1)"
    );
}

/// **The save.** The pin's `ProcessBackup` (`SceneObjectGroup.cs` 3291) stores
/// a group only when `HasGroupChanged`, and `isTimeToPersist` (293-298) returns
/// false without it — and none of the four setters sets it, so a camera write
/// causes no save of its own. What it leaves behind is the field, and the
/// writer reads the part's current values when the group is next stored
/// (`PGSQLSimulationData.cs` 1901-1912 reads `GetCameraEyeOffset`,
/// `GetCameraAtOffset` and `GetForceMouselook`), so the write rides that save
/// and the reload reads it back (`objects.rs` 1056-1060 and 1971-1975).
///
/// The test is the same rule on the Ferroan side, in both halves: the four
/// writes go through the frame and must collect **no** group of their own — an
/// arm that marked the group would collect one and fail here — and then an
/// unrelated edit dirties the group and the backup must carry the written
/// values on the stored part, together with the edit that dirty it, which is
/// what proves the backup is of the part as it stands and not of a queued
/// delta.
#[test]
fn a_part_camera_write_rides_the_groups_next_backup() {
    let root_uuid = Uuid::from_u128(ABSENT_ROOT_UUID);
    let child_uuid = Uuid::from_u128(ABSENT_CHILD_UUID);
    let frame = part_camera_frame(vec![
        part_camera_part(root_uuid, 1, None),
        part_camera_part(child_uuid, 2, None),
    ]);
    // The frame as built must hold nothing to save, or the assertion after the
    // writes would be measuring the admission rather than the row.
    assert!(
        part_camera_saved(&frame).is_empty(),
        "the frame admits {} groups dirty, so this test cannot tell the camera writes' silence from an admission's",
        part_camera_saved(&frame).len()
    );
    for call in part_camera_calls(SceneOwner::Part(root_uuid)) {
        assert_eq!(
            part_camera_call_answer(&frame, call),
            SceneAnswer::Value(SceneValue::Void),
            "a part-camera write does not answer the pin's void"
        );
    }
    let alone = part_camera_saved(&frame);
    assert!(
        alone.is_empty(),
        "the four camera writes collected {} groups into a save of their own; the pin's setters mark no group, so `ProcessBackup`'s `HasGroupChanged` gate (SceneObjectGroup.cs 3291) leaves them out",
        alone.len()
    );
    let root = frame
        .objects
        .local_id_of_uuid(root_uuid)
        .expect("the frame holds the root");
    // The edit that dirty the group, the way a name change or a texture write
    // would: the camera writes themselves mark nothing (stored_scene.rs's
    // three arms carry `(0, false, false)`, the pin's setters mark no group).
    assert!(
        frame.objects.set_text(root, None, Some("Q480d".to_owned())),
        "the dirtying edit was refused"
    );
    let prepared = part_camera_backup(&frame);
    let saved = prepared
        .batch
        .save
        .iter()
        .flat_map(|group| group.parts.iter())
        .find(|part| part.uuid == root_uuid)
        .unwrap_or_else(|| {
            panic!(
                "the backup carries no part for the root; it saved {} groups",
                prepared.batch.save.len()
            )
        });
    assert!(
        same_vector(saved.camera_eye, [1.0, 2.0, 3.0]),
        "the backed-up root's eye is {}, the link write's",
        vector_text(saved.camera_eye)
    );
    assert!(
        same_vector(saved.camera_at, [7.0, 8.0, 9.0]),
        "the backed-up root's at is {}, the link write's",
        vector_text(saved.camera_at)
    );
    assert!(
        saved.force_mouselook,
        "the backed-up root's mouselook is off, but llForceMouselook(1) wrote it"
    );
    assert_eq!(
        saved.description, "Q480d",
        "the backup does not carry the edit that dirty the group, so it is not of the part as it stands"
    );
}

/// **The seat.** The sit response is the pin's other reader of the three
/// fields and the only one a viewer can reach: `ScenePresence.cs` 3530-3533
/// reads `GetCameraAtOffset`, `GetCameraEyeOffset` and `GetForceMouselook` off
/// the seated part, 3541-3544 falls back to the linkset root's two offsets when
/// the part's own are both zero, and 3556-3558 sends them. Ferroan's
/// `sit_response_values` (`sit.rs` 226-269) is that composition and the frame's
/// sit path calls it (`frame.rs` 14513), so a write that lands in the stored
/// part reaches the next viewer who sits with no packet of its own.
///
/// The seated part is a `blank_part` with `parent_id` 0, so the composition's
/// rotation and offset arms (3548-3551) do not run and the first arm compares
/// the written values verbatim — not an expectation computed the way the code
/// under test computes it. The second arm sets the child's `parent_id` and
/// leaves its own two offsets zero, which is the 3541-3544 branch: the child
/// the script never wrote takes the root's written values.
#[test]
fn a_part_camera_write_reaches_the_next_viewer_who_sits() {
    let root_uuid = Uuid::from_u128(ABSENT_ROOT_UUID);
    let child_uuid = Uuid::from_u128(ABSENT_CHILD_UUID);
    let mut child = part_camera_part(child_uuid, 2, None);
    child.parent_id = 1;
    let frame = part_camera_frame(vec![part_camera_part(root_uuid, 1, None), child]);
    for call in part_camera_calls(SceneOwner::Part(root_uuid)) {
        assert_eq!(
            part_camera_call_answer(&frame, call),
            SceneAnswer::Value(SceneValue::Void),
            "a part-camera write does not answer the pin's void"
        );
    }
    let root = frame
        .objects
        .local_id_of_uuid(root_uuid)
        .expect("the frame holds the root");
    let seated = frame
        .objects
        .script_part(root)
        .expect("the seated part is live");
    let values =
        crate::sit::sit_response_values(&seated, &seated, false, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    assert!(
        same_vector(values.camera_eye, [1.0, 2.0, 3.0]),
        "the sit response's eye is {}, the link write's",
        vector_text(values.camera_eye)
    );
    assert!(
        same_vector(values.camera_at, [7.0, 8.0, 9.0]),
        "the sit response's at is {}, the link write's",
        vector_text(values.camera_at)
    );
    assert!(
        values.force_mouselook,
        "the sit response's mouselook is off, but llForceMouselook(1) wrote it"
    );

    // The 3541-3544 arm: a child the script never wrote, its own two offsets
    // both zero, takes the root's.
    let child_local = frame
        .objects
        .local_id_of_uuid(child_uuid)
        .expect("the frame holds the child");
    let child_part = frame
        .objects
        .script_part(child_local)
        .expect("the child is live");
    let from_child = crate::sit::sit_response_values(
        &child_part,
        &seated,
        false,
        [0.0; 3],
        [0.0, 0.0, 0.0, 1.0],
    );
    assert!(
        same_vector(from_child.camera_eye, values.camera_eye),
        "a child with both offsets zero did not take the root's eye: {} against {}",
        vector_text(from_child.camera_eye),
        vector_text(values.camera_eye)
    );
    assert!(
        same_vector(from_child.camera_at, values.camera_at),
        "a child with both offsets zero did not take the root's at: {} against {}",
        vector_text(from_child.camera_at),
        vector_text(values.camera_at)
    );
}

/// **The null host, which is not one answer over the four.** The three host
/// forms dereference `m_host` with no check — `m_host.SetCameraEyeOffset(offset)`
/// (`LSLSystemAPI.cs` 3629), `m_host.SetCameraAtOffset(offset)` (3634) and
/// `m_host.SetForceMouselook(mouselook != 0)` (3693) — so a gone part throws
/// where the body runs and the engine stops the script, which is
/// [`SceneAnswer::Failed`]; the scale and colour writes answer Void for the same
/// case only because their bodies return or null-check first (2041 and 7256).
/// `llSetLinkCamera` reaches `GetLinkParts`, whose first statement is
/// `m_host?.ParentGroup` with a null break (7052-7053), so its gone host
/// selects nothing and answers Void.
///
/// The asymmetry is the row's own behaviour and nothing else drives it: a port
/// that answered Void for all four, or `Failed` for all four, would pass every
/// test in the recording, because no section of the recording rezzes a script
/// into a part the scene has let go. This one sends the four over an owner no
/// part carries and holds each answer to its own side.
#[test]
fn a_gone_host_answers_the_way_each_of_the_four_bodies_does() {
    let frame = part_camera_frame(vec![part_camera_part(
        Uuid::from_u128(ABSENT_ROOT_UUID),
        1,
        None,
    )]);
    // An owner the scene resolves no part for: the pin's `m_host` is null.
    let ghost = SceneOwner::Part(Uuid::from_u128(ABSENT_GHOST_UUID));
    let answers: Vec<SceneAnswer> = part_camera_calls(ghost)
        .into_iter()
        .map(|call| part_camera_call_answer(&frame, call))
        .collect();
    for (index, answer) in answers.iter().enumerate() {
        // Index 2 is `llSetLinkCamera`, the one form whose resolver is
        // null-safe; the other three are the dereferencing host forms.
        let want_void = index == 2;
        assert_eq!(
            *answer == SceneAnswer::Value(SceneValue::Void),
            want_void,
            "write {index} answered {answer:?}, but the pin's body {}",
            if want_void {
                "llSetLinkCamera reaches GetLinkParts, whose first statement is `m_host?.ParentGroup` with a null break (LSLSystemAPI.cs 7052-7053), so the selection is empty and the body returns"
            } else {
                "dereferences `m_host` with no check, so a gone part throws and the engine stops the script"
            },
        );
    }
}

/// **The flag's whole integer range.** `llForceMouselook`'s body is
/// `m_host.SetForceMouselook(mouselook != 0)` (`LSLSystemAPI.cs` 3693 at Pin10),
/// so the pin stores true for every non-zero integer and false for zero alone,
/// and the handler's own doc claims that range. The recording cannot carry it:
/// no LSL function reads the flag back, so a section could witness the value
/// only through the same scene-side readback, and the two sections that write
/// it say `1` and `0` because those are what a script asks for. This drives the
/// range the bridge can send instead — both ends of `i32`, a negative and a
/// positive either side of zero — reading each write back off the stored part.
/// The order alternates true and false three times, so a handler that only ever
/// stored true, one that tested `> 0` or `== 1`, and one that took the flag
/// from its low bit each fail here rather than at one end of the range.
#[test]
fn the_mouselook_flag_stores_every_non_zero_integer() {
    let uuid = Uuid::from_u128(MOUSELOOK_UUID);
    let frame = part_camera_frame(vec![part_camera_part(uuid, 1, None)]);
    let host = SceneOwner::Part(uuid);
    // The pin's `!= 0`: every non-zero integer is true and zero alone is false.
    let flags = [
        (1, true),
        (0, false),
        (-1, true),
        (0, false),
        (i32::MIN, true),
        (0, false),
        (i32::MAX, true),
        (-2, true),
    ];
    for (flag, want) in flags {
        let call = SceneCall {
            func: SCENE_FORCE_MOUSELOOK,
            owner: host,
            session: SessionId::Item(Uuid::nil()),
            item: None,
            args: SceneArgs {
                ints: vec![flag],
                floats: Vec::new(),
                vectors: Vec::new(),
                ..SceneArgs::default()
            },
        };
        assert_eq!(
            part_camera_call_answer(&frame, call),
            SceneAnswer::Value(SceneValue::Void),
            "llForceMouselook({flag}) does not answer the pin's void"
        );
        let state = read_camera(&frame, uuid);
        assert_eq!(
            state.force_mouselook, want,
            "llForceMouselook({flag}) stored {}, but the pin's body is `mouselook != 0` (LSLSystemAPI.cs 3693) and {flag} != 0 is {want}",
            state.force_mouselook
        );
    }
}
