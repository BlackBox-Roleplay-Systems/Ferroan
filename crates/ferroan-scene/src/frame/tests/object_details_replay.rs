// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q496's object-details, permission-mask and bounds recording against the
//! pin: `fixtures/script-oracle/objectdetails.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while this frame thread answers its own request
//! loop).
//!
//! The recording holds seven sections, one per scene state: every matchable
//! `llGetObjectDetails` code on a solo prim, the same on a linkset child, an
//! avatar's, and the four `llSetObjectPermMask` god-function gate
//! configurations. Every case's answer is the pin's exact text (the script's
//! own F, V and R functions — sign, 24-bit significand, power of two — and for
//! a list element its five total reads), said with `llSay` on channel 0, so an
//! answer one ulp off, a wrong mask field, one code answered with another
//! code's value, a parameter that should have been skipped and one that should
//! not, all fail the compare byte for byte.
//!
//! The four script-accounting codes the row's split moved to Q772 — 9, 11, 12
//! and 10001 — are on the recording's own `excluded` line and are not asked
//! for; the parse below asserts that line, so a recording that dropped it, or
//! one that asked for any of the four, fails here. Code 10 is asked for and
//! answered.
//!
//! The rules the recording cannot carry are tested beside the replay: the gone
//! part's null-host answers on all five functions, the gate's refusals in the
//! pin's order, the per-part mask read a linkset child answers, the group's
//! root read by the three identity codes when the child diverges from it, the
//! .NET whitespace set the parameter parser trims, and the two keys the pin
//! refuses outright.
//!
//! `objectdetails.lsl` and its three siblings are the sections' scripts and
//! `objectdetails-cases.txt` the section, name and expression of every case;
//! the recording's own `script` lines tie each section to its file, and
//! `objectdetails.sha256` covers the recording.

use super::*;
use crate::client_flags::ViewerPermissions;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const DETAILS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const DETAILS_WAIT: Duration = Duration::from_secs(30);

/// The keys the oracle places (ObjectDetails.cs): the script's own part in
/// every section but the linkset, the owner every part carries, the avatar the
/// avatar section seats, and the linkset's root and child.
const DETAILS_OBJECT: u128 = 0x1111;
const DETAILS_OWNER: u128 = 0x2222;
const DETAILS_AVATAR: u128 = 0x5555;
const DETAILS_ROOT: u128 = 0x6666;
const DETAILS_CHILD: u128 = 0x7777;

/// One running LSL item per section's part, so the section's
/// `OBJECT_TOTAL_SCRIPT_COUNT` is the one script the oracle rezzed.
const DETAILS_ITEM_OBJECT: u128 = 0x4960_0001;
const DETAILS_ITEM_LINKSET: u128 = 0x4960_0002;
const DETAILS_ITEM_AVATAR: u128 = 0x4960_0003;
const DETAILS_ITEM_GATE: u128 = 0x4960_0004;

/// The owner's key as text. The pin's part constructor sets `RezzerID`,
/// `LastOwnerID`, `CreatorID` and `OwnerID` to it at once
/// (`SceneObjectPart.cs` 486), so `OBJECT_OWNER` and `OBJECT_LAST_OWNER_ID`
/// answer it, and `OBJECT_CREATOR` answers the creator identification's head,
/// which is the same key.
const DETAILS_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000002222";

/// `PrimAt` (`tools/script-oracle/Program.cs` 30), the position every
/// section places its part at.
const DETAILS_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// `DetailsScale`, `DetailsChildScale` and `DetailsChildOffset`
/// (ObjectDetails.cs).
const DETAILS_SCALE: [f32; 3] = [2.0, 0.5, 1.25];
const DETAILS_CHILD_SCALE: [f32; 3] = [0.5, 2.0, 1.0];
const DETAILS_CHILD_OFFSET: [f32; 3] = [1.5, -0.75, 0.25];

/// The child's turn (ObjectDetails.cs): the 120-degree turn about
/// (1, 1, 1), whose every product is exact in binary, so the matrix both sides
/// build from it is the same axis permutation and the group's box swaps the
/// child's extents. A quarter turn about Z would put an irrational sine and
/// cosine on both sides of the compare.
const DETAILS_CHILD_ROTATION: [f32; 4] = [0.5, 0.5, 0.5, 0.5];

/// The root's own turn (ObjectDetails.cs): the 180-degree turn about X, which
/// does not commute with the child's 120-degree turn about (1, 1, 1).
/// `SceneObjectGroup.GetBoundingBox` never reads it — a linkset is measured in
/// the root's frame — while `GetAxisAlignedBoundingBoxRaw`, which
/// `coalesced.rs`'s `linkset_bounds` ports, composes it with the child's and
/// takes world positions, so an unturned root leaves the two answering the same
/// box and a recording could not tell them apart. Turned, the pin's box is
/// unchanged, the other's moves, and the child's `OBJECT_POS` and `OBJECT_ROT`
/// move with it. The root's turn has to differ from the child's: two parts
/// carrying one quaternion compose to the same product either way round, so
/// `OBJECT_ROT` would record a value that pins no order.
const DETAILS_ROOT_ROTATION: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

/// The two `PrimFlags` bits the linkset section sets, one on each part
/// (ObjectDetails.cs): `PrimFlags.Phantom` on the root and
/// `PrimFlags.TemporaryOnRez` on the child, the values `stored_scene.rs` 81
/// and 86 carry with the pin's own names beside them. `OBJECT_PHANTOM` and
/// `OBJECT_TEMP_ON_REZ` read the group's **root** bits — `IsPhantom`
/// (`SceneObjectGroup.cs` 498-501) and `IsTemporary` (523-526), each
/// `RootPart.Flags & …` — while the section's script asks about the child, so
/// the two answers are 1 and 0 and a reader of the addressed part's own bits
/// answers 0 and 1. The object section's prim carries neither and answers 0 and
/// 0, which is why the pair has to be set here and not only there.
const FLAG_PHANTOM: u32 = 0x0000_0400;
const FLAG_TEMPORARY_ON_REZ: u32 = 0x2000_0000;

/// `AvatarAt`, `AvatarHeight` and the SHAPE_MALE slot (ObjectDetails.cs). The
/// height is not the pin's 1.8 fallback, so a Ferroan box built from the
/// fallback is wrong by construction; the slot is non-zero, so the avatar's
/// `OBJECT_BODY_SHAPE_TYPE` is 1 and not the 0 a default appearance gives.
/// `DETAILS_SHAPE_MALE` is the pin enum's index and not a free copy: the
/// recording carries the slot the oracle set (`avatar-shape-male-slot`), and
/// the parse below asserts this constant and the frame handler's
/// `VP_SHAPE_MALE` against it. The recorded value alone would not tie the
/// two — the look is built at this constant and the handler reads at the
/// other — so an index that disagrees with `AvatarAppearance.VPElement.SHAPE_MALE`
/// matches the whole replay while production reads the wrong byte of a real
/// appearance.
const DETAILS_AVATAR_AT: [f32; 3] = [30.0, 30.0, 25.0];
const DETAILS_AVATAR_HEIGHT: f32 = 1.93;
const DETAILS_SHAPE_MALE: usize = 31;

/// The five masks the oracle sets, each a different value, so a read of the
/// wrong field answers different text (ObjectDetails.cs `AddDetailsPrim`).
const MASK_BASE: u32 = 0x0000_00FF;
const MASK_OWNER: u32 = 0x0000_01DF;
const MASK_GROUP: u32 = 0x0000_0AFE;
const MASK_EVERYONE: u32 = 0x0000_0D07;
const MASK_NEXT: u32 = 0x0000_EFEF;

