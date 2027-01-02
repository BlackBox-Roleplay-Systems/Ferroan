// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q495's identity recording against the pin: `fixtures/script-oracle/identity-getters.txt`,
//! written by `tools/script-oracle` from a real Phlox engine on the Tranquillity pin, replayed
//! here on the Ferroan frame through the region-start path — the entry the production region
//! start runs and the entry the bridge's part owner serves (D39: the frame owns the scene
//! state, and the script thread blocks for the answer while this frame thread answers its own
//! request loop).
//!
//! Five sections, one per scene state the row's oracle names: a solo unlinked prim, the
//! two-prim linkset with the script in the root, the same linkset with the script in the child,
//! the linkset with one avatar seated on the child, and the name and description past their
//! caps. Every case a section's script says is compared byte for byte, in order, on channel 0,
//! and the caps section also compares the part's two stored fields after the run, so the
//! read-back is tied to the store and not only to the script. A sixth test carries what a
//! frame with no viewers cannot: the caps section's eight writes leave one merged
//! `ObjectProperties` block on an open viewer's feed, the pin's
//! `SendPropertiesToAllClients` half of the two setters.
//!
//! The recording is the evidence and this test is the match: nothing here computes an expected
//! answer. The part ids, the names, the descriptions, the creator, the sitter's two names and
//! the script's inventory name are the fixture's own, tied to the constants
//! `tools/script-oracle/Sets/IdentityGetters.cs` pins and asserts, and the case names come from
//! the recording's own said lines.
//!
//! What the recording cannot carry is recorded beside it, not here: the pin orders a group's
//! seated avatars by the order they sat and this section seats one, so the sitter takes index 0
//! either way. `docs/found/Q495.md` carries that, the non-BMP name cut, and the sit-order gap
//! a second sitter would need.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const IDENTITY_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const IDENTITY_WAIT: Duration = Duration::from_secs(30);

/// The ids `tools/script-oracle/Sets/IdentityGetters.cs` pins in the 495
/// block that the fixture's own scene has to carry: the solo prim, the
/// linkset's two prims, the seated avatar, and the creator that is not the
/// owner. The owner is the one every harness shares (`Program.cs`'s `Owner`).
/// The stranger the recording addresses two cases at is a key inside the LSL
/// source, not a scene state, so the fixture does not carry it.
const IDENTITY_OWNER: u128 = 0x0000_0000_0000_0000_0000_0000_0000_2222;
const IDENTITY_SOLO: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0001;
const IDENTITY_ROOT: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0002;
const IDENTITY_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0003;
const IDENTITY_SITTER: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0004;
const IDENTITY_CREATOR: u128 = 0x0000_0000_0000_0000_0000_0000_4950_0005;

/// The rezzed item ids, one per section. The oracle's harness rezzes on a
/// random item and asset pair it never records (`SchedulerHarness.cs`
/// 311-319), so these are this fixture's own; what the recording carries of
/// the item is its name, and that is asserted beside them.
const IDENTITY_ITEM_SOLO: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0001;
const IDENTITY_ITEM_LINKSET: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0002;
const IDENTITY_ITEM_CHILD: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0003;
const IDENTITY_ITEM_SEATED: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0004;
const IDENTITY_ITEM_CAPS: u128 = 0x0000_0000_0000_0000_0000_0000_4951_0005;

/// The names, the descriptions and the sitter's two words the oracle's scene
/// carries. `llGetScriptName` answers the rezzed item's inventory name, which
/// the harness gives every script it rezzes as `script<counter>` over its own
/// sequence and each section rezzes exactly one — so `script1` in all five,
/// which the oracle's run asserts (`IdentityGetters.cs`, `RunIdentityScript`)
/// rather than records, so a harness change fails the run instead of moving a
/// byte of the recording. The fixture carries the same name, because a handler
/// that answered the part's name or a file name would not match.
const IDENTITY_SOLO_NAME: &str = "IdentitySolo";
const IDENTITY_SOLO_DESC: &str = "Solo description, distinct from the root's";
const IDENTITY_ROOT_NAME: &str = "IdentityRoot";
const IDENTITY_ROOT_DESC: &str = "Root description of the two-prim linkset";
const IDENTITY_CHILD_NAME: &str = "IdentityChild";
const IDENTITY_CHILD_DESC: &str = "Child description of the two-prim linkset";
const IDENTITY_SCRIPT_NAME: &str = "script1";
const IDENTITY_SITTER_FIRST: &str = "Ann";
const IDENTITY_SITTER_LAST: &str = "Sitter";

