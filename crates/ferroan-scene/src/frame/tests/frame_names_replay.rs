// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q484a's names recording against the pin: `fixtures/script-oracle/frame-names.txt`,
//! written by `tools/script-oracle` from a real Phlox engine on the Tranquillity pin, replayed
//! here on the Ferroan frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39: the frame owns the scene
//! state, and the script thread blocks for the answer while this frame thread answers its own
//! request loop).
//!
//! Three sections, one per scene state the row's oracle names: a present root avatar beside the
//! script's own prim, a child agent in the same prim's scene, and a two-prim linkset with no
//! avatar in it. Every case a section's script says is compared byte for byte, in order, on
//! channel 0, and the three sections together carry the five keys the row's three bodies answer
//! differently for — the resident, the script's own part, the zero key, a text that is not a
//! UUID and a key in no scene at all.
//!
//! The recording is the evidence and this test is the match: nothing here computes an expected
//! answer. The part ids, the part names, the two residents' two words and the script's item ids
//! are the fixture's own, tied to the constants `tools/script-oracle/Sets/FrameNames.cs` pins
//! and asserts, and the case names come from the recording's own said lines.
//!
//! What the recording cannot carry is recorded beside it, not here: the pin's `llGetDisplayName`
//! answers the region's `IDisplayNameModule` where it has one and no harness in the tool
//! registers one, so all three sections carry the module-absent branch — the presence name —
//! which is the branch Ferroan answers.
//! `docs/decisions/D-Q484a-the-display-name-answer-is-the-presence-name.md` and
//! `docs/found/Q484a.md` carry that, and with it the two requests and `llName2Key`, which reach
//! the account service and are Q484b's.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const FRAME_NAMES_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const FRAME_NAMES_WAIT: Duration = Duration::from_secs(30);

/// The ids `tools/script-oracle/Sets/FrameNames.cs` pins in the 484 block that
/// the fixture's own scenes have to carry: the present resident, the child, the
/// prim the script runs in, and the linkset's two prims. The oracle pins one
/// more, `00000000-0000-0000-0000-000048400006`, the stranger the present
/// section addresses; this fixture carries no key for it, which is the state
/// the section's three `*_stranger` lines record, and a fixture that seated one
/// would answer a name where the pin answered the empty string. The owner is
/// the one every harness shares (`Program.cs`'s `Owner`).
const FRAME_NAMES_OWNER: u128 = 0x0000_0000_0000_0000_0000_0000_0000_2222;
const FRAME_NAMES_PRESENT: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0001;
const FRAME_NAMES_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0002;
const FRAME_NAMES_PRIM: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0003;
const FRAME_NAMES_OBJ_ROOT: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0004;
const FRAME_NAMES_OBJ_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4840_0005;

/// The rezzed item ids, one per section. The oracle's harness rezzes on a
/// random item and asset pair it never records (`SchedulerHarness.cs`
/// 311-319), so these are this fixture's own; the four lines of this recording
/// carry none of them, because none of the three names reads the script's item.
const FRAME_NAMES_ITEM_PRESENT: u128 = 0x0000_0000_0000_0000_0000_0000_4841_0001;
const FRAME_NAMES_ITEM_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4841_0002;
const FRAME_NAMES_ITEM_OBJECT: u128 = 0x0000_0000_0000_0000_0000_0000_4841_0003;

/// The two residents' two words and the three part names the oracle's scenes
/// carry. `ScenePresence.Name` is `"{0} {1}"` over the circuit data's first and
/// last (`ScenePresence.cs` 1200-1202), so the fixture's `AvatarLook` carries
/// the same two words and [`Scene::presence_name`] formats them the same way.
const FRAME_NAMES_PRESENT_FIRST: &str = "Nora";
const FRAME_NAMES_PRESENT_LAST: &str = "Present";
const FRAME_NAMES_CHILD_FIRST: &str = "Cal";
const FRAME_NAMES_CHILD_LAST: &str = "Child";
const FRAME_NAMES_PRIM_NAME: &str = "NamesPrim";
const FRAME_NAMES_OBJ_ROOT_NAME: &str = "NamesObjectRoot";
const FRAME_NAMES_OBJ_CHILD_NAME: &str = "NamesObjectChild";

/// Every section's script, in the recording's section order: the name the
/// section line carries and the file the tool wrote beside it. A section the
/// table does not carry, or a file whose hash the recording's `script` line
/// does not match, fails the parse.
const FRAME_NAMES_SCRIPTS: &[(&str, &str)] = &[
    (
        "present",
        include_str!("../../../../../fixtures/script-oracle/frame-names.lsl"),
    ),
    (
        "child",
        include_str!("../../../../../fixtures/script-oracle/frame-names-child.lsl"),
    ),
    (
        "object",
        include_str!("../../../../../fixtures/script-oracle/frame-names-object.lsl"),
    ),
];