/// The linkset's two owner masks, and the gate sections' next-owner mask
/// before the set (ObjectDetails.cs).
const MASK_LINKSET_ROOT: u32 = 0x0000_EFEF;
const MASK_LINKSET_CHILD: u32 = 0x0000_0AFE;
const MASK_GATE_BEFORE: u32 = 0xFFFF_FFFF;

/// The child's next-owner mask once the link is made. The oracle sets every
/// part's to `MASK_NEXT`, but the pin's link clones a child's four masks from
/// the root against the child's own base mask (`SceneObjectPart.cs`
/// 4883-4900, `ClonePermissions`), so the child answers `MASK_NEXT & MASK_BASE`
/// — the 239 the recording's linkset `mask_next` line carries. Ferroan folds
/// the same four the same way (`prim_flags.rs` 560-565, `adjust_children`);
/// this replay builds the group directly rather than through the link path, so
/// it stores the folded value the recording names instead of recomputing it.
const MASK_LINKSET_CHILD_NEXT: u32 = 0x0000_00EF;

/// The four codes the row's split moved to Q772, as the recording's own
/// `excluded` line names them.
const DETAILS_EXCLUDED: [i32; 4] = [9, 11, 12, 10001];

/// The seven section names, in the order the oracle runs them.
const DETAILS_SECTIONS: [&str; 7] = [
    "object",
    "linkset",
    "avatar",
    "gate_off",
    "gate_on_administrator",
    "gate_on_not_administrator",
    "phlox_overrides_yengine",
];

/// One recorded section: its said bytes in case order, the queue the run
/// left, and the state lines the section carries beside them.
struct DetailsSection {
    name: String,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
    prim_at: Option<[f32; 3]>,
    root_mask: Option<u32>,
    child_mask: Option<u32>,
    avatar_height: Option<f32>,
    avatar_shape_male: Option<u8>,
    avatar_shape_male_slot: Option<usize>,
    administrator: Option<bool>,
    next_owner_mask: Option<u32>,
    owner: Option<String>,
}

impl DetailsSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            says: Vec::new(),
            queue: None,
            prim_at: None,
            root_mask: None,
            child_mask: None,
            avatar_height: None,
            avatar_shape_male: None,
            avatar_shape_male_slot: None,
            administrator: None,
            next_owner_mask: None,
            owner: None,
        }
    }
}

/// The recording and its five input files, every tie checked: the digest over
/// the recording, the pin, the engine, each section's script hash against the
/// file its name maps to, the exclusion line, and the shape — seven sections
/// in the order the oracle runs them, one said line per case per section and
/// an empty queue.
struct DetailsRecording {
    sections: Vec<DetailsSection>,
}

impl DetailsRecording {
    fn section(&self, name: &str) -> &DetailsSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// Each section's script. The four gate sections share one, as the oracle
/// builds them.
fn section_script(name: &str) -> &'static str {
    match name {
        "object" => include_str!("../../../../../fixtures/script-oracle/objectdetails.lsl"),
        "linkset" => {
            include_str!("../../../../../fixtures/script-oracle/objectdetails-linkset.lsl")
        }
        "avatar" => include_str!("../../../../../fixtures/script-oracle/objectdetails-avatar.lsl"),
        "gate_off"
        | "gate_on_administrator"
        | "gate_on_not_administrator"
        | "phlox_overrides_yengine" => {
            include_str!("../../../../../fixtures/script-oracle/objectdetails-gate.lsl")
        }
        other => panic!("the recording holds a section {other} the oracle does not run"),
    }
}

/// One section's cases, from the shared case list, in list order. The four
/// gate sections share one case list entry, as they share one script.
fn section_cases(name: &str) -> Vec<(String, String)> {
    let text = include_str!("../../../../../fixtures/script-oracle/objectdetails-cases.txt");
    let wanted = case_section(name);
    text.lines()
        .filter_map(|line| {
            let (section, rest) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            let (case, expr) = rest
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no second tab: {line}"));
            (section == wanted).then(|| (case.to_owned(), expr.to_owned()))
        })
        .collect()
}

/// The case list's section key for a recording section: the four gate
/// configurations run one script and one case list.
fn case_section(name: &str) -> &str {
    match name {
        "gate_off"
        | "gate_on_administrator"
        | "gate_on_not_administrator"
        | "phlox_overrides_yengine" => "gate",
        other => other,
    }
}

fn details_recording() -> DetailsRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/objectdetails.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/objectdetails.sha256");
    assert_eq!(
        details_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<DetailsSection> = Vec::new();
    let mut excluded: Option<Vec<i32>> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(DETAILS_PIN),
                    "objectdetails.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("excluded") => {
                let codes: Vec<i32> = words
                    .map(|word| {
                        word.parse()
                            .unwrap_or_else(|_| panic!("an excluded code is not a number: {word}"))
                    })
                    .collect();
                assert_eq!(
                    codes, DETAILS_EXCLUDED,
                    "the recording's exclusions are not the four codes Q772 owns"
                );
                excluded = Some(codes);
            }
            Some("excluded-reason") => {
                assert!(
                    words.next().is_some(),
                    "the exclusion line carries no reason"
                );
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(DetailsSection::new(name));
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "objectdetails.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = sections
                    .last()
                    .expect("an objectdetails.txt script line before any section");
                assert_eq!(
                    hash,
                    &details_sha256(section_script(&section.name).as_bytes()),
                    "the {} section is not the recording of its own script",
                    section.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("prim") => {
                assert!(
                    words.next().is_some(),
                    "a prim line has no key in {}",
                    section_name(&sections)
                );
                assert_eq!(words.next(), Some("at"), "a prim line has no `at`");
                let at = details_triple(&mut words, "prim");
                assert!(words.next().is_none(), "a prim line has extra words");
                current_section(&mut sections).prim_at = Some(at);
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
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            Some("root-mask") => {
                current_section(&mut sections).root_mask = Some(hex_mask(&mut words, "root-mask"));
            }
            Some("child-mask") => {
                current_section(&mut sections).child_mask =
                    Some(hex_mask(&mut words, "child-mask"));
            }
            Some("next-owner-mask") => {
                current_section(&mut sections).next_owner_mask =
                    Some(hex_mask(&mut words, "next-owner-mask"));
            }
            Some("avatar") => {
                let uuid = words.next().expect("an avatar line has no key");
                assert_eq!(
                    uuid,
                    Uuid::from_u128(DETAILS_AVATAR).to_string(),
                    "the avatar section seats a key the oracle does not"
                );
                assert!(words.next().is_none(), "an avatar line has extra words");
            }
            Some("avatar-height") => {
                let value = details_number(&mut words, "avatar-height");
                assert!(
                    words.next().is_none(),
                    "an avatar-height line has extra words"
                );
                assert_eq!(
                    value.to_bits(),
                    DETAILS_AVATAR_HEIGHT.to_bits(),
                    "the presence's height is not the one the oracle set"
                );
                current_section(&mut sections).avatar_height = Some(value);
            }
            Some("avatar-shape-male") => {
                let value = words
                    .next()
                    .expect("the shape-male line has no value")
                    .parse::<u8>()
                    .expect("the shape-male slot is a number");
                assert!(
                    words.next().is_none(),
                    "the shape-male line has extra words"
                );
                assert_ne!(value, 0, "the oracle set a zero SHAPE_MALE slot");
                current_section(&mut sections).avatar_shape_male = Some(value);
            }
            Some("avatar-shape-male-slot") => {
                let slot = words
                    .next()
                    .expect("the shape-male slot line has no index")
                    .parse::<usize>()
                    .expect("the shape-male slot is a number");
                assert!(
                    words.next().is_none(),
                    "the shape-male slot line has extra words"
                );
                current_section(&mut sections).avatar_shape_male_slot = Some(slot);
            }
            Some("administrator") => {
                let value = match words.next() {
                    Some("yes") => true,
                    Some("no") => false,
                    other => panic!("an administrator line is neither yes nor no: {other:?}"),
                };
                assert!(
                    words.next().is_none(),
                    "an administrator line has extra words"
                );
                current_section(&mut sections).administrator = Some(value);
            }
            Some("owner") => {
                let value = words.next().expect("an owner line has no key");
                assert!(words.next().is_none(), "an owner line has extra words");
                current_section(&mut sections).owner = Some(value.to_owned());
            }
            _ => panic!("unknown line in objectdetails.txt: {line}"),
        }
    }
    assert!(excluded.is_some(), "the recording names no excluded codes");

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names, DETAILS_SECTIONS,
        "the recording's sections are not the seven scene states"
    );
    for section in &sections {
        let cases = section_cases(&section.name);
        assert!(
            !cases.is_empty(),
            "the case list holds no case for the {} section",
            section.name
        );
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
            section.prim_at.is_some(),
            "the {} section records no prim position",
            section.name
        );
    }
    let linkset = index_of(&sections, "linkset");
    assert!(
        sections[linkset].root_mask.is_some() && sections[linkset].child_mask.is_some(),
        "the linkset section does not record both parts' masks"
    );
    let avatar = index_of(&sections, "avatar");
    assert!(
        sections[avatar].avatar_height.is_some() && sections[avatar].avatar_shape_male.is_some(),
        "the avatar section does not record the appearance it set"
    );
    // The slot's index, against both Rust copies of it: the value line above
    // proves the slot is non-zero, and this proves the index the oracle set
    // is the index the look is built at and the handler reads. Without it a
    // pin move that takes SHAPE_MALE off 31 records the same value at a
    // different slot, the whole replay still matches, and production reads
    // the wrong byte of a real appearance.
    let slot = sections[avatar]
        .avatar_shape_male_slot
        .expect("the avatar section records no shape-male slot index");
    assert_eq!(
        slot, DETAILS_SHAPE_MALE,
        "the recording's SHAPE_MALE slot is not the index the replay's look carries"
    );
    assert_eq!(
        slot,
        Scene::VP_SHAPE_MALE,
        "the recording's SHAPE_MALE slot is not the index the frame handler reads"
    );
    for name in &DETAILS_SECTIONS[3..] {
        let at = index_of(&sections, name);
        assert!(
            sections[at].administrator.is_some()
                && sections[at].next_owner_mask.is_some()
                && sections[at].owner.is_some(),
            "the {name} section does not record its gate, its mask or its owner"
        );
        assert_eq!(
            sections[at].owner.as_deref(),
            Some(DETAILS_OWNER_TEXT),
            "the {name} section's administrator rule is not for the owner every part carries"
        );
    }
    DetailsRecording { sections }
}