/// Every section's script, in the recording's section order: the name the
/// section line carries and the file the tool wrote beside it. A section the
/// table does not carry, or a file whose hash the recording's `script` line
/// does not match, fails the parse.
const IDENTITY_SCRIPTS: &[(&str, &str)] = &[
    (
        "solo",
        include_str!("../../../../../fixtures/script-oracle/identity-getters.lsl"),
    ),
    (
        "linkset",
        include_str!("../../../../../fixtures/script-oracle/identity-getters-linkset.lsl"),
    ),
    (
        "child",
        include_str!("../../../../../fixtures/script-oracle/identity-getters-child.lsl"),
    ),
    (
        "seated",
        include_str!("../../../../../fixtures/script-oracle/identity-getters-seated.lsl"),
    ),
    (
        "caps",
        include_str!("../../../../../fixtures/script-oracle/identity-getters-caps.lsl"),
    ),
];

/// One parsed section: the script hash its own file has to carry, the part it
/// ran in, every said line's bytes in order, the queue the run left, and — the
/// caps section only — the part's two stored fields as the run left them.
struct IdentitySection {
    name: String,
    script_hash: String,
    prim: Uuid,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
    stored_name: Option<Vec<u8>>,
    stored_desc: Option<Vec<u8>>,
}

/// The recording and its five script files, every tie checked: the digest over
/// the recording, the pin, the engine, the section order against the script
/// table, the script hash per section, and the queue empty in all five.
fn identity_recording() -> Vec<IdentitySection> {
    let text = include_str!("../../../../../fixtures/script-oracle/identity-getters.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/identity-getters.sha256");
    assert_eq!(
        identity_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<IdentitySection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(IDENTITY_PIN),
                    "identity-getters.txt is not the recording at the pin"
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
                    index < IDENTITY_SCRIPTS.len(),
                    "the recording holds a section past the script table: {name}"
                );
                let (script_name, script) = IDENTITY_SCRIPTS[index];
                assert_eq!(
                    script_name, name,
                    "the recording's section order and the script table diverge at {name}"
                );
                sections.push(IdentitySection {
                    name: name.to_owned(),
                    script_hash: identity_sha256(script.as_bytes()),
                    prim: Uuid::nil(),
                    says: Vec::new(),
                    queue: None,
                    stored_name: None,
                    stored_desc: None,
                });
            }
            Some("engine") => {
                let engine = words
                    .next()
                    .unwrap_or_else(|| panic!("an engine line has no name"));
                assert_eq!(
                    engine, "InWorldz.Phlox",
                    "identity-getters.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = current_identity_section(&mut sections);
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
                let section = current_identity_section(&mut sections);
                section.prim = identity_uuid(uuid, "a prim line's key");
                // `at <x> <y> <z>`: the group's position, which no case in this
                // row reads. Checked for shape — three numbers and nothing after
                // — so a line the compare would skip cannot appear.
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
                let bytes = identity_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_identity_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_identity_section(&mut sections).queue = Some(count);
            }
            Some("stored-name") => {
                let bytes = identity_hex_decode(words.next().expect("a stored name has no hex"));
                assert!(words.next().is_none(), "a stored-name line has extra words");
                current_identity_section(&mut sections).stored_name = Some(bytes);
            }
            Some("stored-desc") => {
                let bytes =
                    identity_hex_decode(words.next().expect("a stored description has no hex"));
                assert!(words.next().is_none(), "a stored-desc line has extra words");
                current_identity_section(&mut sections).stored_desc = Some(bytes);
            }
            _ => panic!("unknown line in identity-getters.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        IDENTITY_SCRIPTS.len(),
        "the recording holds {} sections, the script table {}",
        sections.len(),
        IDENTITY_SCRIPTS.len()
    );
    assert_eq!(
        sections.last().expect("a last section").name,
        "caps",
        "the recording's last section is not the caps section"
    );
    for (index, section) in sections.iter().enumerate() {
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
        // Only the caps section carries the part's two stored fields, and it
        // carries both: an empty hex line is still a recorded field, and the
        // fixture's prim starts with a non-empty name and description, so the
        // empty pair says the writes landed rather than saying nothing.
        let last = index + 1 == sections.len();
        if last {
            assert!(
                section.stored_name.is_some() && section.stored_desc.is_some(),
                "the caps section records neither stored field"
            );
        } else {
            assert!(
                section.stored_name.is_none() && section.stored_desc.is_none(),
                "the {} section is not the caps section but carries stored fields",
                section.name
            );
        }
    }
    sections
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_identity_section(sections: &mut [IdentitySection]) -> &mut IdentitySection {
    sections
        .last_mut()
        .expect("an identity-getters.txt line before any section")
}

fn identity_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn identity_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn identity_uuid(text: &str, what: &str) -> Uuid {
    Uuid::parse_str(text)
        .unwrap_or_else(|error| panic!("the recording's {what} is not one: {error}"))
}

/// One section's script source, by the name its section line carries.
fn identity_source(name: &str) -> &'static str {
    IDENTITY_SCRIPTS
        .iter()
        .find(|(section, _)| *section == name)
        .unwrap_or_else(|| panic!("the replay knows no {name} script"))
        .1
}

