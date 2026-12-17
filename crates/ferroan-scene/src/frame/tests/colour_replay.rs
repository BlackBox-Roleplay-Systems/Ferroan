// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q499's colour, alpha and side-count recording against the pin:
//! `fixtures/script-oracle/colour.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin, replayed here on the Ferroan
//! frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39: the frame
//! owns the scene state, and the script thread blocks for the answer while
//! this frame thread answers its own request loop).
//!
//! The recording holds three sections over one script: the lone prim, the
//! two-prim linkset with the script in its root, and the same linkset with the
//! script in its child. Every case's answer is the pin's exact text — the
//! script's own `F` and `V` functions, sign, 24-bit significand, power of two —
//! said with `llSay` on channel 0, so an answer one ulp off, a clamp taken to a
//! different bound, an average summed in the wrong order, a sum cast at the
//! wrong place, a write that landed on the wrong part or nowhere, and a face
//! past the side count that was written all fail the compare byte for byte.
//!
//! Every said line reads the *host*, so the two linkset sections alone tell
//! LINK_ROOT, LINK_THIS and LINK_ALL_CHILDREN apart (each changes the host in
//! one section and leaves it in the other) but not the three that need a part
//! the script cannot read. Each linkset section therefore also records the
//! root's and the child's faces 0, 1 and 2 and their side counts after the
//! run, read from the parts the scene holds; the link writes are aimed at one
//! face each — face 0 belongs to LINK_SET, face 1 to LINK_ALL_OTHERS and face
//! 2 to LINK_THIS — so no later case overwrites an earlier selector's proof.
//! The replay reads those faces back through the stored scene's own entry and
//! compares them the same way.
//!
//! The rules the recording cannot carry are tested beside it: the pin's
//! null-host answers for all eight functions, which no recording can drive
//! because a part derezzed before its script rezzes never runs the script at
//! all.
//!
//! `colour.lsl` is the script the recording is of and `colour-cases.txt` the
//! name and expression of every case, from the tool's one case list; the
//! recording's own `script` line ties the two to the said lines, and
//! `colour.sha256` covers the recording. The recording carries no `queue`
//! line: a colour or alpha write raises the pin's changed event
//! (`SceneObjectPart.cs` 4751-4756 at Pin10), which is the engine's event
//! posting and not this row's subject, so the parse refuses a queue line
//! rather than compare one.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};
use ferroan_types::TextureEntry;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const COLOUR_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const COLOUR_WAIT: Duration = Duration::from_secs(30);

/// The recorded part ids and item ids of the replay, distinct per section.
const COLOUR_ROOT_UUID: u128 = 0x4990_0001;
const COLOUR_CHILD_UUID: u128 = 0x4990_0002;
const COLOUR_ITEM_BOX: u128 = 0x4990_0011;
const COLOUR_ITEM_ROOT: u128 = 0x4990_0012;
const COLOUR_ITEM_CHILD: u128 = 0x4990_0013;

/// The faces the two linkset sections record, in the tool's order
/// (Colour.cs `ColourReadFaces`).
const COLOUR_READ_FACES: [usize; 3] = [0, 1, 2];

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_section(sections: &mut [ColourSection]) -> &mut ColourSection {
    sections
        .last_mut()
        .expect("a colour.txt line before any section")
}

/// One part's recorded state after a section's run: the RGBA of each read
/// face and the part's side count.
#[derive(Default)]
struct ColourPartRead {
    faces: [Option<[f32; 4]>; 3],
    sides: Option<i32>,
}

impl ColourPartRead {
    /// One face's recorded RGBA, by the index in [`COLOUR_READ_FACES`].
    fn face(&self, index: usize) -> Option<[f32; 4]> {
        self.faces[index]
    }

    fn complete(&self) -> bool {
        self.faces.iter().all(Option::is_some) && self.sides.is_some()
    }
}