fn index_of(sections: &[DetailsSection], name: &str) -> usize {
    sections
        .iter()
        .position(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

fn section_name(sections: &[DetailsSection]) -> String {
    sections
        .last()
        .map(|section| section.name.clone())
        .unwrap_or_else(|| "none".to_owned())
}

/// The section the parse is filling: every line but `pin`, `excluded` and
/// `excluded-reason` belongs to the section above it.
fn current_section(sections: &mut [DetailsSection]) -> &mut DetailsSection {
    sections
        .last_mut()
        .expect("an objectdetails.txt line before any section")
}

/// A mask recorded as eight hex digits.
fn hex_mask<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> u32 {
    let text = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no value"));
    let value = u32::from_str_radix(text, 16)
        .unwrap_or_else(|_| panic!("a {what} line is not eight hex digits: {text}"));
    assert!(words.next().is_none(), "a {what} line has extra words");
    value
}

/// The three values of one `prim ... at` line. The caller asserts the line
/// holds nothing else: that is a shape check on the whole line, not on any one
/// of its three numbers.
fn details_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    [
        details_number(words, what),
        details_number(words, what),
        details_number(words, what),
    ]
}

/// One number as the harness writes a state line: .NET's round-trip text
/// (`tools/script-oracle/Program.cs` 252-254, `f.ToString("R")`), which the
/// `prim ... at` and `avatar-height` lines carry. It is not the recording
/// script's own `F`, whose sign-significand-power-of-two text the said lines
/// carry and which this file never parses — a said line is compared whole
/// against what Ferroan's own run of the same script says, so the two float
/// spellings never meet here.
fn details_number<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> f32 {
    let text = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no value"));
    text.parse()
        .unwrap_or_else(|_| panic!("a {what} value is not a number: {text}"))
}

/// One stored part for the replay: a blank part carrying the oracle's name,
/// key, owner, scale, position and five masks, and — when it names one — one
/// running LSL item, the script the oracle rezzed.
fn details_part(
    uuid: u128,
    name: &str,
    scale: [f32; 3],
    masks: (u32, u32, u32, u32, u32),
    item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.name = name.to_owned();
    part.shape.scale = scale;
    part.group_position = DETAILS_AT;
    part.owner_id = Uuid::from_u128(DETAILS_OWNER);
    part.creator_id = DETAILS_OWNER_TEXT.to_owned();
    part.last_owner_id = Uuid::from_u128(DETAILS_OWNER);
    part.rezzer_id = Uuid::from_u128(DETAILS_OWNER);
    let (base, owner, group, everyone, next) = masks;
    part.base_mask = base;
    part.owner_mask = owner;
    part.group_mask = group;
    part.everyone_mask = everyone;
    part.next_owner_mask = next;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The solo prim every section but the linkset rezzes into: the oracle's name,
/// key, scale, the five masks and one running item.
fn details_solo(name: &str, scale: [f32; 3], item: u128) -> ObjectPart {
    details_part(
        DETAILS_OBJECT,
        name,
        scale,
        (MASK_BASE, MASK_OWNER, MASK_GROUP, MASK_EVERYONE, MASK_NEXT),
        Some(item),
    )
}

/// The linkset's two parts: the root first, as the group's own array holds
/// it, the child turned and offset unlike it, and the two flag bits split
/// across them — Phantom on the root, TemporaryOnRez on the child — which is
/// what makes the section's `OBJECT_PHANTOM` and `OBJECT_TEMP_ON_REZ` answer 1
/// and 0 off the root's bits instead of the 0 and 0 a prim carrying neither
/// gives.
fn details_linkset() -> Vec<ObjectPart> {
    let mut root = details_part(
        DETAILS_ROOT,
        "DetailsRoot",
        DETAILS_SCALE,
        (
            MASK_BASE,
            MASK_LINKSET_ROOT,
            MASK_GROUP,
            MASK_EVERYONE,
            MASK_NEXT,
        ),
        None,
    );
    root.link_num = 1;
    root.rotation = DETAILS_ROOT_ROTATION;
    root.flags = FLAG_PHANTOM;
    let mut child = details_part(
        DETAILS_CHILD,
        "DetailsChild",
        DETAILS_CHILD_SCALE,
        (
            MASK_BASE,
            MASK_LINKSET_CHILD,
            MASK_GROUP,
            MASK_EVERYONE,
            MASK_LINKSET_CHILD_NEXT,
        ),
        Some(DETAILS_ITEM_LINKSET),
    );
    child.link_num = 2;
    child.offset = DETAILS_CHILD_OFFSET;
    child.rotation = DETAILS_CHILD_ROTATION;
    child.flags = FLAG_TEMPORARY_ON_REZ;
    vec![root, child]
}

/// A frame holding one group with the given parts, the first of them the root.
fn details_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    details_frame_with(parts, None, false)
}

/// A frame holding one group, a parcel map that carries the administrator rule
/// when `parcels` is given, and the god-function key set to `allow`. The
/// gate's second half — the administrator rule — is the region's staff gate
/// (`main.rs`, through `ParcelMap::is_administrator`), and the pin's own suite
/// hooks the same seam (`DroppedChecksTests.cs` 452).
fn details_frame_with(
    parts: Vec<ObjectPart>,
    parcels: Option<crate::parcels::ParcelMap>,
    allow: bool,
) -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .unwrap();
    frame
        .set_allow_god_functions(allow)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
}