// ── The fixture ──────────────────────────────────────────────────────────────

/// One stored part for the replay: a blank part carrying the uuid, link number,
/// name, description, owner and creator the oracle's scene gives it, and the
/// rezzed script item under its own id and name. The creator is not the owner,
/// which is what makes `llGetCreator` prove it read the creator field and not
/// the owner's.
fn identity_part(
    uuid: u128,
    link_num: i32,
    name: &str,
    desc: &str,
    item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.link_num = link_num;
    part.name = name.to_owned();
    part.description = desc.to_owned();
    part.owner_id = Uuid::from_u128(IDENTITY_OWNER);
    // `CreatorID` is the pin's text column (`SceneObjectPart.cs`), which
    // `llGetCreator` answers as a key.
    part.creator_id = Uuid::from_u128(IDENTITY_CREATOR).to_string();
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        // The type `llGetScriptName`'s inventory search reads: LSLText, 10.
        row.asset_type = crate::notecard::ASSET_TYPE_LSL_TEXT;
        row.name = IDENTITY_SCRIPT_NAME.to_owned();
        row.owner_id = Uuid::from_u128(IDENTITY_OWNER);
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts. The scene takes the
/// region's own configuration door — `with_object_settings`, whose
/// `collidable_prims` is the `[Startup] collidable_prim` the region reads
/// (`config.rs`'s `collidable_prim` key) — with prims uncollidable, which is
/// the state the pin's recording scene is in: a BasicPhysics TestScene whose
/// parts carry no body the engine branch could dispatch, its seated
/// avatar landing through the base `PhysicsScene.SitAvatar`'s 0
/// (`PhysicsScene.cs` 380–383) and the position fallback (`ScenePresence.cs`
/// 3516). Off means no placed bodies at all — `actor_clamps_scale` refuses
/// every part, so `physics_prims` collects none and the startup sync posts
/// nothing — and the sit route reads the seated section's child as a part
/// with no actor, answering false at 3686–3690 and seating at the fallback,
/// as the pin's run does. The recording and its expected values are untouched,
/// and no test-only switch on `physics_sit_gate` stands in for the scene's
/// configuration.
fn identity_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes, as every other replay in this folder runs it.
fn start_identity_script(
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
    let notes = match rx.recv_timeout(IDENTITY_WAIT) {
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
fn identity_link(feed: &Arc<ViewerFeed>, first: &str, last: &str) -> ViewerLink {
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

/// Seat one viewer on a part, the presence the oracle's
/// `SceneHelpers.AddScenePresence` plus `HandleAgentRequestSit` give
/// (`SeatedAvatarLinkTests.cs` 45-59 does the same three steps and asserts the
/// same `ParentID != 0`). The look's two names are the presence's `Name`,
/// `ScenePresence.cs` 1200-1202 formatting first and last, so the fixture's
/// `AvatarLook` carries the pinned `Ann Sitter` and `llGetLinkName`'s sitter
/// case reads it through the frame's own look.
///
/// The sit lands through the viewer pipeline's `AgentRequestSit` door:
/// `sit_request` runs `FindNextAvailableSitTarget` and `SendSitResponse`
/// (`ScenePresence.cs` 3483-3561) and takes the engine branch, the part
/// carrying no explicit sit target. The branch answers false — the frame's
/// scene places no body (`identity_frame`'s doc), so the part reads as one
/// with no actor at 3686–3690 — and the position fallback (3516) seats, the
/// same answer the pin's BasicPhysics run gives through the base
/// `PhysicsScene.SitAvatar`'s 0. The frame's blank part carries the pin's
/// `SitActiveRange` default of 0, so the range check at 3494-3498 passes and
/// the 10 m check at 3513 is the only distance bound — the pose below sits
/// 1.4 m from the seat, as the pin's test places it. `wait_frames` lets the
/// inbound queue drain before the region start posts, so the seat is on the
/// part before the first case reads it.
fn seat_identity_avatar(frame: &TerrainFrame, on: Uuid) {
    let agent = Uuid::from_u128(IDENTITY_SITTER);
    let feed = frame.new_feed();
    let link = identity_link(&feed, IDENTITY_SITTER_FIRST, IDENTITY_SITTER_LAST);
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([1.0, 1.0, 0.0]));
    // Stage 3 of the pin's login (`SceneHelpers.cs` 546-560): the constructor
    // leaves `IsChildAgent` set at `ScenePresence.cs` 1185 and `CompleteMovement`
    // clears it through `MakeRootAgent` at 1484, so the pose alone seats a child
    // and the sitter below has to be the root the recording's section seats.
    frame.set_child(agent, false).unwrap();
    frame.sit_request(agent, on, [0.0, 0.0, 0.0]).unwrap();
    wait_frames(frame, 1);
}

/// One section's replay: tie the recording's prim line to the fixture's part,
/// run the section's script through the frame, and compare every line. The
/// seated section's avatar goes on before the start, so the run loop's inbound
/// drain (run.rs 344-345, "A call sees every post its caller made before it")
/// applies the seat before the first case reads it.
fn replay_identity_section(
    section: &IdentitySection,
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    seat: Option<Uuid>,
    source: &str,
) {
    if let Some(on) = seat {
        seat_identity_avatar(frame, on);
    }
    assert_eq!(
        section.prim, part,
        "the {} section's prim line names another part",
        section.name
    );
    let (says, notes) = start_identity_script(frame, part, item, source);
    assert_says(&section.name, &says, &section.says);
    assert_says(&format!("{} sink", section.name), &notes, &section.says);
}

// ── The sections ─────────────────────────────────────────────────────────────

/// The solo section: one unlinked prim, its creator not its owner, and every
/// case of the single-prim link table — `llGetLinkNumber` answering 0 for an
/// unlinked prim, `llGetLinkName`'s and `llGetLinkKey`'s root half answering
/// the zero key's text for every number but 0 and `LINK_THIS`, and the two
/// keys the recording addresses at a stranger answering the zero key because
/// the stranger is in no scene.
///
/// The prim carries `LinkNum` 1 and not 0, which is the one field of the
/// fixture the recording does not pin and the one place where carrying more
/// than the recording saw buys a witness. `llGetLinkNumber` is
/// `PrimCount > 1 ? LinkNum : 0` (`LSLSystemAPI.cs` 1847-1848), and a solo
/// prim the pin's own harness rezzes keeps `LinkNum` 0 — so at the recorded
/// scene the guard and a zero `LinkNum` answer the same 0 and the case cannot
/// tell them apart. The pin's test does tell them apart:
/// `LinksetNameNumberBreakTests.cs` 71-77's `AnUnlinkedPrimIsLinkZero` sets
/// `h.Prim.LinkNum = 1` with the comment "what a root keeps after its children
/// are delinked" and asserts 0. This fixture carries that state, so the
/// recorded `linknumber 0` is a witness of the guard and not of the field, and
/// the section still passes — every other line unchanged — which is the check
/// that the extra state moves no answer the pin recorded.
#[test]
fn the_solo_section_matches_the_phlox_recording() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "solo")
        .unwrap_or_else(|| panic!("the recording holds no solo section"));
    let frame = identity_frame(vec![identity_part(
        IDENTITY_SOLO,
        1,
        IDENTITY_SOLO_NAME,
        IDENTITY_SOLO_DESC,
        Some(IDENTITY_ITEM_SOLO),
    )]);
    replay_identity_section(
        section,
        &frame,
        Uuid::from_u128(IDENTITY_SOLO),
        IDENTITY_ITEM_SOLO,
        None,
        identity_source("solo"),
    );
}

/// The linkset section: the two-prim linkset with the script in the root, so
/// the root's half of `llGetLinkName`'s table and `llGetLinkKey`'s
/// `GetLinkParts` selection are both on the record — and `llGetNumberOfPrims`
/// and `llGetObjectPrimCount` agree at 2, no sitter in the group.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "linkset")
        .unwrap_or_else(|| panic!("the recording holds no linkset section"));
    let frame = identity_frame(vec![
        identity_part(
            IDENTITY_ROOT,
            1,
            IDENTITY_ROOT_NAME,
            IDENTITY_ROOT_DESC,
            Some(IDENTITY_ITEM_LINKSET),
        ),
        identity_part(
            IDENTITY_CHILD,
            2,
            IDENTITY_CHILD_NAME,
            IDENTITY_CHILD_DESC,
            None,
        ),
    ]);
    replay_identity_section(
        section,
        &frame,
        Uuid::from_u128(IDENTITY_ROOT),
        IDENTITY_ITEM_LINKSET,
        None,
        identity_source("linkset"),
    );
}