/// One recorded section: its name, its said bytes in case order, and the two
/// parts' reads the linkset sections carry.
struct ColourSection {
    name: String,
    says: Vec<Vec<u8>>,
    root: ColourPartRead,
    child: ColourPartRead,
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the engine, the script hash per section, and the
/// shape — three sections in the order the oracle runs them, one said line
/// per case per section, no queue line, and the linkset sections' part reads
/// with the box section's absent.
struct ColourRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    sections: Vec<ColourSection>,
}

impl ColourRecording {
    fn section(&self, name: &str) -> &ColourSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn colour_recording() -> ColourRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/colour.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/colour.sha256");
    assert_eq!(
        colour_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/colour.lsl");
    let script_hash = colour_sha256(script.as_bytes());
    let cases_text = include_str!("../../../../../fixtures/script-oracle/colour-cases.txt");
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

    let mut sections: Vec<ColourSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(COLOUR_PIN),
                    "colour.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(ColourSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    root: ColourPartRead::default(),
                    child: ColourPartRead::default(),
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "colour.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "a colour.txt section is not the recording of colour.lsl"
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
            Some(what)
                if what.ends_with("-face0")
                    || what.ends_with("-face1")
                    || what.ends_with("-face2") =>
            {
                let part = colour_part_of(what);
                let face: usize = COLOUR_READ_FACES
                    .iter()
                    .position(|&index| what.ends_with(&format!("-face{index}")))
                    .unwrap_or_else(|| panic!("a face line names no read face: {line}"));
                assert_eq!(
                    words.next(),
                    Some("after"),
                    "a face line is recorded once, after the run"
                );
                let value = colour_quad(&mut words, what);
                let section = current_section(&mut sections);
                let read = if part == "root" {
                    &mut section.root
                } else {
                    &mut section.child
                };
                read.faces[face] = Some(value);
            }
            Some(what) if what.ends_with("-sides") => {
                let part = colour_part_of(what);
                assert_eq!(
                    words.next(),
                    Some("after"),
                    "a side count is recorded once, after the run"
                );
                let count = words
                    .next()
                    .expect("a side line has no count")
                    .parse()
                    .expect("the side count is a number");
                assert!(words.next().is_none(), "a side line has extra words");
                let section = current_section(&mut sections);
                let read = if part == "root" {
                    &mut section.root
                } else {
                    &mut section.child
                };
                read.sides = Some(count);
            }
            // The recording carries no queue line (Colour.cs's header gives
            // the reason), so one here is a recording this test does not know.
            Some("queue") => panic!("colour.txt carries a queue line: {line}"),
            _ => panic!("unknown line in colour.txt: {line}"),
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
        ["box", "linkset-root", "linkset-child"],
        "the recording's sections are not the three part states"
    );
    for section in &sections {
        assert_eq!(
            section.says.len(),
            cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            cases.len()
        );
    }
    for (index, section) in sections.iter().enumerate() {
        // The two linkset sections carry the parts' reads; the box section,
        // whose one part is the host every said line reads, carries none.
        let (want, spelled) = if index == 1 || index == 2 {
            (true, "recorded for")
        } else {
            (false, "not recorded for")
        };
        assert_eq!(
            section.root.complete(),
            want,
            "the {} section's root reads are {} the run",
            section.name,
            spelled
        );
        assert_eq!(
            section.child.complete(),
            want,
            "the {} section's child reads are {} the run",
            section.name,
            spelled
        );
    }
    ColourRecording {
        script,
        cases,
        sections,
    }
}

/// Which part a `-face` or `-sides` line names: the tool writes `root-…` and
/// `child-…`, and anything else is a line this test does not know.
fn colour_part_of(what: &str) -> &'static str {
    if what.starts_with("root-") {
        "root"
    } else if what.starts_with("child-") {
        "child"
    } else {
        panic!("a colour.txt part line names no part: {what}")
    }
}