/// A frame whose god-function key is `allow` and whose administrator rule
/// answers for the part's owner when `administrator` — the hook the oracle's
/// harness installs (`ObjectDetails.cs`, `DetailsHarness`) and the one the
/// pin's own suite hooks (`DroppedChecksTests.cs` 452). The rule is installed
/// in every section rather than only the administrator ones, because the pin's
/// seam answers true when nothing is attached to it
/// (`Scene.Permissions.cs` 911-923): a frame with no rule would make every
/// owner an administrator and turn `gate_on_not_administrator` into a write.
fn details_gate_frame(parts: Vec<ObjectPart>, allow: bool, administrator: bool) -> TerrainFrame {
    let parcels = crate::parcels::ParcelMap::empty([256, 256]).unwrap();
    let owner = Uuid::from_u128(DETAILS_OWNER);
    parcels.set_administrator(Arc::new(move |candidate| {
        administrator && candidate == owner
    }));
    details_frame_with(parts, Some(parcels), allow)
}

/// The region start of one stored item through the frame: the answer's says
/// and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
fn start_details_script(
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
    let notes = match rx.recv_timeout(DETAILS_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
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

/// The object section: every matchable code on a solo prim, the three codes
/// out of order, the six parameters that answer four, the three keys that
/// answer nothing, the box, the centre, the five mask readings, the two
/// out-of-range indices and the set the gate refuses.
#[test]
fn the_object_section_matches_the_phlox_recording() {
    let recording = details_recording();
    let section = recording.section("object");
    let cases = section_cases("object");
    let uuid = Uuid::from_u128(DETAILS_OBJECT);
    let frame = details_frame(vec![details_solo(
        "Prim",
        DETAILS_SCALE,
        DETAILS_ITEM_OBJECT,
    )]);
    assert_eq!(
        section.prim_at,
        Some(DETAILS_AT),
        "the object section's prim is not where the oracle placed it"
    );
    let (says, notes) =
        start_details_script(&frame, uuid, DETAILS_ITEM_OBJECT, section_script("object"));
    assert_says("object", &cases, &says, &section.says);
    assert_says("object sink", &cases, &notes, &section.says);
}

/// The linkset section: the script sits in the child, and the pin's `m_host`
/// is the part itself — the child answers its own name, position, mask and
/// key, while the group's box and centre are the group's. The recording's two
/// masks are the replay's two compares, so an owner that resolved to the root,
/// or a box built from the root alone, fails here. The child's `OBJECT_POS`
/// and `OBJECT_ROT` are the two the root's own turn moves, and the section's
/// flag pair — Phantom on the root, TemporaryOnRez on the child — is what makes
/// `OBJECT_PHANTOM` and `OBJECT_TEMP_ON_REZ` answer 1 and 0 off the root's bits
/// rather than the 0 and 0 of a prim carrying neither.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let recording = details_recording();
    let section = recording.section("linkset");
    let cases = section_cases("linkset");
    let root_uuid = Uuid::from_u128(DETAILS_ROOT);
    let child_uuid = Uuid::from_u128(DETAILS_CHILD);
    let frame = details_frame(details_linkset());

    // The section's prim line is the harness's own state line, and it records
    // the part's *group* position — the root's, for a child — so it names the
    // linkset's root position and not the child's world position. The child's
    // own world position is a said case (`details_pos`), which the compare
    // below carries as the pin's text.
    assert_eq!(
        section.prim_at,
        Some(DETAILS_AT),
        "the linkset section's prim is not the group position the oracle placed it at"
    );
    assert_eq!(
        section.root_mask,
        Some(MASK_LINKSET_ROOT),
        "the linkset section's root mask is not the one the oracle set"
    );
    assert_eq!(
        section.child_mask,
        Some(MASK_LINKSET_CHILD),
        "the linkset section's child mask is not the one the oracle set"
    );
    assert_eq!(
        mask_of(&frame, child_uuid, 1),
        MASK_LINKSET_CHILD,
        "the child does not carry its own owner mask"
    );
    assert_eq!(
        mask_of(&frame, root_uuid, 1),
        MASK_LINKSET_ROOT,
        "the root does not carry its own owner mask"
    );
    // The two flag bits, one on each part, as the oracle sets them
    // (ObjectDetails.cs). `OBJECT_PHANTOM` and `OBJECT_TEMP_ON_REZ` read the
    // group's root bits and the script asks about the child, so the recording
    // answers 1 and 0; a reader of the addressed part's own bits answers 0 and
    // 1, and a handler that answered 0 for both matches the object section and
    // nothing else.
    assert_eq!(
        flags_of(&frame, root_uuid) & (FLAG_PHANTOM | FLAG_TEMPORARY_ON_REZ),
        FLAG_PHANTOM,
        "the linkset root does not carry the Phantom bit the oracle set"
    );
    assert_eq!(
        flags_of(&frame, child_uuid) & (FLAG_PHANTOM | FLAG_TEMPORARY_ON_REZ),
        FLAG_TEMPORARY_ON_REZ,
        "the linkset child does not carry the TemporaryOnRez bit the oracle set"
    );

    let (says, notes) = start_details_script(
        &frame,
        child_uuid,
        DETAILS_ITEM_LINKSET,
        section_script("linkset"),
    );
    assert_says("linkset", &cases, &says, &section.says);
    assert_says("linkset sink", &cases, &notes, &section.says);
}

/// The avatar section: a standing presence's details and its fixed box, built
/// from the appearance height the oracle set and not from the pin's 1.8
/// fallback, and its `OBJECT_BODY_SHAPE_TYPE` from the SHAPE_MALE slot.
#[test]
fn the_avatar_section_matches_the_phlox_recording() {
    let recording = details_recording();
    let section = recording.section("avatar");
    let cases = section_cases("avatar");
    let uuid = Uuid::from_u128(DETAILS_OBJECT);
    let agent = Uuid::from_u128(DETAILS_AVATAR);
    let frame = details_frame(vec![details_solo(
        "AvatarHost",
        [1.0, 1.0, 1.0],
        DETAILS_ITEM_AVATAR,
    )]);
    seat(&frame, agent);

    let (says, notes) =
        start_details_script(&frame, uuid, DETAILS_ITEM_AVATAR, section_script("avatar"));
    assert_says("avatar", &cases, &says, &section.says);
    assert_says("avatar sink", &cases, &notes, &section.says);
}

/// The four gate sections. `gate_off` and `phlox_overrides_yengine` carry an
/// administrator who is refused, `gate_on_not_administrator` carries the key
/// without the rule, and `gate_on_administrator` is the one write. The
/// recording's read-back case is that write said aloud, and the mask the frame
/// holds after the run is the second compare: a Ferroan gate in the wrong
/// order, or one that wrote the wrong field, fails here by name.
#[test]
fn the_gate_sections_match_the_phlox_recording() {
    let recording = details_recording();
    for name in &DETAILS_SECTIONS[3..] {
        let section = recording.section(name);
        let cases = section_cases("gate");
        // The four configurations as the oracle built them
        // (ObjectDetails.cs `GateConfigurations`): the key, and whether the
        // section's owner is an administrator. The recording's own
        // `administrator` line is the answer the pin's gate saw, measured
        // rather than labelled, so a harness that left the seam unhooked —
        // which makes every owner an administrator, `Scene.Permissions.cs`
        // 911-923 — fails here instead of recording a write where the row
        // needs a refusal.
        let (allow, administrator) = match *name {
            "gate_off" => (false, true),
            "gate_on_administrator" => (true, true),
            "gate_on_not_administrator" => (true, false),
            "phlox_overrides_yengine" => (false, true),
            other => panic!("the {other} section is not one of the four gate configurations"),
        };
        assert_eq!(
            section.administrator,
            Some(administrator),
            "the {name} section's recorded administrator is not the configuration it claims"
        );
        let uuid = Uuid::from_u128(DETAILS_OBJECT);
        let frame = details_gate_frame(
            vec![details_part(
                DETAILS_OBJECT,
                "Prim",
                [1.0, 1.0, 1.0],
                (
                    MASK_BASE,
                    MASK_OWNER,
                    MASK_GROUP,
                    MASK_EVERYONE,
                    MASK_GATE_BEFORE,
                ),
                Some(DETAILS_ITEM_GATE),
            )],
            allow,
            administrator,
        );
        let (says, notes) =
            start_details_script(&frame, uuid, DETAILS_ITEM_GATE, section_script(name));
        assert_says(name, &cases, &says, &section.says);
        assert_says(&format!("{name} sink"), &cases, &notes, &section.says);
        // The set landed, or it did not: only the one section carrying both
        // the key and the rule writes, and the recording carries the answer
        // twice — the script's own read-back case and the mask the harness
        // read off the part after the run. The two must agree with each other
        // and with what the frame holds.
        let written = allow && administrator;
        let want = if written {
            // `PERM_COPY` as the pin wrote it, read back through the script's
            // own second case: the recording's own text is the authority.
            mask_after_the_set(&section.says, &cases)
        } else {
            MASK_GATE_BEFORE
        };
        assert_eq!(
            section.next_owner_mask,
            Some(want),
            "the {name} section's recorded mask is not the read-back its own case said"
        );
        assert_eq!(
            mask_of(&frame, uuid, 4),
            want,
            "the {name} section's next-owner mask is not the one the pin left"
        );
    }
}

/// The permitted write's persistence half, which the recording cannot carry:
/// the pin schedules no update on this path, the script's read-back and the
/// frame's own field answer the same either way, and none of the seven
/// sections looks at the persistence window. The set's counterpart — the
/// pin's `m_host.ParentGroup?.InvalidateDeepEffectivePerms()`
/// (`LSLSystemAPI.cs` 11650) — stamps the group into the window through
/// `stamp_changed`, and without the stamp a restart loses the change. The
/// sibling flag-edit test asserts the same mark for `apply_flag_edit`
/// (`stored_scene.rs` 6027); this is the scene-call path's, run through the
/// permitted section's own script, and the refused configuration's run is
/// the contrast that proves the script's run is not what stamps: the write
/// stamps, the refusal does not.
#[test]
fn the_permitted_set_stamps_the_persistence_window() {
    let recording = details_recording();
    let section = recording.section("gate_on_administrator");
    let refused_section = recording.section("gate_off");
    let cases = section_cases("gate");
    let uuid = Uuid::from_u128(DETAILS_OBJECT);
    let local_of = |frame: &TerrainFrame| {
        frame
            .objects
            .local_id_of_uuid(uuid)
            .unwrap_or_else(|| panic!("no live part carries {uuid}"))
    };
    let gate_frame = |allow: bool| {
        details_gate_frame(
            vec![details_part(
                DETAILS_OBJECT,
                "Prim",
                [1.0, 1.0, 1.0],
                (
                    MASK_BASE,
                    MASK_OWNER,
                    MASK_GROUP,
                    MASK_EVERYONE,
                    MASK_GATE_BEFORE,
                ),
                Some(DETAILS_ITEM_GATE),
            )],
            allow,
            true,
        )
    };

    // The permitted run: the key on, the administrator rule on — the one
    // configuration the recording's own text says writes.
    let frame = gate_frame(true);
    let local = local_of(&frame);
    assert_eq!(
        frame.objects.changed_ticks_for_test(local),
        0,
        "the frame stamps the group before any edit"
    );
    let (says, notes) = start_details_script(
        &frame,
        uuid,
        DETAILS_ITEM_GATE,
        section_script("gate_on_administrator"),
    );
    assert_says("gate stamp", &cases, &says, &section.says);
    assert_says("gate stamp sink", &cases, &notes, &section.says);
    // The one permitted write landed, as that section's own compares say…
    let want = mask_after_the_set(&section.says, &cases);
    assert_eq!(
        mask_of(&frame, uuid, 4),
        want,
        "the permitted set did not land on the part"
    );
    // …and the group is stamped into the persistence window: a non-zero
    // `timeLastChanged` is `stamp_changed`'s mark, which nothing else on
    // this path writes.
    assert_ne!(
        frame.objects.changed_ticks_for_test(local),
        0,
        "the permitted set did not stamp the persistence window"
    );

    // The refused run: the same script with the key off answers the
    // recording's own refusals and stamps nothing — the contrast that makes
    // the assertion above the write's mark and not the run's.
    let refused = gate_frame(false);
    let refused_local = local_of(&refused);
    let (says, notes) = start_details_script(
        &refused,
        uuid,
        DETAILS_ITEM_GATE,
        section_script("gate_off"),
    );
    assert_says("gate stamp refused", &cases, &says, &refused_section.says);
    assert_says(
        "gate stamp refused sink",
        &cases,
        &notes,
        &refused_section.says,
    );
    assert_eq!(
        refused.objects.changed_ticks_for_test(refused_local),
        0,
        "the refused set stamped the persistence window"
    );
}

/// The permitted write's rebuild half, at the field the recording's set does
/// not reach. The wire carries no mask field — `fill_prim` writes none and
/// the compressed payload none — and the recorded set writes
/// `NextOwnerMask`, which no fold reads (`client_flags.rs`'s `from_parts`
/// folds the base, owner, group and everyone masks), so for that set the
/// rebuilt block is observably the stale one and no compare can tell the two
/// apart. The owner mask is different: `PartPermissions` keeps it and the
/// fold's `effective_owner`, and the owner's next `block_for` answers the
/// flags word from both — Bypass mode from `owner_mask` itself
/// (`client_flags.rs`'s `module_flags`). Set field 1 through the stored
/// scene's own write — the handler's counterpart, whose gate the four
/// sections above pin — and both words must move: a write that skipped the
/// rebuild leaves the owner's word behind, and one that rebuilt from the
/// pre-set part leaves the Bypass word behind.
#[test]
fn the_owner_mask_set_rebuilds_the_block_the_viewer_folds() {
    let uuid = Uuid::from_u128(DETAILS_OBJECT);
    let owner = Uuid::from_u128(DETAILS_OWNER);
    // A base mask whose effective bits survive the fold's clamp —
    // `owner &= (base & PERM_ALL_EFFECTIVE) | PERM_MOVE`
    // (`client_flags.rs` 138): the gate parts carry 0xFF, which would leave
    // only MOVE for any owner mask and make the words blind to the field.
    let frame = details_frame(vec![details_part(
        DETAILS_OBJECT,
        "Prim",
        [1.0, 1.0, 1.0],
        (
            ferroan_types::PERM_ALL_EFFECTIVE,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_NONE,
        ),
        None,
    )]);
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let bypass = ViewerPermissions {
        agent: owner,
        mode: PermissionMode::Bypass,
        ..Default::default()
    };
    let view_before = frame.objects.view(local).expect("the part has no view");
    let owner_before = view_before
        .update
        .as_ref()
        .as_ref()
        .expect("the part has no stored update block")
        .block_for(owner)
        .update_flags;
    let bypass_before = view_before
        .update
        .as_ref()
        .as_ref()
        .expect("the part has no stored update block")
        .block_for(bypass)
        .update_flags;
    assert!(
        frame
            .objects
            .set_object_perm_mask(local, 1, ferroan_types::PERM_TRANSFER)
            .is_some(),
        "the stored scene refused the owner-mask write"
    );
    let view_after = frame
        .objects
        .view(local)
        .expect("the part has no view after the set");
    let owner_after = view_after
        .update
        .as_ref()
        .as_ref()
        .expect("the part has no stored update block after the set")
        .block_for(owner)
        .update_flags;
    let bypass_after = view_after
        .update
        .as_ref()
        .as_ref()
        .expect("the part has no stored update block after the set")
        .block_for(bypass)
        .update_flags;
    assert_ne!(
        owner_before, owner_after,
        "the owner's flags word did not move with the owner mask: the stored block was not rebuilt"
    );
    assert_ne!(
        bypass_before, bypass_after,
        "the Bypass word did not move with the owner mask: the rebuild kept the pre-set part"
    );
}

/// The set from a linkset child, the one configuration every set the
/// recording carries and every older test in the module leaves out: the
/// pin writes `m_host`, the calling part (`LSLSystemAPI.cs` 11633-11651,
/// the switch over the five fields writes `m_host.X` and nothing else), so
/// a child's set moves the child's own mask, leaves the root's alone,
/// rebuilds the changed part's stored block and — Ferroan's counterpart to
/// the group's `InvalidateDeepEffectivePerms()` at 11650 — stamps the
/// group's root. The stamp is what pins the root-first order `ids[0]` and
/// `split_first()` read: a child-first order would stamp the child, and a
/// write aimed at the first part would move the root's mask instead.
#[test]
fn the_set_from_a_linkset_child_moves_the_child_and_stamps_the_root() {
    let root_uuid = Uuid::from_u128(DETAILS_ROOT);
    let child_uuid = Uuid::from_u128(DETAILS_CHILD);
    let owner = Uuid::from_u128(DETAILS_OWNER);
    // The recording's linkset on a frame whose key is on and whose rule
    // names both parts' owner — the gate is open, so the null host and the
    // rule are not what answers this set.
    let frame = details_gate_frame(details_linkset(), true, true);
    let root_local = frame
        .objects
        .local_id_of_uuid(root_uuid)
        .unwrap_or_else(|| panic!("no live part carries {root_uuid}"));
    let child_local = frame
        .objects
        .local_id_of_uuid(child_uuid)
        .unwrap_or_else(|| panic!("no live part carries {child_uuid}"));
    let bypass = ViewerPermissions {
        agent: owner,
        mode: PermissionMode::Bypass,
        ..Default::default()
    };

    // Before: the child carries the oracle's owner mask, and the group is
    // unstamped — the fresh frame's own state, asserted so the after is the
    // set's doing and not the build's. The tick helper resolves any part to
    // its group's root before reading (`stored_scene.rs` 2704-2708), so one
    // read is the group's stamp either part is asked about.
    assert_eq!(mask_of(&frame, child_uuid, 1), MASK_LINKSET_CHILD);
    assert_eq!(
        frame.objects.changed_ticks_for_test(root_local),
        0,
        "the fresh frame already stamps its root"
    );

    // The child's stored block before the set, read through the Bypass
    // viewer — the one mode that folds the part's own owner mask directly
    // (`client_flags.rs` 214-215). The owner viewer's Enforce word is folded
    // off the linkset's effective owner, which `from_parts` derives from the
    // ROOT's mask (118-155), so a child's own mask never enters it and no
    // set from a child can move it — the solo rebuild test moves both words
    // because there the part is its own group's root, and the Bypass word is
    // what proves the rebuild here.
    let view_before = frame
        .objects
        .view(child_local)
        .expect("the child has no view");
    let bypass_before = view_before
        .update
        .as_ref()
        .as_ref()
        .expect("the child has no stored update block")
        .block_for(bypass)
        .update_flags;

    // The set, addressed at the child through the frame's request channel —
    // the bridge's own shape, with the owner a child's script carries.
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_SET_OBJECT_PERM_MASK,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child_uuid),
            item: None,
            args: SceneArgs {
                ints: vec![1, ferroan_types::PERM_COPY as i32],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the child's set did not answer as the pin's void"
    );

    // The child's own mask moved and the root's did not: the write lands on
    // the calling part, as the pin's `m_host` does.
    assert_eq!(
        mask_of(&frame, child_uuid, 1),
        ferroan_types::PERM_COPY,
        "the child's set did not write the child's owner mask"
    );
    assert_eq!(
        mask_of(&frame, root_uuid, 1),
        MASK_LINKSET_ROOT,
        "the set wrote the root's owner mask instead of the child's"
    );

    // The child's stored block was rebuilt: the Bypass word moved with the
    // child's own mask.
    let view_after = frame
        .objects
        .view(child_local)
        .expect("the child has no view after the set");
    let bypass_after = view_after
        .update
        .as_ref()
        .as_ref()
        .expect("the child has no stored update block after the set")
        .block_for(bypass)
        .update_flags;
    assert_ne!(
        bypass_before, bypass_after,
        "the child's Bypass word did not move with the owner mask: the child's stored block was not rebuilt"
    );

    // The stamp named the group's root. Through the root-resolving helper
    // this is the group's stamp either part is asked about, and a stamp
    // that named the addressed child instead — the wrong end of the
    // `ids[0]` order — would leave it at zero, which is what this pins.
    assert_ne!(
        frame.objects.changed_ticks_for_test(root_local),
        0,
        "the set did not stamp the group's root"
    );
}