/// The child section: the same linkset with the script in the child, which is
/// what makes `llGetKey`, `llGetObjectName`, `llGetScriptName` and
/// `llGetLinkNumber` prove they read the calling prim and not the root — the
/// child answers its own uuid, its own name, its own link number 2, and the
/// table's child half names the root for 0, `LINK_ROOT` and every negative
/// number. Its `script` case is the one that puts `llGetScriptName`'s
/// calling-part leg on the record: the pin's `GetInventorySelf`
/// (`LSLSystemAPI.cs` 527-555) reads the calling part's own task inventory
/// under the script's item id, and this is the only section whose script is
/// not in the root, so a handler that resolved the item through the group would
/// answer the empty text here while the pin answers `script1`. The solo section
/// is the only other one that calls the name, and its script sits in the root,
/// where both resolutions answer `script1` and neither can tell the two apart.
#[test]
fn the_child_section_matches_the_phlox_recording() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "child")
        .unwrap_or_else(|| panic!("the recording holds no child section"));
    let frame = identity_frame(vec![
        identity_part(
            IDENTITY_ROOT,
            1,
            IDENTITY_ROOT_NAME,
            IDENTITY_ROOT_DESC,
            None,
        ),
        identity_part(
            IDENTITY_CHILD,
            2,
            IDENTITY_CHILD_NAME,
            IDENTITY_CHILD_DESC,
            Some(IDENTITY_ITEM_CHILD),
        ),
    ]);
    replay_identity_section(
        section,
        &frame,
        Uuid::from_u128(IDENTITY_CHILD),
        IDENTITY_ITEM_CHILD,
        None,
        identity_source("child"),
    );
}