/// One stored part for the replay: a blank box part with the given uuid, link
/// number and flags, holding one running LSL item when it names one. The blank
/// shape is the pin's box: `PrimitiveBaseShape.CreateBox` at the pin and
/// `prim_type`'s fall-through here both answer a box with no profile or path
/// cuts, so both count the same six sides, and the blank shape's empty texture
/// parses to a fresh entry whose default face is white and opaque as
/// `Shape.Textures`' fallback does (`prim_appearance.rs` `parsed_entry`).
fn colour_part(uuid: Uuid, link_num: i32, item: Option<u128>) -> ObjectPart {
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
fn colour_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
fn start_colour_script(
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
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(COLOUR_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// One part's stored texture entry after the run, through the stored scene's
/// own read: the entry the part holds, which is what the pin's scene read sees
/// when it re-parses `Shape.Textures` from the part's stored bytes.
fn read_texture(frame: &TerrainFrame, uuid: Uuid) -> (i32, TextureEntry) {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .part_texture(local)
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

/// One recorded part's reads against the replay's own: each face's RGBA and
/// the side count, every one named, so a write that landed on the wrong part,
/// on the wrong face or nowhere fails on the face it moved.
fn assert_part_read(what: &str, got: (i32, TextureEntry), want: &ColourPartRead) {
    for (index, &face) in COLOUR_READ_FACES.iter().enumerate() {
        let expected = want
            .face(index)
            .unwrap_or_else(|| panic!("the {what} part records no face {face}"));
        let actual = colour_face_rgba(&got.1, face);
        assert!(
            same_quad(actual, expected),
            "the {what} part's face {face} is {}, the recording's is {}",
            colour_quad_text(actual),
            colour_quad_text(expected)
        );
    }
    let expected = want
        .sides
        .unwrap_or_else(|| panic!("the {what} part records no side count"));
    assert_eq!(
        got.0, expected,
        "the {what} part counts {} sides, the recording's is {expected}",
        got.0
    );
}

/// The box section: the lone prim, every read and write of the row's eight
/// functions on the part itself. The pin's two ALL_SIDES rules are the sharpest
/// thing here — the colour averages its faces and the alpha *sums* them, in a
/// `double` and cast once — so a port that gave both the same rule answers
/// different text on `get_all_mixed` and `get_alpha_all`.
#[test]
fn the_box_section_matches_the_phlox_recording() {
    let recording = colour_recording();
    let section = recording.section("box");
    let uuid = Uuid::from_u128(COLOUR_ROOT_UUID);
    let frame = colour_frame(vec![colour_part(uuid, 0, Some(COLOUR_ITEM_BOX))]);
    let (says, notes) = start_colour_script(&frame, uuid, COLOUR_ITEM_BOX, recording.script);
    assert_says("box", &recording.cases, &says, &section.says);
    assert_says("box sink", &recording.cases, &notes, &section.says);
}

/// The linkset-root section: the script in the group's root. Every said line
/// reads the root, so LINK_ROOT, LINK_THIS and LINK_ALL_CHILDREN each prove
/// what they selected against the child section's, and the two parts' reads
/// after the run carry the three selectors the script cannot read.
#[test]
fn the_linkset_root_section_matches_the_phlox_recording() {
    let recording = colour_recording();
    let section = recording.section("linkset-root");
    let root_uuid = Uuid::from_u128(COLOUR_ROOT_UUID);
    let child_uuid = Uuid::from_u128(COLOUR_CHILD_UUID);
    let frame = colour_frame(vec![
        colour_part(root_uuid, 1, Some(COLOUR_ITEM_ROOT)),
        colour_part(child_uuid, 2, None),
    ]);
    let (says, notes) = start_colour_script(&frame, root_uuid, COLOUR_ITEM_ROOT, recording.script);
    assert_says("linkset-root", &recording.cases, &says, &section.says);
    assert_says("linkset-root sink", &recording.cases, &notes, &section.says);
    assert_part_read(
        "linkset-root's root",
        read_texture(&frame, root_uuid),
        &section.root,
    );
    assert_part_read(
        "linkset-root's child",
        read_texture(&frame, child_uuid),
        &section.child,
    );
}

/// The linkset-child section: the same two prims with the script in the child,
/// which is the section that tells the selectors apart from the root section's.
/// The child answers its own colour and the writes reach the parts their link
/// number selects, so a handler that resolved the owner to the group's root, or
/// that wrote the group instead of the parts, fails here and in the root
/// section, by name.
#[test]
fn the_linkset_child_section_matches_the_phlox_recording() {
    let recording = colour_recording();
    let section = recording.section("linkset-child");
    let root_uuid = Uuid::from_u128(COLOUR_ROOT_UUID);
    let child_uuid = Uuid::from_u128(COLOUR_CHILD_UUID);
    let frame = colour_frame(vec![
        colour_part(root_uuid, 1, None),
        colour_part(child_uuid, 2, Some(COLOUR_ITEM_CHILD)),
    ]);
    let (says, notes) =
        start_colour_script(&frame, child_uuid, COLOUR_ITEM_CHILD, recording.script);
    assert_says("linkset-child", &recording.cases, &says, &section.says);
    assert_says(
        "linkset-child sink",
        &recording.cases,
        &notes,
        &section.says,
    );
    assert_part_read(
        "linkset-child's root",
        read_texture(&frame, root_uuid),
        &section.root,
    );
    assert_part_read(
        "linkset-child's child",
        read_texture(&frame, child_uuid),
        &section.child,
    );
}

/// The pin's null-host rule that no recording can carry (D181): a scene call
/// whose part is gone — the owner names no live part, in either owner shape —
/// answers what the pin's null host answers for all eight functions of the row
/// (`LSLSystemAPI.cs` 1849, 9468-9476, 9480-9485, 9515-9520 at Pin10): a zero
/// colour, a zero alpha, a zero side count, a zero link side count, and nothing
/// at all for the four writes. The harness cannot drive it from a recording: a
/// part derezzed before its script rezzes never runs the script at all. A live
/// part beside the gone ones carries a texture write of its own, so a handler
/// that wrote past the missing part fails on that part's faces.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(COLOUR_ROOT_UUID);
    let gone = Uuid::from_u128(COLOUR_CHILD_UUID);
    let frame = colour_frame(vec![colour_part(live, 0, None)]);
    let before = read_texture(&frame, live);

    for owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        assert_eq!(
            scene_call_answer(
                &frame,
                SceneCall {
                    func: SCENE_GET_COLOUR,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs {
                        ints: vec![0],
                        ..SceneArgs::default()
                    },
                },
            ),
            SceneAnswer::Value(SceneValue::Vector([0.0, 0.0, 0.0])),
            "the gone part's colour is not the pin's null host"
        );
        assert_eq!(
            scene_call_answer(
                &frame,
                SceneCall {
                    func: SCENE_GET_ALPHA,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs {
                        ints: vec![0],
                        ..SceneArgs::default()
                    },
                },
            ),
            SceneAnswer::Value(SceneValue::Float(0.0)),
            "the gone part's alpha is not the pin's null host"
        );
        assert_eq!(
            scene_call_answer(
                &frame,
                SceneCall {
                    func: SCENE_GET_NUMBER_OF_SIDES,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs::default(),
                },
            ),
            SceneAnswer::Value(SceneValue::Int(0)),
            "the gone part's side count is not the pin's null host"
        );
        assert_eq!(
            scene_call_answer(
                &frame,
                SceneCall {
                    func: SCENE_GET_LINK_NUMBER_OF_SIDES,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args: SceneArgs {
                        ints: vec![-1],
                        ..SceneArgs::default()
                    },
                },
            ),
            SceneAnswer::Value(SceneValue::Int(0)),
            "the gone part's link side count is not the pin's null host"
        );
        for func in [
            SCENE_SET_COLOUR,
            SCENE_SET_ALPHA,
            SCENE_SET_LINK_COLOUR,
            SCENE_SET_LINK_ALPHA,
        ] {
            assert_eq!(
                scene_call_answer(
                    &frame,
                    SceneCall {
                        func,
                        owner,
                        session: SessionId::Item(Uuid::nil()),
                        item: None,
                        args: SceneArgs {
                            ints: vec![-1, 0],
                            floats: vec![0.5],
                            vectors: vec![[1.0, 0.0, 0.0]],
                            ..SceneArgs::default()
                        },
                    },
                ),
                SceneAnswer::Value(SceneValue::Void),
                "the gone part's write {func} is not the pin's null host"
            );
        }
    }

    let after = read_texture(&frame, live);
    assert_eq!(
        after.0, before.0,
        "the gone part's writes changed the live part's side count"
    );
    for face in COLOUR_READ_FACES {
        assert!(
            same_quad(
                colour_face_rgba(&after.1, face),
                colour_face_rgba(&before.1, face)
            ),
            "the gone part's writes moved the live part's face {face}"
        );
    }
}

/// The pin's `GetLinkNumPart` reads `m_parts.GetArray()` for both its position
/// check and its scan (`SceneObjectGroup.cs` 4201-4213), and that array is the
/// group's storage order (`MapAndArray.cs` 168-179 copies `m_dict.Values`),
/// never the `OrderBy(p => p.LinkNum)` order the set-shaped selectors walk
/// (`LSLSystemAPI.cs` 7057-7064). The recording's linkset is numbered 1 then 2,
/// so the replay above cannot tell the two orders apart; these two groups can.
///
/// Each drives `llSetLinkColor` on face 0 and `llSetLinkAlpha` on face 1
/// through the frame's own request channel — the shape `FrameBridge::deliver`
/// uses — and then reads every part back. The answer is the pin's `Void`
/// whichever part is painted, so the assert is on which part moved, not on the
/// reply. In `[2, 3, 2]` the position check reads the part carrying 3, the pin
/// falls to its scan and answers the first 2, which is the script's own prim; a
/// resolver that sorted first puts the later 2 at the index and paints that
/// child instead. In `[2, 2, 1]` the pin's index carries 2 and answers the
/// second part, while the sorted vector moves the trailing 1 in front and puts
/// the script's own prim there. The two cases therefore disagree about the host
/// in opposite directions, so neither a resolver that sorted first nor one that
/// stopped sorting the set-shaped selectors passes both.
#[test]
fn a_repeated_link_number_paints_the_part_the_storage_order_names() {
    // Three parts of one group, in the storage order the pin's `m_parts`
    // array holds. Distinct from every id the recording names.
    const FIRST: u128 = 0x4990_0101;
    const SECOND: u128 = 0x4990_0102;
    const THIRD: u128 = 0x4990_0103;
    const LINK: i32 = 2;
    const COLOUR_FACE: i32 = 0;
    const ALPHA_FACE: i32 = 1;
    const COLOUR: [f32; 3] = [0.25, 0.5, 0.75];
    const ALPHA: f32 = 0.125;
    let uuids = [
        Uuid::from_u128(FIRST),
        Uuid::from_u128(SECOND),
        Uuid::from_u128(THIRD),
    ];

    // `(the stored LinkNums in storage order, the storage index the pin's
    // GetLinkNumPart answers for link 2)`. Worked from the pin's own body:
    // `parts[1].LinkNum == 2` answers `parts[1]` for `[2, 3, 2]`'s neighbour
    // and for `[2, 2, 1]`, and the scan answers `parts[0]` for `[2, 3, 2]`.
    for (link_nums, named) in [([2, 3, 2], 0usize), ([2, 2, 1], 1usize)] {
        let parts: Vec<ObjectPart> = link_nums
            .iter()
            .enumerate()
            .map(|(index, &link_num)| colour_part(uuids[index], link_num, None))
            .collect();
        let frame = colour_frame(parts);

        // The fixture's premise, read before the answer it is asked for: the
        // group holds the three parts in the order given, each a six-sided
        // blank box whose two faces start at the entry's default.
        let before: Vec<([f32; 4], [f32; 4])> = uuids
            .iter()
            .map(|uuid| {
                let (sides, entry) = read_texture(&frame, *uuid);
                assert_eq!(sides, 6, "the blank part is the pin's box: six sides");
                (
                    colour_face_rgba(&entry, COLOUR_FACE as usize),
                    colour_face_rgba(&entry, ALPHA_FACE as usize),
                )
            })
            .collect();

        for (func, ints, floats, vectors) in [
            (
                SCENE_SET_LINK_COLOUR,
                vec![LINK, COLOUR_FACE],
                Vec::new(),
                vec![COLOUR],
            ),
            (
                SCENE_SET_LINK_ALPHA,
                vec![LINK, ALPHA_FACE],
                vec![ALPHA],
                Vec::new(),
            ),
        ] {
            assert_eq!(
                scene_call_answer(
                    &frame,
                    SceneCall {
                        func,
                        owner: SceneOwner::Part(uuids[0]),
                        session: SessionId::Item(Uuid::nil()),
                        item: None,
                        args: SceneArgs {
                            ints,
                            floats,
                            vectors,
                            ..SceneArgs::default()
                        },
                    },
                ),
                SceneAnswer::Value(SceneValue::Void),
                "a link write answers the pin's void whichever part it paints"
            );
        }

        for (index, uuid) in uuids.iter().enumerate() {
            let (_sides, entry) = read_texture(&frame, *uuid);
            let after = (
                colour_face_rgba(&entry, COLOUR_FACE as usize),
                colour_face_rgba(&entry, ALPHA_FACE as usize),
            );
            if index == named {
                assert!(
                    !same_quad(after.0, before[index].0),
                    "the colour write missed the part the pin names ({index} of {link_nums:?})"
                );
                assert!(
                    !same_quad(after.1, before[index].1),
                    "the alpha write missed the part the pin names ({index} of {link_nums:?})"
                );
            } else {
                assert!(
                    same_quad(after.0, before[index].0) && same_quad(after.1, before[index].1),
                    "part {index} of {link_nums:?} was painted, but the pin's \
                     GetLinkNumPart answers part {named}"
                );
            }
        }
    }
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(COLOUR_WAIT)
        .expect("the frame did not answer")
}

/// One face's RGBA as the entry answers it: the face itself when the wire
/// created it, else the default face's, which is what `TextureEntry.GetFace`
/// gives on both sides (`prim_appearance.rs`'s ported note on `GetFace`).
fn colour_face_rgba(entry: &TextureEntry, index: usize) -> [f32; 4] {
    entry
        .face_view(index)
        .or_else(|| entry.default_view())
        .map_or([0.0, 0.0, 0.0, 0.0], |view| {
            [view.rgba.r, view.rgba.g, view.rgba.b, view.rgba.a]
        })
}

/// A quad as the recording's text names it, for a failure message.
fn colour_quad_text(quad: [f32; 4]) -> String {
    format!("{} {} {} {}", quad[0], quad[1], quad[2], quad[3])
}

/// Bit equality of two quads, every NaN equal to every NaN: the recording's
/// text cannot tell one NaN from another.
fn same_quad(got: [f32; 4], want: [f32; 4]) -> bool {
    got.into_iter()
        .zip(want)
        .all(|(g, w)| same_colour_float(g, w))
}

fn same_colour_float(left: f32, right: f32) -> bool {
    (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
}

/// The four values of one `<part>-face<N> after` line. The tool writes them
/// with its own `F` — the harness's .NET round-trip text — and every one of
/// those texts parses back to the exact float it names: .NET's `R` format is
/// round-trippable and Rust's parser is correctly rounded.
fn colour_quad<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 4] {
    let mut quad = [0f32; 4];
    for (index, slot) in quad.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a {what} line has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("a {what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "a {what} line has extra words");
    quad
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

fn colour_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