/// The next-owner mask the recording's second gate case reads back: the text
/// after `set_then_read `, which is `(string)llGetObjectPermMask(MASK_NEXT)`
/// and nothing else.
fn mask_after_the_set(says: &[Vec<u8>], cases: &[(String, String)]) -> u32 {
    let at = cases
        .iter()
        .position(|(name, _)| name == "set_then_read")
        .expect("the gate case list holds no set_then_read");
    let text = String::from_utf8(says[at].clone()).expect("a said line is UTF-8");
    let answer = text
        .strip_prefix("set_then_read ")
        .unwrap_or_else(|| panic!("the case did not say its name: {text}"));
    answer
        .parse::<i32>()
        .unwrap_or_else(|error| panic!("the read-back is not an integer: {answer}: {error}"))
        as u32
}

/// Seat one avatar on the frame: the presence the oracle's
/// `SceneHelpers.AddScenePresence` gives, at the position it gives, with the
/// look whose two names are the presence's `Name` (`ScenePresence.cs` 1202
/// formats first and last name) and whose height and SHAPE_MALE slot the
/// oracle set.
fn seat(frame: &TerrainFrame, agent: Uuid) {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            // `SceneHelpers.GenerateAgentData`'s two names.
            first_name: "testfirstname".to_owned(),
            last_name: "testlastname".to_owned(),
            title: String::new(),
            visual_params: (0..40)
                .map(|slot| if slot == DETAILS_SHAPE_MALE { 2 } else { 0 })
                .collect(),
            texture: Vec::new(),
            height: DETAILS_AVATAR_HEIGHT,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at(DETAILS_AVATAR_AT));
}