/// The seated section: the two-prim linkset with one avatar on the child. The
/// prims plus the sitter are the pin's `LinkCount`, so `llGetNumberOfPrims`
/// answers 3 while `llGetObjectPrimCount` still answers the two prims — the
/// row's one difference between the two counts — the sitter takes link 3, and
/// `llGetLinkKey(LINK_ALL_OTHERS)` answers the zero key because that selector
/// takes one prim and one sitter and the body asks for exactly one target in
/// total. A port that never consulted the sitting list answers 2, the child's
/// key and the zero key's text throughout, so the section tells the two apart
/// on four lines; if the seat does not land here those four redden first.
#[test]
fn the_seated_section_matches_the_phlox_recording() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "seated")
        .unwrap_or_else(|| panic!("the recording holds no seated section"));
    let frame = identity_frame(vec![
        identity_part(
            IDENTITY_ROOT,
            1,
            IDENTITY_ROOT_NAME,
            IDENTITY_ROOT_DESC,
            Some(IDENTITY_ITEM_SEATED),
        ),
        identity_part(
            IDENTITY_CHILD,
            2,
            IDENTITY_CHILD_NAME,
            IDENTITY_CHILD_DESC,
            None,
        ),
    ]);
    replay_identity_section(
        section,
        &frame,
        Uuid::from_u128(IDENTITY_ROOT),
        IDENTITY_ITEM_SEATED,
        Some(Uuid::from_u128(IDENTITY_CHILD)),
        identity_source("seated"),
    );
}