/// One parsed section: the script hash its own file has to carry, the part the
/// script ran in, and every said line's bytes in order.
struct FrameSection {
    name: String,
    script_hash: String,
    prim: Uuid,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// The recording and its three script files, every tie checked: the digest over
/// the recording, the pin, the engine, the section order against the script
/// table, the script hash per section, and the queue empty in all three.
fn frame_names_recording() -> Vec<FrameSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/frame-names.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/frame-names.sha256");
    assert_eq!(
        frame_names_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<FrameSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(FRAME_NAMES_PIN),
                    "frame-names.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                // The table and the recording run the sections in one order:
                // the section's index into it is the name's, and a name the
                // table does not carry at that position fails the parse.
                let index = sections.len();
                assert!(
                    index < FRAME_NAMES_SCRIPTS.len(),
                    "the recording holds a section past the script table: {name}"
                );
                let (script_name, script) = FRAME_NAMES_SCRIPTS[index];
                assert_eq!(
                    script_name, name,
                    "the recording's section order and the script table diverge at {name}"
                );
                sections.push(FrameSection {
                    name: name.to_owned(),
                    script_hash: frame_names_sha256(script.as_bytes()),
                    prim: Uuid::nil(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                let engine = words
                    .next()
                    .unwrap_or_else(|| panic!("an engine line has no name"));
                assert_eq!(
                    engine, "InWorldz.Phlox",
                    "frame-names.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = current_frame_section(&mut sections);
                assert_eq!(
                    section.script_hash, hash,
                    "the {} section is not the recording of its script file",
                    section.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("prim") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no key"));
                let section = current_frame_section(&mut sections);
                section.prim = frame_names_uuid(uuid, "a prim line's key");
                // `at <x> <y> <z>`: the group's position, which none of the
                // three names reads. Checked for shape — three numbers and
                // nothing after — so a line the compare would skip cannot
                // appear.
                let at = words
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no position"));
                assert_eq!(at, "at", "a prim line's position moved");
                let mut numbers = 0;
                for value in words.by_ref() {
                    value.parse::<f32>().unwrap_or_else(|error| {
                        panic!("a prim line's position is not a number: {error}")
                    });
                    numbers += 1;
                }
                assert_eq!(numbers, 3, "a prim line's position is not three numbers");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = frame_names_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_frame_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_frame_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in frame-names.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        FRAME_NAMES_SCRIPTS.len(),
        "the recording holds {} sections, the script table {}",
        sections.len(),
        FRAME_NAMES_SCRIPTS.len()
    );
    for section in &sections {
        assert!(
            !section.prim.is_nil(),
            "the {} section records no prim",
            section.name
        );
        assert!(
            !section.says.is_empty(),
            "the {} section recorded no said lines",
            section.name
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
    }
    sections
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_frame_section(sections: &mut [FrameSection]) -> &mut FrameSection {
    sections
        .last_mut()
        .expect("a frame-names.txt line before any section")
}

fn frame_names_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn frame_names_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn frame_names_uuid(text: &str, what: &str) -> Uuid {
    Uuid::parse_str(text)
        .unwrap_or_else(|error| panic!("the recording's {what} is not one: {error}"))
}

/// One section's script source, by the name its section line carries.
fn frame_names_source(name: &str) -> &'static str {
    FRAME_NAMES_SCRIPTS
        .iter()
        .find(|(section, _)| *section == name)
        .unwrap_or_else(|| panic!("the replay knows no {name} script"))
        .1
}

// ── The fixture ──────────────────────────────────────────────────────────────

/// One stored part for the replay: a blank part carrying the uuid, link number
/// and name the oracle's scene gives it. None of the three names reads the
/// part's owner, creator or description, so the fixture carries none.
fn frame_names_part(uuid: u128, link_num: i32, name: &str, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.link_num = link_num;
    part.name = name.to_owned();
    part.owner_id = Uuid::from_u128(FRAME_NAMES_OWNER);
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = crate::notecard::ASSET_TYPE_LSL_TEXT;
        row.name = "script1".to_owned();
        row.owner_id = Uuid::from_u128(FRAME_NAMES_OWNER);
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts.
fn frame_names_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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
/// and the sink's notes, as every other replay in this folder runs it.
fn start_frame_names_script(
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
    let notes = match rx.recv_timeout(FRAME_NAMES_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// Every said line against the recording, byte for byte: the text, the channel
/// and the order are all the pin's.
fn assert_says(what: &str, got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, 0,
            "the {what} line {index} did not say on channel 0"
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The viewer link the frame's attach takes: this feed, the seeds flag and the
/// open circuit the pipeline needs, and the look whose two words are the
/// presence's `Name`, `ScenePresence.cs` 1200-1202 formatting first and last.
fn frame_names_link(feed: &Arc<ViewerFeed>, first: &str, last: &str) -> ViewerLink {
    ViewerLink {
        feed: Arc::clone(feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    }
}

/// One resident in the frame's presence map, root or child, from the pinned
/// key and the pinned two words. `SceneHelpers.AddScenePresence`'s
/// `CompleteMovement` (`SceneHelpers.cs` 557-558) is what makes the pin's
/// presence a root, and `AddChildScenePresence` (591-598) stops short of it, so
/// the child half of this fixture is the same calls plus the frame's own
/// child mark — the state `ScenePresence.IsChildAgent` carries at the pin
/// (`ScenePresence.cs` 1185, cleared by `MakeRootAgent` at 1484).
///
/// The root half has to write the mark too. `post_login` is the stage before
/// `CompleteMovement`: the constructor sets the flag at 1185 and nothing clears
/// it until `MakeRootAgent` does at 1484, so a presence the frame holds between
/// the two is a child, and the login pose alone leaves this fixture's resident
/// one. Stage 3 is what this helper reaches for.
fn seat_frame_names_resident(frame: &TerrainFrame, agent: u128, first: &str, last: &str) {
    let agent = Uuid::from_u128(agent);
    let feed = frame.new_feed();
    let link = frame_names_link(&feed, first, last);
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([14.5, 40.0, 23.0]));
    wait_frames(frame, 1);
    frame.set_child(agent, false).unwrap();
    wait_frames(frame, 2);
}

/// The child mark the frame holds for one agent, or `None` where the region
/// holds no such presence. Read back through the one public reader that answers
/// it — `TerrainFrame::seated` (`frame.rs` 6788), whose `Seat` document names
/// tests as one of its two readers and `child` as the child-agent flag — and
/// written by `set_child`'s inbound post, which `apply_inbound`'s Child arm
/// applies (`frame/inbound.rs` 644-651, the pin's provisional `IsChildAgent` at
/// `EntityTransferModule.cs` 1418).
///
/// The two sections each assert their own half of this, because neither can get
/// it from the bytes: none of the three bodies tests the flag, so a root
/// presence answers the same names and the comparison alone cannot tell a child
/// section from a root one. The oracle asserts both halves before it records —
/// `Require(child.IsChildAgent, "the child presence is a root agent")` at
/// `Sets/FrameNames.cs` 238 and `Require(!resident.IsChildAgent, …)` at 218-220
/// — and a replay that read neither would stay green on a `set_child` that was
/// staged and never applied by the inbound drain.
fn frame_names_child_mark(frame: &TerrainFrame, agent: u128) -> Option<bool> {
    frame
        .seated(Uuid::from_u128(agent))
        .unwrap()
        .blocking_wait()
        .unwrap()
        .map(|seat| seat.child)
}

/// The child resident: the same attach and login, then the frame's child mark,
/// which is the state the pin's `AddChildScenePresence` leaves the presence in.
/// The mark is read back here, before any script starts, so the section below
/// compares a presence the region really holds as a child.
fn seat_frame_names_child(frame: &TerrainFrame, agent: u128, first: &str, last: &str) {
    seat_frame_names_resident(frame, agent, first, last);
    frame.set_child(Uuid::from_u128(agent), true).unwrap();
    wait_frames(frame, 2);
    assert_eq!(
        frame_names_child_mark(frame, agent),
        Some(true),
        "the child section's resident is not marked a child after the inbound \
         drain, so the section compares a root presence and proves nothing \
         about a child; `None` is the region holding no such presence at all"
    );
}

/// One section's replay: tie the recording's prim line to the fixture's part,
/// run the section's script through the frame, and compare every line. The
/// residents go on before the start, so the run loop's inbound drain applies
/// the seat and the child mark before the first case reads them.
fn replay_frame_names_section(
    section: &FrameSection,
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
) {
    assert_eq!(
        section.prim, part,
        "the {} section's prim line names another part",
        section.name
    );
    let (says, notes) = start_frame_names_script(frame, part, item, source);
    assert_says(&section.name, &says, &section.says);
    assert_says(&format!("{} sink", section.name), &notes, &section.says);
}

// ── The sections ─────────────────────────────────────────────────────────────

/// The present section: a root avatar in the region and the prim the script
/// runs in, and the five keys the three bodies answer for — the resident, the
/// script's own part, the zero key, a text that is not a UUID and a key in no
/// scene at all.
///
/// This is the one section that tells `llKey2Name`'s part leg (4314-4315) from
/// the other two names' absence of one: `key2name_self` answers the part's
/// stored name where `username_self` and `displayname_self` answer the empty
/// string, and the three degenerate keys answer the empty string for all three
/// — 4307, 4882 and 4896's parse-and-zero arm and 4317, 4884 and 4897's
/// no-presence arm agreeing on the bytes while disagreeing on which arm
/// produced them.
#[test]
fn the_present_section_matches_the_phlox_recording() {
    let sections = frame_names_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "present")
        .unwrap_or_else(|| panic!("the recording holds no present section"));
    let frame = frame_names_frame(vec![frame_names_part(
        FRAME_NAMES_PRIM,
        1,
        FRAME_NAMES_PRIM_NAME,
        Some(FRAME_NAMES_ITEM_PRESENT),
    )]);
    seat_frame_names_resident(
        &frame,
        FRAME_NAMES_PRESENT,
        FRAME_NAMES_PRESENT_FIRST,
        FRAME_NAMES_PRESENT_LAST,
    );
    // The other half of the pair the oracle asserts at 218-220: this section's
    // resident is a root, so the two avatar sections differ on the state they
    // were recorded in and not only on the bytes the three bodies answer.
    assert_eq!(
        frame_names_child_mark(&frame, FRAME_NAMES_PRESENT),
        Some(false),
        "the present section's resident is marked a child, so the section \
         records a child where the pin's was a root; `None` is the region \
         holding no such presence at all"
    );
    // The stranger key is in no scene here and the fixture places none for it:
    // the recording's three `*_stranger` lines are the witness, and a fixture
    // that seated the stranger would answer a name where the pin answered the
    // empty string and fail the compare below.
    replay_frame_names_section(
        section,
        &frame,
        Uuid::from_u128(FRAME_NAMES_PRIM),
        FRAME_NAMES_ITEM_PRESENT,
        frame_names_source("present"),
    );
}

/// The child section: the same prim with a child agent in the region instead of
/// a root one. None of the three bodies tests `IsChildAgent` — only Q484b's
/// `llRequestUsername` does, at 4910 — so all three answer the child's name,
/// which is the body's own claim at 4875-4877 ("an avatar the region holds,
/// root or child") and `SceneGraph.GetScenePresence`'s read of the region-wide
/// presence map (`SceneGraph.cs` 995-1013). The part leg is still here, so a
/// handler that answered the part's name for a presence, or the empty string
/// for a child, fails on its own line.
#[test]
fn the_child_section_matches_the_phlox_recording() {
    let sections = frame_names_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "child")
        .unwrap_or_else(|| panic!("the recording holds no child section"));
    let frame = frame_names_frame(vec![frame_names_part(
        FRAME_NAMES_PRIM,
        1,
        FRAME_NAMES_PRIM_NAME,
        Some(FRAME_NAMES_ITEM_CHILD),
    )]);
    seat_frame_names_child(
        &frame,
        FRAME_NAMES_CHILD,
        FRAME_NAMES_CHILD_FIRST,
        FRAME_NAMES_CHILD_LAST,
    );
    replay_frame_names_section(
        section,
        &frame,
        Uuid::from_u128(FRAME_NAMES_PRIM),
        FRAME_NAMES_ITEM_CHILD,
        frame_names_source("child"),
    );
}

/// The object section: a two-prim linkset and no avatar in it, the script in
/// the root. Both parts answer `llKey2Name` and neither answers the other two
/// names — `SceneGraph.GetSceneObjectPart` resolves through the scene-wide part
/// map and answers a part whose parent group is neither null nor deleted
/// (`SceneGraph.cs` 1316-1335), root or child alike, while the presence leg of
/// all three bodies finds nothing.
#[test]
fn the_object_section_matches_the_phlox_recording() {
    let sections = frame_names_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "object")
        .unwrap_or_else(|| panic!("the recording holds no object section"));
    let frame = frame_names_frame(vec![
        frame_names_part(
            FRAME_NAMES_OBJ_ROOT,
            1,
            FRAME_NAMES_OBJ_ROOT_NAME,
            Some(FRAME_NAMES_ITEM_OBJECT),
        ),
        frame_names_part(FRAME_NAMES_OBJ_CHILD, 2, FRAME_NAMES_OBJ_CHILD_NAME, None),
    ]);
    // No resident is seated here, and the fixture seats none: the recording's
    // six lines are the witness, two part names for `llKey2Name` — one per prim
    // of the linkset — and four empty strings for the two names that reach the
    // presence map alone, two keys each.
    replay_frame_names_section(
        section,
        &frame,
        Uuid::from_u128(FRAME_NAMES_OBJ_ROOT),
        FRAME_NAMES_ITEM_OBJECT,
        frame_names_source("object"),
    );
}