/// One part's raw `PrimFlags` through the frame's own stored scene, so the
/// linkset section can assert the fixture carries the two bits the oracle set
/// and on which part. The handler's own read goes through
/// `StoredScene::root_is_phantom` and `root_is_temporary`, which resolve the
/// group's root; this reads the part itself, and the two together are what
/// make `OBJECT_PHANTOM` and `OBJECT_TEMP_ON_REZ` answer 1 and 0 and not 0 and
/// 1 or 0 and 0.
fn flags_of(frame: &TerrainFrame, uuid: Uuid) -> u32 {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"));
    part.flags
}

/// One part's mask through the frame's own stored scene: the read the pin's
/// `llGetObjectPermMask` makes of `m_host`'s field, index 0..4 as
/// `SlConst.cs` 150-154 names them.
fn mask_of(frame: &TerrainFrame, uuid: Uuid, index: u32) -> u32 {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"));
    match index {
        0 => part.base_mask,
        1 => part.owner_mask,
        2 => part.group_mask,
        3 => part.everyone_mask,
        4 => part.next_owner_mask,
        other => panic!("mask index {other} is past the block"),
    }
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(DETAILS_WAIT)
        .expect("the frame did not answer")
}

/// A call on the live part, with the arguments the bridge would carry.
fn call_on(frame: &TerrainFrame, func: i32, args: SceneArgs) -> SceneAnswer {
    scene_call_answer(
        frame,
        SceneCall {
            func,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(DETAILS_OBJECT)),
            item: None,
            args,
        },
    )
}