/// The caps section: the name and the description past their caps, written and
/// read back, and the part's two stored fields after the run. The 70 two-byte
/// name case is what pins `CapPrimName`'s count as UTF-16 units and not bytes
/// (`LSLSystemAPI.cs` 1821-1825 counts `string.Length`; a byte cut answers 31
/// characters), and the 126-byte-plus-split case pins the description's
/// whole-character drop (1832-1840).
#[test]
fn the_caps_section_matches_the_phlox_recording() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "caps")
        .unwrap_or_else(|| panic!("the recording holds no caps section"));
    let frame = identity_frame(vec![identity_part(
        IDENTITY_SOLO,
        0,
        IDENTITY_SOLO_NAME,
        IDENTITY_SOLO_DESC,
        Some(IDENTITY_ITEM_CAPS),
    )]);
    replay_identity_section(
        section,
        &frame,
        Uuid::from_u128(IDENTITY_SOLO),
        IDENTITY_ITEM_CAPS,
        None,
        identity_source("caps"),
    );

    // The two stored fields, read through the frame's own stored scene so the
    // compare is against what the write landed and not against what the script
    // said it wrote.
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(IDENTITY_SOLO))
        .unwrap_or_else(|| panic!("no live part carries the caps section's part"));
    let part = frame
        .objects
        .script_part(local)
        .expect("the caps section's part is live");
    let recorded_name = section
        .stored_name
        .as_ref()
        .expect("the caps section records the stored name");
    let recorded_desc = section
        .stored_desc
        .as_ref()
        .expect("the caps section records the stored description");
    assert_eq!(
        part.name.as_bytes(),
        recorded_name.as_slice(),
        "the stored name is not what the pin's run left"
    );
    assert_eq!(
        part.description.as_bytes(),
        recorded_desc.as_slice(),
        "the stored description is not what the pin's run left"
    );
}