/// The pin's null-host rule (D181) that no recording can carry, on all five
/// functions: a part derezzed before its script rezzes never runs the script
/// at all, and one derezzed mid-start stops the session instead of answering
/// the call. The frame-level proof is the call itself, on the frame's request
/// channel — the bridge's own shape — with owners no stored part carries, in
/// both owner shapes, beside a live part whose masks the set must leave
/// untouched. The set arm runs on a second frame whose god-function key is on
/// and whose administrator rule names the live part's owner: a key-closed
/// frame refuses every set at the gate before the part lookup, so its
/// untouched masks would hold for a handler that never looked at the host at
/// all. With the key open, only the null-host return stands between a gone
/// owner's call and the write.
#[test]
fn a_gone_part_answers_the_pins_null_host_on_all_five() {
    let live = Uuid::from_u128(DETAILS_OBJECT);
    let gone = Uuid::from_u128(0x4960_dead);
    let frame = details_frame(vec![details_solo(
        "Prim",
        DETAILS_SCALE,
        DETAILS_ITEM_OBJECT,
    )]);
    // The key-open frame the set arm runs on: the same live part, and an
    // administrator rule naming its owner, so a gone owner's set is refused by
    // the null host alone — the closed-key frame would refuse it at the gate
    // either way and prove nothing.
    let gate_frame = details_gate_frame(
        vec![details_solo("Prim", DETAILS_SCALE, DETAILS_ITEM_OBJECT)],
        true,
        true,
    );
    let empty_box = || {
        SceneAnswer::Value(SceneValue::List(vec![
            ListValue::Vector([0.0; 3]),
            ListValue::Vector([0.0; 3]),
        ]))
    };
    let unknown_key = format!("{:032x}", 0x4960_beefu128).into_bytes();

    for owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_GEOMETRIC_CENTER,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs::default(),
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
            "the gone part's geometric centre is not the pin's null host"
        );

        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_DETAILS,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs {
                    texts: vec![unknown_key.clone()],
                    lists: vec![vec![ListValue::Int(1)]],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::List(Vec::new())),
            "the gone part's details are not the pin's empty list"
        );

        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_PERM_MASK,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs {
                    ints: vec![1],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(0)),
            "the gone part's mask is not the pin's null host"
        );
    }

    // The set arm, on the key-open frame. The pin's null host answers before
    // its gate (`LSLSystemAPI.cs` 11637, ahead of the key and the rule), so
    // with the key on and the rule naming the live part's owner, a handler
    // that let a gone owner past the host would reach the write and move the
    // live part's masks — which the closing assertion below reads off this
    // frame and refuses.
    for owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        let answer = scene_call_answer(
            &gate_frame,
            SceneCall {
                func: SCENE_SET_OBJECT_PERM_MASK,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs {
                    ints: vec![4, 0x0000_1234],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's set is not the pin's null host"
        );
    }

    // The box on a key no part and no presence carries, and the box on a key
    // that does not parse: both the pin's empty list
    // (`LSLSystemAPI.cs` 11549-11550).
    for key in [
        format!("{:032x}", 0x4960_beefu128),
        "not-a-key".to_owned(),
        "00000000-0000-0000-0000-000000000000".to_owned(),
    ] {
        let answer = call_on(
            &frame,
            SCENE_GET_BOUNDING_BOX,
            SceneArgs {
                texts: vec![key.clone().into_bytes()],
                ..SceneArgs::default()
            },
        );
        assert_eq!(
            answer,
            empty_box(),
            "the box of {key} is not the pin's empty list"
        );

        let answer = call_on(
            &frame,
            SCENE_GET_OBJECT_DETAILS,
            SceneArgs {
                texts: vec![key.into_bytes()],
                lists: vec![vec![ListValue::Int(1)]],
                ..SceneArgs::default()
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::List(Vec::new())),
            "the details of a refused key are not the pin's empty list"
        );
    }

    // The gone part's set touched nothing: the live part's own five masks are
    // what the oracle set — read off the frame the sets ran on, whose key is
    // open, so untouched masks here are the null host's doing and not the
    // gate's.
    assert_eq!(
        (
            mask_of(&gate_frame, live, 0),
            mask_of(&gate_frame, live, 1),
            mask_of(&gate_frame, live, 2),
            mask_of(&gate_frame, live, 3),
            mask_of(&gate_frame, live, 4),
        ),
        (MASK_BASE, MASK_OWNER, MASK_GROUP, MASK_EVERYONE, MASK_NEXT),
        "the gone part's set touched the live part"
    );
}

/// The gate's order (D222, `LSLSystemAPI.cs` 11633-11651): the config key
/// first, then the administrator rule on the **object's** owner, then the
/// switch. The recording's four sections carry the four configurations the
/// pin's own suite covers; this carries the two the recording cannot — an
/// index outside 0..=4, which the pin's `default: return` writes nothing for,
/// and a rule that names someone the object's owner is not, which refuses even
/// with the key on.
#[test]
fn the_gate_refuses_an_index_and_a_non_owner_past_the_key() {
    let stranger = Uuid::from_u128(0x4960_578a);

    // The key on and the caller the object's owner: an administrator, so the
    // write lands on the part's own next-owner mask.
    let frame = details_gate_frame(
        vec![details_part(
            DETAILS_OBJECT,
            "Prim",
            [1.0; 3],
            (
                MASK_BASE,
                MASK_OWNER,
                MASK_GROUP,
                MASK_EVERYONE,
                MASK_GATE_BEFORE,
            ),
            Some(DETAILS_ITEM_GATE),
        )],
        true,
        true,
    );
    let answer = call_on(
        &frame,
        SCENE_SET_OBJECT_PERM_MASK,
        SceneArgs {
            ints: vec![4, 0x0000_1234],
            ..SceneArgs::default()
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gate's one permitted set did not answer as a void"
    );
    assert_eq!(
        mask_of(&frame, Uuid::from_u128(DETAILS_OBJECT), 4),
        0x0000_1234,
        "the permitted set did not write the part's next-owner mask"
    );

    // An index outside 0..=4 writes nothing, past the key and past the rule.
    for index in [5i32, -1, i32::MAX] {
        let answer = call_on(
            &frame,
            SCENE_SET_OBJECT_PERM_MASK,
            SceneArgs {
                ints: vec![index, 0x0000_1234],
                ..SceneArgs::default()
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "an index of {index} did not answer as a void"
        );
        assert_eq!(
            mask_of(&frame, Uuid::from_u128(DETAILS_OBJECT), 4),
            0x0000_1234,
            "an index of {index} wrote the part's next-owner mask"
        );
    }

    // The key on, and a rule that names someone the object is not: the pin asks
    // the rule about `m_host.OwnerID` (`LSLSystemAPI.cs` 11639), so this
    // refuses and the mask is untouched. The permitted write above is the
    // control — the same key, the same value and the same part, with the rule
    // naming the object's own owner.
    let frame = details_frame_with(
        vec![details_part(
            DETAILS_OBJECT,
            "Prim",
            [1.0; 3],
            (
                MASK_BASE,
                MASK_OWNER,
                MASK_GROUP,
                MASK_EVERYONE,
                MASK_GATE_BEFORE,
            ),
            Some(DETAILS_ITEM_GATE),
        )],
        {
            let parcels = crate::parcels::ParcelMap::empty([256, 256]).unwrap();
            let who = stranger;
            parcels.set_administrator(Arc::new(move |candidate| candidate == who));
            Some(parcels)
        },
        true,
    );
    let answer = call_on(
        &frame,
        SCENE_SET_OBJECT_PERM_MASK,
        SceneArgs {
            ints: vec![4, 0x0000_1234],
            ..SceneArgs::default()
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gate did not answer the refused set as a void"
    );
    assert_eq!(
        mask_of(&frame, Uuid::from_u128(DETAILS_OBJECT), 4),
        MASK_GATE_BEFORE,
        "a rule naming a stranger wrote the object's next-owner mask"
    );
}

/// The per-part mask read: `llGetObjectPermMask` reads `m_host`'s own five
/// fields (`LSLSystemAPI.cs` 11618-11631), not the root's and not the
/// aggregate the wire packet folds for the root (`object_properties.rs`
/// 294-298). The recording's linkset section carries it on a child whose
/// owner mask differs from the root's; this drives the same read on a child
/// whose *next-owner* mask differs, so a handler that folded the group's
/// aggregate — or read the root — answers a different number.
#[test]
fn a_child_part_answers_its_own_masks_not_the_roots() {
    let root_uuid = Uuid::from_u128(DETAILS_ROOT);
    let child_uuid = Uuid::from_u128(DETAILS_CHILD);
    let frame = details_frame(details_linkset());
    for (index, field) in [
        (0u32, MASK_BASE),
        (1, MASK_LINKSET_CHILD),
        (2, MASK_GROUP),
        (3, MASK_EVERYONE),
        (4, MASK_LINKSET_CHILD_NEXT),
    ] {
        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_PERM_MASK,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(child_uuid),
                item: None,
                args: SceneArgs {
                    ints: vec![index as i32],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(field as i32)),
            "the child's mask index {index} is not the child's own field"
        );
    }
    // The root answers its own, and the two owner masks differ.
    assert_ne!(MASK_LINKSET_ROOT, MASK_LINKSET_CHILD);
    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_OBJECT_PERM_MASK,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(root_uuid),
            item: None,
            args: SceneArgs {
                ints: vec![1],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(MASK_LINKSET_ROOT as i32)),
        "the root answered the child's owner mask"
    );
    // An index past the block answers 0 on either part.
    for owner in [root_uuid, child_uuid] {
        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_PERM_MASK,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(owner),
                item: None,
                args: SceneArgs {
                    ints: vec![5],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(0)),
            "an index past the block did not answer 0"
        );
    }
}

/// The pin's object path reads the group's identity for three codes and the
/// addressed part's for the fourth beside them: `OBJECT_OWNER` (code 6) is
/// `(grp.GroupID != UUID.Zero && grp.OwnerID == grp.GroupID) ? UUID.Zero :
/// grp.OwnerID` (`LSLSystemAPI.cs` 11448-11450), `OBJECT_GROUP` (7) is
/// `grp.GroupID` (11451) and `OBJECT_LAST_OWNER_ID` (27) is `grp.LastOwnerID`
/// (11482) — and the group's three properties are the root part's own fields
/// (`SceneObjectGroup.cs` 688, 2048 and 2062, each `m_rootPart.X`) — while
/// `OBJECT_CREATOR` (8) is `part.CreatorID` (11452). Every fixture's child
/// carries its root's identity, so the recording cannot tell the two apart;
/// this builds the state the stored rows can carry and no fixture reaches —
/// the root deeded, the child diverged on all three — and pins the pin's
/// choice on all four codes: the root's three, the part's one.
#[test]
fn the_identity_codes_answer_the_groups_root_when_the_child_diverges() {
    let child_uuid = Uuid::from_u128(DETAILS_CHILD);
    let deeded = Uuid::from_u128(0x4960_0de0);
    let root_last = Uuid::from_u128(0x4960_0da7);
    let child_owner = Uuid::from_u128(0x4960_c0de);
    let child_group = Uuid::from_u128(0x4960_face);
    let child_last = Uuid::from_u128(0x4960_feed);
    let child_creator = "00000000-0000-0000-0000-00000000c0de";
    let child_key = child_uuid.to_string();
    // The fixture diverges on every code it pins, so the compare is not
    // vacuous: none of the child's three equals the root's, and its creator
    // is not the text every fixture part carries.
    assert_ne!(child_owner, deeded);
    assert_ne!(child_group, deeded);
    assert_ne!(child_last, root_last);
    assert_ne!(child_creator, DETAILS_OWNER_TEXT);
    let mut parts = details_linkset();
    parts[0].owner_id = deeded;
    parts[0].group_id = deeded;
    parts[0].last_owner_id = root_last;
    parts[1].owner_id = child_owner;
    parts[1].group_id = child_group;
    parts[1].last_owner_id = child_last;
    parts[1].creator_id = child_creator.to_owned();
    let frame = details_frame(parts);

    let answer = scene_call_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_OBJECT_DETAILS,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child_uuid),
            item: None,
            args: SceneArgs {
                texts: vec![child_key.into_bytes()],
                lists: vec![vec![
                    ListValue::Int(6),
                    ListValue::Int(7),
                    ListValue::Int(8),
                    ListValue::Int(27),
                ]],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::List(vec![
            // The deeded root answers the zero key, not the child's owner.
            ListValue::Text(Uuid::nil().to_string().into_bytes()),
            ListValue::Text(deeded.to_string().into_bytes()),
            // The creator is the addressed part's own, and its text is the key
            // the pin's `part.CreatorID.ToString()` answers.
            ListValue::Text(child_creator.as_bytes().to_vec()),
            ListValue::Text(root_last.to_string().into_bytes()),
        ])),
        "the identity codes did not answer the group's root and the part's creator"
    );
}

/// The pin converts a text parameter with `Convert.ToInt32`
/// (`LSLSystemAPI.cs` 11440, 11496), whose leading and trailing whitespace
/// set is U+0009 through U+000D and U+0020 — measured against the
/// toolchain's .NET 10.0.114: U+000B is taken, where Rust's
/// `is_ascii_whitespace` drops it, and U+0085, U+00A0 and U+2000 are
/// refused. A parameter outside the set is skipped without an answer, the
/// list coming back shorter as the pin's `catch` does (`docs/found/Q496.md`
///'s fifth bullet).
#[test]
fn the_detail_parameter_trims_the_pins_whitespace_set() {
    let object_uuid = Uuid::from_u128(DETAILS_OBJECT);
    let key = object_uuid.to_string();
    let mut part = details_solo("Prim", DETAILS_SCALE, DETAILS_ITEM_OBJECT);
    part.description = "Trim probe".to_owned();
    let frame = details_frame(vec![part]);
    let desc = || ListValue::Text(b"Trim probe".to_vec());
    for (parameter, want) in [
        ("\u{000B}2", vec![desc()]),
        ("2\u{000B}", vec![desc()]),
        ("\u{000B}\u{000B}2", vec![desc()]),
        ("\u{0009} 2\u{000A}\u{000C}\u{000D}", vec![desc()]),
        ("  +2  ", vec![desc()]),
        ("\u{0085}2", Vec::new()),
        ("\u{00A0}2", Vec::new()),
        ("2.0", Vec::new()),
        ("", Vec::new()),
    ] {
        let answer = scene_call_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_OBJECT_DETAILS,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(object_uuid),
                item: None,
                args: SceneArgs {
                    texts: vec![key.clone().into_bytes()],
                    lists: vec![vec![ListValue::Text(parameter.as_bytes().to_vec())]],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::List(want)),
            "the parameter {parameter:?} is not the pin's Convert.ToInt32 rule"
        );
    }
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

fn details_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