/// The two setters' viewer half, which the caps section's own replay cannot
/// see: a frame with no viewers walks an empty order in `offer_properties_all`,
/// so the stored-field compare above would pass with the push dropped.
///
/// `llSetObjectName` (`LSLSystemAPI.cs` 1798-1804) and `llSetObjectDesc`
/// (1807-1813) both end with `SendPropertiesToAllClients`, the push the comment
/// at 1796-1797 explains — the name rides the full `ObjectProperties` reply
/// (`LLClientView.cs` 6381, 6384), so a viewer that is not pushed keeps what it
/// had at its last select — and Ferroan's half of it is the write effect's
/// second element. Both edits return `(0, true, true)` (`stored_scene.rs`
/// 6076-6087), `offer_script_effect` turns the second element into
/// `offer_properties_all` (`frame.rs` 23716-23718) and that walks the open
/// viewers' feeds (23724-23734). This test attaches one and drains it, the
/// shape Q506's `text_replay.rs` 1005-1054 gives the touch and sit labels.
///
/// What it witnesses is the push and its addressing: one merged properties block
/// for the part the script wrote, carrying that part's id and the two fields the
/// recording's `stored-name` and `stored-desc` hold after the run. Both are
/// empty, because the section's last three writes clear them, so the block's
/// text is not the witness here — the caps section's read-back against the store
/// is, and Q506's label test is the one that carries non-empty text at the wire.
/// What the block adds is that a viewer hears the writes at all: drop the second
/// element of **both** edits' effects and this drain comes back empty. Dropping
/// it from one edit alone does not, and that is the queue's doing and not a gap
/// in the test — `PropertyQueue` keys on the local id, so the section's five name
/// writes and three description writes fill one slot and one block carries
/// whichever setter enqueued last. The mutation that reddens this test is the
/// pair; each edit's stored half is witnessed by the caps section, which compares
/// both fields' values after the run.
///
/// The viewer is the block's seated-avatar id and this frame seats nobody, so no
/// case in the caps script reads it; the stranger the two address cases name
/// (…49500006) stays a stranger, because a viewer is a presence and not a part.
#[test]
fn an_open_viewer_hears_the_two_setters() {
    let sections = identity_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "caps")
        .unwrap_or_else(|| panic!("the recording holds no caps section"));
    let frame = identity_frame(vec![identity_part(
        IDENTITY_SOLO,
        0,
        IDENTITY_SOLO_NAME,
        IDENTITY_SOLO_DESC,
        Some(IDENTITY_ITEM_CAPS),
    )]);
    let agent = Uuid::from_u128(IDENTITY_SITTER);
    let feed = frame.new_feed();
    frame
        .attach(
            agent,
            identity_link(&feed, IDENTITY_SITTER_FIRST, IDENTITY_SITTER_LAST),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    login(&frame, agent, pose_at([1.0, 1.0, 0.0]));
    // The login's own traffic runs over the frames after the reply; let it land
    // and clear it, so the drain below holds the setters' traffic alone.
    wait_frames(&frame, 6);
    let _ = feed.drain_properties(10_000);

    let _ = start_identity_script(
        &frame,
        Uuid::from_u128(IDENTITY_SOLO),
        IDENTITY_ITEM_CAPS,
        identity_source("caps"),
    );

    let drained = feed.drain_properties(10_000);
    assert_eq!(
        drained.objects.len(),
        1,
        "the section's eight writes leave one merged properties reply for the part, and it is not zero: the write effect's push is what puts it there"
    );
    let mut reader = ferroan_protocol::Reader::new(&drained.objects[0]);
    let block = ferroan_protocol::msgs::object_properties::ObjectData::decode(&mut reader)
        .expect("an object properties block");
    assert_eq!(
        block.object_id,
        Uuid::from_u128(IDENTITY_SOLO),
        "the reply names another part than the one the script wrote"
    );
    // Both fields are empty in this section's final state, so the wire form is
    // the stored form; a non-empty field would carry the NUL terminator
    // `limited_text` appends, as Q506's `wire_label` records.
    assert_eq!(
        block.name,
        section
            .stored_name
            .as_ref()
            .expect("the caps section records the stored name")
            .as_slice(),
        "the pushed name is not what the run left stored"
    );
    assert_eq!(
        block.description,
        section
            .stored_desc
            .as_ref()
            .expect("the caps section records the stored description")
            .as_slice(),
        "the pushed description is not what the run left stored"
    );
}
