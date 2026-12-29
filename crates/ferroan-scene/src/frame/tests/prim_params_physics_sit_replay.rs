// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q504's physics, sit and behaviour prim-param rules against the pin:
//! `fixtures/script-oracle/prim-params-physics-sit.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the entry
//! the production region start runs and the entry the bridge's part owner serves
//! (D39: the frame owns the scene state, and the script thread blocks for the
//! answer while this frame thread answers its own request loop).
//!
//! Three sections, one harness each on the pin's side and one frame each here,
//! and the same script in all three: the lone prim with the script in it, the
//! two-prim linkset with the script in the group's root, and the same linkset
//! with the script in its child. The placement is the subject. PRIM_PHYSICS_SHAPE_TYPE
//! refuses `PHYS_SHAPE_NONE` on a root and admits it on a child, so the one rule
//! whose answer depends on where the host sits answers one way in `linkset-root`
//! and the other in `linkset-child`; the object-wide three reach every part of a
//! group through the root's stored word, so the same write leaves the root and
//! the child alike in one section and the child alone in the other; and the link
//! selectors `-1` and `2` name every prim and one prim differently in each.
//!
//! Every channel-0 said line is compared byte for byte in the order the pin
//! spoke them, and so is the debug channel: the walk's two `ShoutError` lines —
//! a rule code that is not an integer and a rule number none of SL, Halcyon and
//! OpenSim defines — are carried here, unlike Q503's two rule-body shouts
//! (docs/found/Q503.md), so both channels are compared in their own order and a
//! say on any third channel fails the run. The two channels are compared
//! separately rather than as one interleaved sequence because the shout rides a
//! delayed scene answer and the recording's order is the pin's: what the witness
//! rests on is each channel's own order and the two counts.
//!
//! The state lines after each run are the row's evidence for the writes the
//! script's own reads cannot show: the flag word the object-wide three leave,
//! the sit target's three fields, the shape type, the click action, the four
//! material floats in `llGetPhysicsMaterial`'s order, the group's damage, the
//! collision sound's key and derived type and volume, and the part's angular
//! velocity. The pin's harness reads them off the part and the group it built;
//! here they are read off the stored part the frame's own scene call wrote.
//!
//! The collision sound's type is the one line that witnesses a field the pin
//! marks `XmlIgnore` and so carries no column: `PrimSetCollisionSound` stores the
//! key through a setter that derives `-1`, `0` or `1` from it alone
//! (`SceneObjectPart.cs` 1702-1707), and the recording reads the derived field
//! back so the derivation is compared and not assumed. The angular velocity is
//! PRIM_OMEGA's own store; the unsaved per-prim spin entry the rule's *read*
//! answers from is a field neither side exposes, and the said lines witness it.
//!
//! PRIM_CAST_SHADOWS and PRIM_HEALTH are in no state line and store no bit on
//! either side: the pin's two cases are bare breaks (8250-8253, 8282-8285) and
//! their reads answer the literals at 9146-9148 and 9168-9170 whatever the part
//! holds. So the flag word is the only read that shows what the three
//! object-wide rules stored, and it is the evidence that these two stored
//! nothing.
//!
//! The floats are compared exactly. Every one is a value the script wrote and
//! the rule stored without a round trip through a wire field: the material's
//! four are the pin's `PrimFloat` on the script's own floats, the sit target's
//! offset is clamped and stored raw, and the damage is clamped and stored raw.
//! The recording renders them with .NET's round-trip `R` format and this parse
//! reads them back with Rust's `f32` parser, so the two agree bit for bit or the
//! run is wrong somewhere.
//!
//! One field breaks that rule and is compared for it: the review's FIX 3 case
//! writes `llSqrt(-1.0)`, a NaN, through `PrimSetDamage`'s `Math.Clamp`, which
//! lets a NaN through, and `PrimDamage`'s `Math.Max` answers it rather than the
//! other operand, so the pin's part holds a NaN and the recording's `-damage`
//! line carries one. `assert_eq!` on `f32` answers false for two NaNs, so that
//! one line compares "both are NaN" where every other compares `==`.
//!
//! The angular velocity is the one field whose expected value is not the recorded
//! one, and the reason is the two harnesses' and not the port's: the pin's oracle
//! harness registers its physics module with no backend, so every part it ran
//! holds an inert actor and `PrimTargetOmega` takes the else branch at 11223,
//! while this replay's region starts a real worker and takes 11222, where the gain
//! enters the rate. Nothing is substituted for the capture to buy that. Each part
//! answers from the axis, spin rate and gain **the pin's own rule-32 read names
//! for the write that produced its recorded line** (`pps_omega_figures`), and both
//! of the pin's branches are then computed over those figures at this part's
//! comparison: 11223's has to reproduce the recorded `-omega`, which is the capture
//! compared and the witness that the figures are the right write's, and 11222's is
//! what this region's worker makes the part store. Where the two branches answer
//! alike — a gain of 0 or of 1 — the recorded figure is the expected one and no
//! part is excepted. `pps_omega_figures` is why the derivation cannot be a single
//! figure for the whole file: a section's reads are that section's own, and in
//! `linkset-child` the recording carries no read of the root at all.
//!
//! What no line here witnesses is the reach into a physics body. Ferroan's flag
//! and shape writes store the word and offer the change to the viewer, and push
//! nothing to a Jolt actor — the seam D147 records for Q469's identical calls —
//! so "phantom, physics and shape really reach the body" is not this row's
//! claim and the recording cannot make it.
//!
//! Five tests at the foot of the file are not replays of the recording. The
//! first four witness a shape no recorded case writes: `PRIM_OMEGA`'s rate as a
//! text, `llTargetOmega`'s gain through the pin's one shared setter,
//! `PRIM_COLLISION_SOUND`'s name that resolves to nothing, and two misses before
//! a name that resolves, which pins both misses riding the one answer in the
//! order the pin spoke them and ahead of the say the script runs next, while the
//! write after them still stores. The fifth witnesses a shape the recording does
//! write and cannot carry: `PRIM_COLLISION_SOUND` on a group child, whose
//! scheduled viewer update is a packet, and a recording has a column for a
//! stored field and a said line and no column for either.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PPS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The engine the recording ran on (Q503's replay holds the same).
const PPS_ENGINE: &str = "InWorldz.Phlox";

/// The longest the replay waits for a say note.
const PPS_WAIT: Duration = Duration::from_secs(60);

/// The debug channel the walk's two shouts speak on (`SlConst.cs`).
const PPS_DEBUG_CHANNEL: i32 = 2147483647;

/// How many debug-channel lines the run shouts: one for the non-integer rule
/// code and one for the unknown rule number. No rule body shouts in the
/// fixture — its four `PRIM_COLLISION_SOUND` cases are a key, the zero key, the
/// empty string and a number where a string belongs, and none misses — so the
/// miss a rule body can now shout is witnessed by its own test below.
const PPS_SHOUTS: usize = 2;

/// The pinned part and item ids of the replay. The recording carries none of
/// them: the pin's harness builds the parts and rezzes the script and keeps the
/// ids to itself, and no case names a prim by uuid.
const PPS_ROOT_UUID: u128 = 0x5040_0001;
const PPS_CHILD_UUID: u128 = 0x5040_0002;

/// The rezzed script's item id, one per section so a section's frame cannot be
/// started with another's.
const PPS_SCRIPT_ITEMS: [u128; 3] = [0x5040_0011, 0x5040_0012, 0x5040_0013];

/// The part and the item of the text-rate witness below. It is not one of the
/// recording's three sections, so it carries no pinned id, and the two are
/// distinct from every section's so no frame can be started with another's.
const PPS_TEXT_UUID: u128 = 0x5040_0003;
const PPS_TEXT_ITEM: u128 = 0x5040_0014;

/// The four ids of the outgoing-update witness below: the agent that watches, the
/// group's two prims and the root's script item. Like the text witness's, none
/// is one of the recording's three sections, and all four are distinct from
/// every other id here so no frame can be started with another's.
const PPS_VIEWER_AGENT: u128 = 0x5040_0004;
const PPS_VIEWER_ROOT: u128 = 0x5040_0005;
const PPS_VIEWER_CHILD: u128 = 0x5040_0006;
const PPS_VIEWER_ITEM: u128 = 0x5040_0015;

/// The group's placement, the root's rotation and the child's offset
/// (PrimParamsPhysicsSit.cs). The root is turned 180 degrees about Z, which is
/// exact in `f32`, so the child's turned offset is exact too; no case reads a
/// position, and the placement is here so the two frames are the two the pin
/// built rather than two frames that happen to answer alike.
const PPS_AT: [f32; 3] = [128.0, 128.0, 30.0];
const PPS_ROOT_ROT: [f32; 4] = [0.0, 0.0, 1.0, 0.0];
const PPS_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const PPS_CHILD_OFFSET: [f32; 3] = [4.0, 0.0, 0.0];

/// The three sections in the order the oracle runs them, and the part labels
/// each records: the lone prim under `box`, and the linkset's two prims under
/// `root` and `child`.
const PPS_SECTIONS: [(&str, &[&str]); 3] = [
    ("box", &["box"]),
    ("linkset-root", &["root", "child"]),
    ("linkset-child", &["root", "child"]),
];

/// The fifteen state lines one part records, as the label suffixes
/// `WritePPSScene` writes them.
const PPS_FIELDS: [&str; 15] = [
    "-flags",
    "-allowunsit",
    "-scriptedsitonly",
    "-sitflags",
    "-sittarget-set",
    "-sittarget-pos",
    "-sittarget-rot",
    "-shape",
    "-clickaction",
    "-material",
    "-damage",
    "-collisionsound",
    "-collisiontype",
    "-collisionvolume",
    "-omega",
];

/// The one bit the pin's group copy puts on a child's recorded word and Ferroan's
/// stored word does not carry: `PrimFlags.InventoryEmpty`.
/// `GetEffectiveObjectFlags` (`SceneObjectPart.cs` 2645-2651) is not the stored
/// word — it ORs `m_localFlags` in and adds the bit when the part's **own**
/// inventory is empty, because the word a viewer reads for that part has to say
/// so — and `SceneObjectGroup.aggregateScriptEvents` takes the root's derivation
/// at `SceneObjectGroup.cs` 3078 and writes it onto every part that is not the
/// root at 3082-3085, through the stripping setter (`SceneObjectPart.cs`
/// 1605-1615), which strips `Touch`, `Money` and `AllowInventoryDrop` and not
/// this. So a child whose root holds no items is recorded as holding none, and
/// the recording says so: `linkset-child`'s `child-flags after 00000801` belongs
/// to the part the same section records the script rezzed into.
/// Ferroan reproduces neither half.
/// [D-Q448-the-drop-bit-rides-without-the-fold-gate](../../../../../docs/decisions/D-Q448-the-drop-bit-rides-without-the-fold-gate.md)
/// records the copy and declines it, and
/// [D-Q469-the-effective-flags-word-omits-m-local-flags](../../../../../docs/decisions/D-Q469-the-effective-flags-word-omits-m-local-flags.md)
/// records that Ferroan holds no `m_localFlags` for the copy to carry;
/// [TB458](../../../../../docs/tranquillity-bugs/tb458-the-group-copy-leaves-the-root-s-inventory-state-on-every-child.md)
/// records the defect in the pin. The bit is therefore the one a child's two
/// words may differ by, and `assert_pps_state` allows it and nothing else.
const PPS_GROUP_COPY_BIT: u32 = 0x0000_0800;

/// One part's stored state after its run: the fifteen lines, each held as the
/// recording carries it, so a field is read where it is needed and a line the
/// writer did not emit fails where it is read.
struct PPSRecord {
    section: String,
    what: String,
    lines: Vec<(&'static str, Vec<String>, String)>,
}

impl PPSRecord {
    /// The values after `after` on this part's `<field>` line, with the line
    /// itself for the panic message.
    fn raw(&self, field: &str) -> (&[String], &str) {
        self.lines
            .iter()
            .find(|(label, _, _)| *label == field)
            .map(|(_, values, line)| (values.as_slice(), line.as_str()))
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's {} part records no {field} line",
                    self.section, self.what
                )
            })
    }

    /// One value of one line, panicking when the line carries another count.
    fn one(&self, field: &str) -> (&str, &str) {
        let (values, line) = self.raw(field);
        assert_eq!(
            values.len(),
            1,
            "the {} line carries {} values: {line}",
            field,
            values.len()
        );
        (&values[0], line)
    }

    /// The flag word, as the number the eight hex digits the recording carries
    /// hold.
    fn flags(&self) -> u32 {
        let (word, line) = self.one("-flags");
        pps_word_flags(word, line)
    }

    /// A stored `0`/`1` line.
    fn bit(&self, field: &str) -> bool {
        let (word, line) = self.one(field);
        pps_bit(word, line)
    }

    /// A stored integer line.
    fn integer(&self, field: &str) -> i32 {
        let (word, line) = self.one(field);
        pps_int(word, line)
    }

    /// A stored byte line, which is what the shape type and the click action
    /// are on both sides.
    fn byte(&self, field: &str) -> u8 {
        let (word, line) = self.one(field);
        pps_byte(word, line)
    }

    /// The sit target's three-field offset.
    fn position(&self) -> [f32; 3] {
        let (values, line) = self.raw("-sittarget-pos");
        assert_eq!(
            values.len(),
            3,
            "a sit target offset is three floats: {line}"
        );
        [
            pps_float(&values[0], line),
            pps_float(&values[1], line),
            pps_float(&values[2], line),
        ]
    }

    /// The sit target's stored rotation, four floats.
    fn rotation(&self) -> [f32; 4] {
        let (values, line) = self.raw("-sittarget-rot");
        assert_eq!(values.len(), 4, "a stored rotation is four floats: {line}");
        [
            pps_float(&values[0], line),
            pps_float(&values[1], line),
            pps_float(&values[2], line),
            pps_float(&values[3], line),
        ]
    }

    /// The four material floats in `llGetPhysicsMaterial`'s order: gravity
    /// modifier, restitution, friction, density.
    fn material(&self) -> [f32; 4] {
        let (values, line) = self.raw("-material");
        assert_eq!(values.len(), 4, "a material is four floats: {line}");
        [
            pps_float(&values[0], line),
            pps_float(&values[1], line),
            pps_float(&values[2], line),
            pps_float(&values[3], line),
        ]
    }

    /// The group's damage.
    fn damage(&self) -> f32 {
        pps_float(self.one("-damage").0, self.raw("-damage").1)
    }

    /// The part's collision sound key, as the dashed text the recording carries.
    fn collision_sound(&self) -> Uuid {
        let (word, line) = self.one("-collisionsound");
        word.parse().unwrap_or_else(|error| {
            panic!("a collision sound key does not parse ({error}): {line}")
        })
    }

    /// The part's derived collision sound type: the pin's `sbyte`, `-1`, `0` or
    /// `1`, and the one field the recording witnesses that no column carries.
    fn collision_sound_type(&self) -> i8 {
        let (word, line) = self.one("-collisiontype");
        word.parse().unwrap_or_else(|error| {
            panic!("a collision sound type does not parse ({error}): {line}")
        })
    }

    /// The part's collision sound volume, clamped by the setter it came through.
    fn collision_volume(&self) -> f32 {
        pps_float(
            self.one("-collisionvolume").0,
            self.raw("-collisionvolume").1,
        )
    }

    /// The part's angular velocity, three floats.
    fn omega(&self) -> [f32; 3] {
        let (values, line) = self.raw("-omega");
        assert_eq!(
            values.len(),
            3,
            "an angular velocity is three floats: {line}"
        );
        [
            pps_float(&values[0], line),
            pps_float(&values[1], line),
            pps_float(&values[2], line),
        ]
    }
}

/// One recorded section: its name, engine, script hash, the said lines in the
/// order they fired with their channels, and the parts' stored state after it.
struct PPSSection {
    name: String,
    engine: String,
    script: String,
    says: Vec<(i32, Vec<u8>)>,
    states: Vec<PPSRecord>,
}

impl PPSSection {
    /// One part's recorded state by its label, panicking when the section does
    /// not record it.
    fn state(&self, what: &str) -> &PPSRecord {
        self.states
            .iter()
            .find(|record| record.what == what)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section records no {what} part; it records {:?}",
                    self.name,
                    self.states
                        .iter()
                        .map(|record| record.what.as_str())
                        .collect::<Vec<_>>()
                )
            })
    }

    /// The said lines on one channel, in the order they fired.
    fn spoken(&self, channel: i32) -> Vec<&Vec<u8>> {
        self.says
            .iter()
            .filter(|(said, _)| *said == channel)
            .map(|(_, bytes)| bytes)
            .collect()
    }

    /// The said lines on every channel but the two the cases use.
    fn elsewhere(&self) -> Vec<i32> {
        self.says
            .iter()
            .map(|(channel, _)| *channel)
            .filter(|channel| *channel != 0 && *channel != PPS_DEBUG_CHANNEL)
            .collect()
    }
}

/// The recording's one script and its case list, which all three sections run.
struct PPSScript {
    source: &'static str,
    hash: String,
    cases: usize,
}

/// The recording and its two input files, every tie checked: the digest over the
/// recording, the pin, the engine, each section's script hash against the one
/// script, the per-section case count against the case list, and the shape —
/// three sections in the order the oracle runs them, the labels each records,
/// every one of the fifteen state lines on every one of them, and no say on a
/// channel but the two.
fn pps_recording() -> (Vec<PPSSection>, PPSScript) {
    let text = include_str!("../../../../../fixtures/script-oracle/prim-params-physics-sit.txt");
    let digest =
        include_str!("../../../../../fixtures/script-oracle/prim-params-physics-sit.sha256");
    assert_eq!(
        pps_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let source = include_str!("../../../../../fixtures/script-oracle/prim-params-physics-sit.lsl");
    let cases =
        include_str!("../../../../../fixtures/script-oracle/prim-params-physics-sit-cases.txt");
    let case_count = cases.lines().filter(|line| !line.is_empty()).count();
    assert!(case_count > 0, "the case list is empty");
    let script = PPSScript {
        source,
        hash: pps_sha256(source.as_bytes()),
        cases: case_count,
    };

    let mut sections: Vec<PPSSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let label = words
            .next()
            .unwrap_or_else(|| panic!("a recording line is empty, which the writer never emits"));
        match label {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(PPS_PIN),
                    "prim-params-physics-sit.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                let name = pps_word(&mut words, "a section name", line).to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(PPSSection {
                    engine: String::new(),
                    script: String::new(),
                    name,
                    says: Vec::new(),
                    states: Vec::new(),
                });
            }
            "engine" => {
                let engine = pps_word(&mut words, "an engine name", line).to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    engine, PPS_ENGINE,
                    "prim-params-physics-sit.txt was not recorded on the pinned Phlox engine"
                );
                pps_current(&mut sections, line).engine = engine;
            }
            "script" => {
                let hash = pps_word(&mut words, "a script hash", line).to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                pps_current(&mut sections, line).script = hash;
            }
            "said" => {
                let channel = pps_int(pps_word(&mut words, "a channel", line), line);
                let bytes = pps_hex(pps_word(&mut words, "a hex message", line), line);
                assert!(words.next().is_none(), "a said line has extra words");
                pps_current(&mut sections, line).says.push((channel, bytes));
            }
            other => {
                let (what, field) = pps_state_label(other)
                    .unwrap_or_else(|| panic!("a recording line this parse does not know: {line}"));
                assert!(!what.is_empty(), "a state line names no part: {line}");
                let rest: Vec<String> = words.map(str::to_owned).collect();
                assert!(
                    rest.len() >= 2,
                    "a state line carries no value after its separator: {line}"
                );
                assert_eq!(rest[0], "after", "a state line's separator moved: {line}");
                let record = pps_current(&mut sections, line);
                let section = record.name.clone();
                if let Some(existing) = record.states.iter().position(|entry| entry.what == what) {
                    let entry = &mut record.states[existing];
                    assert!(
                        !entry.lines.iter().any(|(label, _, _)| *label == field),
                        "the {section} section's {what} part records {field} twice: {line}"
                    );
                    entry
                        .lines
                        .push((field, rest[1..].to_vec(), line.to_owned()));
                } else {
                    record.states.push(PPSRecord {
                        section,
                        what: what.to_owned(),
                        lines: vec![(field, rest[1..].to_vec(), line.to_owned())],
                    });
                }
            }
        }
    }

    assert_eq!(
        sections.len(),
        PPS_SECTIONS.len(),
        "the recording holds {} sections, the oracle runs {}",
        sections.len(),
        PPS_SECTIONS.len()
    );
    for (section, (name, labels)) in sections.iter().zip(PPS_SECTIONS) {
        assert_eq!(section.name, name, "the recording's section order moved");
        assert!(
            !section.engine.is_empty(),
            "the {name} section records no engine"
        );
        assert_eq!(
            section.script, script.hash,
            "the {name} section's script is not the one file the oracle writes"
        );
        assert!(
            section.elsewhere().is_empty(),
            "the {name} section said on channel(s) {:?}",
            section.elsewhere()
        );
        assert_eq!(
            section.spoken(0).len(),
            script.cases,
            "the {name} section said {} channel-0 lines, the case list holds {}",
            section.spoken(0).len(),
            script.cases
        );
        assert_eq!(
            section.spoken(PPS_DEBUG_CHANNEL).len(),
            PPS_SHOUTS,
            "the {name} section shouted {} times, the walk's two stops are {}",
            section.spoken(PPS_DEBUG_CHANNEL).len(),
            PPS_SHOUTS
        );
        let recorded: Vec<&str> = section
            .states
            .iter()
            .map(|record| record.what.as_str())
            .collect();
        assert_eq!(
            recorded.as_slice(),
            labels,
            "the {name} section records parts in another order or another set"
        );
        for record in &section.states {
            for field in PPS_FIELDS {
                record.raw(field);
            }
        }
    }

    (sections, script)
}

/// The section the parse is filling: every line but `pin` belongs to the section
/// above it, and a line before any section fails the test.
fn pps_current<'a>(sections: &'a mut [PPSSection], line: &str) -> &'a mut PPSSection {
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a {line} line before any section"))
}

/// The state line's part label and its field, or `None` for a line that is
/// neither. No field is a suffix of another — `-flags` is not a suffix of
/// `-sitflags`, whose label ends in `sitflags` — so the first match is the only
/// match and the order of `PPS_FIELDS` does not matter.
fn pps_state_label(label: &str) -> Option<(&str, &'static str)> {
    PPS_FIELDS
        .iter()
        .copied()
        .find_map(|field| label.strip_suffix(field).map(|what| (what, field)))
}

/// One word of a line, panicking with the line when it is missing.
fn pps_word<'a>(words: &mut impl Iterator<Item = &'a str>, label: &str, line: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("the {label} is missing: {line}"))
}

fn pps_int(word: &str, line: &str) -> i32 {
    word.parse()
        .unwrap_or_else(|error| panic!("an integer does not parse ({error}): {line}"))
}

fn pps_byte(word: &str, line: &str) -> u8 {
    word.parse()
        .unwrap_or_else(|error| panic!("a byte does not parse ({error}): {line}"))
}

fn pps_float(word: &str, line: &str) -> f32 {
    word.parse()
        .unwrap_or_else(|error| panic!("a float does not parse ({error}): {line}"))
}

/// A recorded flag word, as the eight hex digits the recording carries. The
/// width is checked here rather than at the comparison, so a word the writer
/// changed shape fails where it is read and not as a mismatch of two numbers.
fn pps_word_flags(word: &str, line: &str) -> u32 {
    assert_eq!(word.len(), 8, "a flag word is not eight hex digits: {line}");
    u32::from_str_radix(word, 16)
        .unwrap_or_else(|error| panic!("a flag word does not parse ({error}): {line}"))
}

/// A stored `0`/`1` line. Anything else fails here rather than reading as false.
fn pps_bit(word: &str, line: &str) -> bool {
    match word {
        "0" => false,
        "1" => true,
        other => panic!("a stored flag is neither 0 nor 1 ({other}): {line}"),
    }
}

fn pps_hex(text: &str, line: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a hex string has a half byte: {line}"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("a hex byte does not parse ({error}): {line}"))
        })
        .collect()
}

fn pps_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The omega figures the recording itself carries ────────────────────────────
//
// `-omega` is the one stored line whose expected value is not the recorded one,
// and the reason is the two harnesses' and not the port's. The pin's oracle
// harness registers its physics module with no backend, so every part it ran
// holds a `NullPhysicsActor` whose `IsPhysical` is hardcoded false
// (`PhysicsActor.cs` 218-220, 783-787) and `PrimTargetOmega`'s test at 11220
// fails: this set's own source says the physical-actor branch
// (`LSLSystemAPI.cs` 11220-11222) is the one "no harness prim takes"
// (`Sets/PrimParamsPhysicsSit.cs` 57-58). Ferroan's replay region starts a real
// worker (`frame/run.rs` 504-509) and places the flagged root's body at startup
// (539), so 11222 runs and the gain enters the rate.
//
// So each part's expected figure is derived here from the axis, spin rate and
// gain **the pin's own read answered for that write**, through the pin's two
// branches written out below rather than through `look_at::target_omega`, which
// is the code under test. The recording is still compared for every part: the
// 11223 branch has to reproduce its own recorded `-omega` line, and that check
// is what witnesses the figures are the ones the write used. Q465's module note
// states the standing answer for a harness that runs no live physics — what the
// worker does is proved beside the recording rather than by it
// (`frame/scene_velocity_mass.rs` 68-72) — here by the fifteen tests in
// `frame/tests/velocity_mass_worker.rs`. Closing the divergence needs the
// harness to hold a backend, a `cargo xtask script-oracle generate` re-run over
// every set; `docs/found/Q889.md` names the cost and the row that would carry
// it.

/// One float of the harness's own exact text, as `F` in
/// `fixtures/script-oracle/prim-params-physics-sit.lsl` writes it: a sign, then
/// `nan`, `inf` or `0`, or a 24-bit significand in decimal, `p`, and the power of
/// two that scales it — `+8388608p-23` is 1.0 and `+12582912p-22` is 3.0. The
/// form never rounds, so the parse is exact: the significand is an integer of at
/// most 24 bits and the scaling is a power of two.
fn pps_exact_float(text: &str, line: &str) -> f32 {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => match text.strip_prefix('+') {
            Some(rest) => (false, rest),
            // `F` writes the three specials without a sign, so an unsigned text
            // is one of them or a figure this parse does not know.
            None => (false, text),
        },
    };
    let value = match rest {
        "nan" => f32::NAN,
        "inf" => f32::INFINITY,
        "0" => 0.0,
        _ => {
            let (significand, power) = rest
                .split_once('p')
                .unwrap_or_else(|| panic!("a harness float carries no power of two: {line}"));
            let significand: f64 = significand.parse().unwrap_or_else(|error| {
                panic!("a harness float's significand does not parse ({error}): {line}")
            });
            let power: i32 = power.parse().unwrap_or_else(|error| {
                panic!("a harness float's power of two does not parse ({error}): {line}")
            });
            // The narrowing is exact and not a rounding: `F` normalizes into
            // [1, 2) and writes 24 significand bits, so the product is a
            // 24-bit significand scaled by a power of two, which is what an
            // `f32` holds.
            (significand * 2f64.powi(power)) as f32
        }
    };
    if negative { -value } else { value }
}

/// One `V` vector of the harness's own text: `<x,y,z>`, each component through
/// `F` and no fourth.
fn pps_vector(text: &str, line: &str) -> [f32; 3] {
    let inner = text
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or_else(|| panic!("a harness vector is not bracketed: {line}"));
    let mut components = inner.split(',');
    let mut out = [0.0f32; 3];
    for (index, slot) in out.iter_mut().enumerate() {
        let component = components
            .next()
            .unwrap_or_else(|| panic!("a harness vector carries no component {index}: {line}"));
        *slot = pps_exact_float(component, line);
    }
    assert!(
        components.next().is_none(),
        "a harness vector carries a fourth component: {line}"
    );
    out
}

/// One `|<type>:<value>` field of an `R` read, checked for the type the entry
/// must carry and answered as its text. The type is what tells the two no-op
/// reads apart, so it is compared and not skipped
/// (`Sets/PrimParamsPhysicsSit.cs` 30-38).
fn pps_typed<'a>(field: Option<&'a str>, want: i32, line: &'a str) -> &'a str {
    let field = field.unwrap_or_else(|| panic!("an R read's entry is missing: {line}"));
    let (kind, value) = field
        .split_once(':')
        .unwrap_or_else(|| panic!("an R read's entry carries no type: {line}"));
    let kind: i32 = kind
        .parse()
        .unwrap_or_else(|error| panic!("an R read's entry type does not parse ({error}): {line}"));
    assert_eq!(
        kind, want,
        "an R read's entry carries type {kind}, not {want}: {line}"
    );
    value
}

/// One rule-32 read as the harness's `R` writes it: the entry count, then
/// `|<type>:<value>` per entry, and the three are `llGetPrimitiveParams([32])`'s
/// or `llGetLinkPrimitiveParams`'s answer — the axis, the spin rate and the gain.
fn pps_omega_read(text: &str, line: &str) -> ([f32; 3], f32, f32) {
    let mut fields = text.split('|');
    let count = fields
        .next()
        .unwrap_or_else(|| panic!("an R read carries no count: {line}"));
    assert_eq!(
        count, "3",
        "a rule-32 read holds three entries, not {count}: {line}"
    );
    let axis = pps_vector(pps_typed(fields.next(), 5, line), line);
    let spinrate = pps_exact_float(pps_typed(fields.next(), 2, line), line);
    let gain = pps_exact_float(pps_typed(fields.next(), 2, line), line);
    assert!(
        fields.next().is_none(),
        "a rule-32 read carries a fourth entry: {line}"
    );
    (axis, spinrate, gain)
}

/// The section's `link-omega` said line, as text. It is the script's last omega
/// write and the one every recorded `-omega` line in the section answers from.
fn pps_link_omega_text(section: &PPSSection) -> &str {
    let mut found: Option<&[u8]> = None;
    for (channel, bytes) in &section.says {
        if *channel != 0 || !bytes.starts_with(b"link-omega ") {
            continue;
        }
        assert!(
            found.is_none(),
            "the {} section said more than one link-omega line",
            section.name
        );
        found = Some(bytes);
    }
    let bytes = found.unwrap_or_else(|| {
        panic!(
            "the {} section said no link-omega line, so no recorded omega has figures to answer from",
            section.name
        )
    });
    std::str::from_utf8(bytes).unwrap_or_else(|error| {
        panic!(
            "the {} section's link-omega line is not UTF-8 ({error})",
            section.name
        )
    })
}

/// The axis, spin rate and gain of the omega write every recorded `-omega` line
/// in this section answers from.
///
/// `LinkOmega()` is `llSetLinkPrimitiveParams(-1, [32, <0,1,0>, 1.0, 2.0])`, one
/// call naming every prim with one set of figures, and its said line is
/// `R3([32]) + " / " + RL(2, [32])` — the read of the part the script ran in and
/// the read of link 2, which a group of one does not hold and the line answers as
/// its count alone, `0`. `PrimOmega` (`LSLSystemAPI.cs` 11244-11259) answers the
/// entry `PrimTargetOmega` left for that part while the part's angular velocity
/// still equals it (11247), and answers it in SL's form and not as written: the
/// axis normalized and the spin rate multiplied by that axis's length
/// (11249-11252). This set's written axis is `<0,1,0>`, whose length is exactly
/// 1.0, so both answers are the write's own numbers here and the two products
/// below are exact. The parse reads the form the capture carries rather than one
/// assumed; a set written with a non-unit axis would carry a normalized axis and
/// a rescaled rate, still that write's figures but no longer bit-for-bit the ones
/// `PrimTargetOmega` multiplied, and the two products below would then sit within
/// a rounding of the recorded line instead of equal to it.
///
/// One section's two reads are that one call's figures and must agree; the check
/// is the witness that the `-1` selector reached every prim the section records.
/// In `linkset-child` the host **is** the child and link 2 is the child too, so
/// the recording carries no read of the root there: that part answers from the
/// same figures, and the 11223 check at its comparison is what witnesses them —
/// the pin's own else branch over them has to reproduce the root's recorded line
/// or the run fails.
fn pps_omega_figures(section: &PPSSection) -> ([f32; 3], f32, f32) {
    let line = pps_link_omega_text(section);
    // The channel-0 line carries `"name " + answer`, the name being the case
    // (`Sets/PrimParamsPhysicsSit.cs` 17-22), so the two reads are behind the
    // case's own name.
    let answer = line.strip_prefix("link-omega ").unwrap_or_else(|| {
        panic!(
            "the {} section's link-omega line carries no answer: {line}",
            section.name
        )
    });
    let mut reads = answer.split(" / ");
    let host = reads.next().unwrap_or_else(|| {
        panic!(
            "the {} section's link-omega line carries no read: {line}",
            section.name
        )
    });
    let link = reads.next().unwrap_or_else(|| {
        panic!(
            "the {} section's link-omega line carries one read, not the host's and link 2's: {line}",
            section.name
        )
    });
    assert!(
        reads.next().is_none(),
        "the {} section's link-omega line carries more than two reads: {line}",
        section.name
    );
    let host = pps_omega_read(host, line);
    if link.trim() == "0" {
        return host;
    }
    let link = pps_omega_read(link, line);
    assert_eq!(
        host, link,
        "the {} section's two rule-32 reads disagree, so the one `-1` write its script makes did not reach every prim the section records: {line}",
        section.name
    );
    host
}

/// The pin's 11223 branch, `PrimTargetOmega`'s else arm
/// (`LSLSystemAPI.cs` 11223): a gain of zero stops the spin and the gain
/// otherwise does not enter, the axis times the spin rate as it lies. This is the
/// branch the recording carries, and `pps_omega_figures`'s figures are read from
/// the same write.
fn pps_else_branch_omega(axis: [f32; 3], spinrate: f32, gain: f32) -> [f32; 3] {
    if gain == 0.0 {
        return [0.0, 0.0, 0.0];
    }
    [axis[0] * spinrate, axis[1] * spinrate, axis[2] * spinrate]
}

/// The pin's 11222 branch (`LSLSystemAPI.cs` 11222), the one this replay's region
/// takes because its worker places the flagged root's body: the gain scales the
/// spin rate before it scales the axis, and the axis is still not normalized. A
/// gain of zero stops the spin here through the rate rather than through 11223's
/// `==`.
fn pps_physical_branch_omega(axis: [f32; 3], spinrate: f32, gain: f32) -> [f32; 3] {
    let rate = spinrate * gain;
    [axis[0] * rate, axis[1] * rate, axis[2] * rate]
}

/// One stored part for the replay: a blank part with the given uuid, link number,
/// placement and rotation, and the rezzed script's running LSL item when the
/// section rezzes into it.
fn pps_part(
    uuid: u128,
    link_num: i32,
    at: [f32; 3],
    rotation: [f32; 4],
    offset: [f32; 3],
    script_item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.link_num = link_num;
    part.group_position = at;
    part.rotation = rotation;
    part.offset = offset;
    if let Some(item) = script_item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one group with the given parts, the first of them the root as
/// the store's own admission reads it.
fn pps_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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

/// The region start of one stored item through the frame, collecting the whole
/// say sequence off the sink until the section's channel-0 count has arrived.
///
/// The region start answers one drive, not the whole sequence, and the pin's
/// non-fast setter form closes with its `ScriptSleep(200)`, so the collection
/// runs to the recorded count rather than taking the first drive's readout — the
/// accommodation Q501's, Q503's and the texture replay's make for the same sleep.
/// A fault or a kill fails the run here.
fn start_pps_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
    expected: usize,
) -> Vec<HostSay> {
    start_pps_script_with_debug(frame, part, item, source, expected, 0)
}

/// [`start_pps_script`] that also waits for `expected_debug` debug-channel lines
/// before it stops collecting. A section whose rule bodies miss speaks those
/// lines inside the call — the answer carries them and the shim speaks them
/// before it pushes — so they arrive ahead of the channel-0 say the same slice
/// carries; the collection counts notes rather than order, and the extra count
/// keeps it running until the debug lines have arrived instead of reading a race
/// if they land in a later batch. With `expected_debug` zero the wait is the
/// channel-0 count alone, as before.
fn start_pps_script_with_debug(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
    expected: usize,
    expected_debug: usize,
) -> Vec<HostSay> {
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
    match outcome {
        RegionScriptOutcome::Started { .. } => {}
        other => panic!("the section did not start: {other:?}"),
    }
    let mut said: Vec<HostSay> = Vec::new();
    let mut spoken = 0;
    let mut spoken_debug = 0;
    while spoken < expected || spoken_debug < expected_debug {
        match rx.recv_timeout(PPS_WAIT) {
            Ok(RegionNote::Says(says)) => {
                spoken += says.iter().filter(|say| say.channel == 0).count();
                spoken_debug += says
                    .iter()
                    .filter(|say| say.channel == PPS_DEBUG_CHANNEL)
                    .count();
                said.extend(says);
            }
            // The ran-event trace rides the drives; this collection carries the
            // section's says.
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(fault)) => panic!("the section's script faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => {
                panic!("the section's script was killed: {message}")
            }
            Err(error) => panic!(
                "the section said {} of its {} channel-0 and {} of its {} debug lines, then no more arrived: {error}",
                spoken, expected, spoken_debug, expected_debug,
            ),
        }
    }
    said
}

/// Every channel-0 and every debug-channel said line against the recording in
/// the order the pin spoke each, and no say on a third channel.
///
/// Collected rather than asserted one by one, so one run reports every line the
/// section got wrong and not only the first.
fn assert_pps_said(what: &str, section: &PPSSection, got: &[HostSay]) {
    let mut wrong: Vec<String> = Vec::new();
    for channel in [0, PPS_DEBUG_CHANNEL] {
        let want = section.spoken(channel);
        let spoken: Vec<&HostSay> = got.iter().filter(|say| say.channel == channel).collect();
        if spoken.len() != want.len() {
            wrong.push(format!(
                "the {what} section said {} lines on channel {channel}, the pin recorded {}",
                spoken.len(),
                want.len()
            ));
        }
        for (index, (say, bytes)) in spoken.iter().zip(want.iter()).enumerate() {
            if &say.message != *bytes {
                wrong.push(format!(
                    "the {what} channel-{channel} line {index}: Ferroan says {:?}, the pin recorded {:?}",
                    String::from_utf8_lossy(&say.message),
                    String::from_utf8_lossy(bytes)
                ));
            }
        }
    }
    let other: Vec<i32> = got
        .iter()
        .map(|say| say.channel)
        .filter(|channel| *channel != 0 && *channel != PPS_DEBUG_CHANNEL)
        .collect();
    if !other.is_empty() {
        wrong.push(format!("the {what} section said on channel(s) {other:?}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One part's recorded state against the stored part the frame's scene call
/// wrote, field by field. `copied` says the pin's group copy reached this part —
/// its recorded word is the root's effective word and not the part's own, so the
/// one bit [`PPS_GROUP_COPY_BIT`] is allowed to differ and every other bit is
/// not. `figures` are the axis, spin rate and gain of the omega write this
/// section's own read names, and every field but `-omega` is the recorded value
/// compared as it stands.
fn assert_pps_state(
    frame: &TerrainFrame,
    uuid: u128,
    record: &PPSRecord,
    copied: bool,
    figures: ([f32; 3], f32, f32),
) {
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(uuid))
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live in the frame"));
    let recorded = record.flags();
    if copied {
        // The allowance is one bit and it is not free: the recorded word has to
        // carry it, or there is nothing to allow and a word Ferroan invented
        // would read as agreement with one the pin never wrote.
        assert_ne!(
            recorded & PPS_GROUP_COPY_BIT,
            0,
            "the {} part's recorded word carries no group-copy bit to allow",
            record.what
        );
        assert_eq!(
            part.flags,
            recorded & !PPS_GROUP_COPY_BIT,
            "the {} part's flag word differs beyond the group copy's bit",
            record.what
        );
    } else {
        assert_eq!(
            part.flags, recorded,
            "the {} part's flag word differs",
            record.what
        );
    }
    assert_eq!(
        part.allow_unsit,
        record.bit("-allowunsit"),
        "the {} part's allow-unsit differs",
        record.what
    );
    assert_eq!(
        part.scripted_sit_only,
        record.bit("-scriptedsitonly"),
        "the {} part's scripted-sit-only differs",
        record.what
    );
    assert_eq!(
        part.sit_flags_stored,
        record.integer("-sitflags"),
        "the {} part's stored sit flags differ",
        record.what
    );
    assert_eq!(
        part.sit_target_active,
        record.bit("-sittarget-set"),
        "the {} part's sit target state differs",
        record.what
    );
    assert_eq!(
        part.sit_target_position,
        record.position(),
        "the {} part's sit target offset differs",
        record.what
    );
    assert_eq!(
        part.sit_target_rotation,
        record.rotation(),
        "the {} part's sit target rotation differs",
        record.what
    );
    assert_eq!(
        part.physics_shape_type,
        record.byte("-shape"),
        "the {} part's physics shape type differs",
        record.what
    );
    assert_eq!(
        part.click_action,
        record.byte("-clickaction"),
        "the {} part's click action differs",
        record.what
    );
    assert_eq!(
        [
            part.gravity_modifier,
            part.restitution,
            part.friction,
            part.density,
        ],
        record.material(),
        "the {} part's material differs",
        record.what
    );
    // The one float the run can leave a NaN on, and the reason is FIX 3: a
    // `Math.Clamp` lets one through and `Math.Max` answers it, so both sides
    // hold one and `==` would answer false for two of them.
    let damage = frame.objects.part_damage(local).unwrap_or(0.0);
    let recorded = record.damage();
    assert!(
        pps_damage_eq(damage, recorded),
        "the {} part's group damage differs: {} recorded, {} stored",
        record.what,
        recorded,
        damage
    );
    assert_eq!(
        part.collision_sound,
        record.collision_sound(),
        "the {} part's collision sound differs",
        record.what
    );
    assert_eq!(
        part.collision_sound_type,
        record.collision_sound_type(),
        "the {} part's collision sound type differs",
        record.what
    );
    assert_eq!(
        part.collision_sound_volume,
        record.collision_volume(),
        "the {} part's collision sound volume differs",
        record.what
    );
    // The one stored line whose expected value is not the recorded one, and the
    // reason stands at `pps_omega_figures`. Both figures are the pin's own
    // branches over the figures this part's section read names, written out here
    // and not taken from `look_at::target_omega`, which is the code under test.
    //
    // The recording is still compared for this part, and the first assertion is
    // what witnesses the derivation is not vacuous: the pin's 11223 branch over
    // the same figures has to reproduce the `-omega` line this part recorded. So
    // figures belonging to another write, a parse that misreads them, or a
    // recording whose harness grew a backend and began carrying 11222 all fail
    // here rather than passing quietly on a constant nobody compares any more.
    let (axis, spinrate, gain) = figures;
    let recorded_omega = record.omega();
    let pin_omega = pps_else_branch_omega(axis, spinrate, gain);
    assert_eq!(
        pin_omega, recorded_omega,
        "the {} part's recorded omega is not the pin's 11223 branch over the figures its section's own rule-32 read names: the pin recorded {recorded_omega:?}, 11223 answers {pin_omega:?}",
        record.what
    );
    // Where the two branches answer alike — a gain of 0 or of 1 — this compares
    // the recorded figure and nothing is excepted; where they part, it compares
    // the figure this region's worker makes the part store.
    assert_eq!(
        part.angular_velocity,
        pps_physical_branch_omega(axis, spinrate, gain),
        "the {} part's angular velocity is not the pin's 11222 branch over the same figures, which is what its worker's body makes it store: the pin recorded {recorded_omega:?}",
        record.what
    );
}

/// Two recorded-or-stored floats that agree. `==` for every pair but one, where
/// FIX 3's NaN case leaves both sides non-number and `==` would answer false for
/// two values that are the same fact.
fn pps_damage_eq(actual: f32, expected: f32) -> bool {
    if actual.is_nan() || expected.is_nan() {
        actual.is_nan() && expected.is_nan()
    } else {
        actual == expected
    }
}

/// One section's whole replay: build the frame the pin's harness built, run the
/// one script into the host the pin rezzed it into, and compare every say line
/// and every stored line.
fn pps_run(position: usize) {
    let (sections, script) = pps_recording();
    let section = &sections[position];
    let (name, labels) = PPS_SECTIONS[position];
    assert_eq!(section.name, name, "the recording's section order moved");
    let item = PPS_SCRIPT_ITEMS[position];
    // The lone prim is the group's root and its own host. The two linkset
    // sections are the same two prims with the script in one or the other, and
    // the root is turned so the child's offset is not the root's.
    let (root_script, child_script, host) = match name {
        "box" => (Some(item), None, PPS_ROOT_UUID),
        "linkset-root" => (Some(item), None, PPS_ROOT_UUID),
        "linkset-child" => (None, Some(item), PPS_CHILD_UUID),
        other => panic!("the recording's section is {other}, which this replay does not build"),
    };
    let parts = if name == "box" {
        vec![pps_part(
            PPS_ROOT_UUID,
            1,
            PPS_AT,
            PPS_IDENTITY,
            [0.0; 3],
            root_script,
        )]
    } else {
        vec![
            pps_part(
                PPS_ROOT_UUID,
                1,
                PPS_AT,
                PPS_ROOT_ROT,
                [0.0; 3],
                root_script,
            ),
            pps_part(
                PPS_CHILD_UUID,
                2,
                PPS_AT,
                PPS_IDENTITY,
                PPS_CHILD_OFFSET,
                child_script,
            ),
        ]
    };
    let frame = pps_frame(parts);
    let says = start_pps_script(
        &frame,
        Uuid::from_u128(host),
        item,
        script.source,
        section.spoken(0).len(),
    );
    assert_pps_said(name, section, &says);
    // The figures of this section's one omega write, read off the pin's own rule-32
    // read for it, so every part's expected `-omega` is derived from the capture
    // and checked against that part's recorded line rather than against one figure
    // the whole file shares.
    let figures = pps_omega_figures(section);
    for label in labels {
        // The pin's group copy writes the root's effective word onto every part
        // that is not the root, and that word carries `InventoryEmpty` exactly
        // when the root holds no items. This replay gives a part an item only
        // where the pin rezzed its script into it, so the copy's bit reaches a
        // recorded child in the one section whose host is the child and in no
        // other: the box is its own group's root, and the linkset with the
        // script in the root has a root that is not empty.
        let copied = *label == "child" && root_script.is_none();
        assert_pps_state(
            &frame,
            if *label == "child" {
                PPS_CHILD_UUID
            } else {
                PPS_ROOT_UUID
            },
            section.state(label),
            copied,
            figures,
        );
    }
}

/// The lone prim: every rule at its initial read, the object-wide three and
/// their reads and all three written at once, the two no-op writes, the shape
/// type, the material's two masks, the sit bits and flags, the click action,
/// the sit target's four cases, the damage clamp's regions, the seven wrong
/// types with what applied before the refusal, the walk's two stops and the
/// four link selectors over a group of one.
#[test]
fn the_box_section_matches_the_phlox_recording() {
    pps_run(0);
}

/// The linkset with the script in the group's root: the same script, the root's
/// own refusal of `PHYS_SHAPE_NONE` in place, and the link selectors reaching
/// the child as well as the host.
#[test]
fn the_linkset_root_section_matches_the_phlox_recording() {
    pps_run(1);
}

/// The same linkset with the script in its child: the host is the part that is
/// not the root, so the shape refusal does not fall and the `-1` selector names
/// both prims from the child's side.
#[test]
fn the_linkset_child_section_matches_the_phlox_recording() {
    pps_run(2);
}

/// The one shape of `PRIM_OMEGA` the recording carries no line for, so the one
/// shape this row witnesses outside it.
///
/// The rule's two rates are the only float reading in its file that is not the
/// strict `PrimFloat` (`LSLSystemAPI.cs` 7324-7333): the pin wraps them in one
/// `try` around `(float)Convert.ToDouble` (8062-8067) whose `catch` skips the
/// rule, so a rate that is a text carrying a double spins the prim and a rate
/// that is a vector leaves it alone. No recorded case writes anything but a
/// number into a rate slot — `bad-omega-str`, the one that writes a text, puts
/// its `"x"` in the axis, which 8060 refuses on either reading — and the strict
/// reader `PRIM_DAMAGE`, `PRIM_COLLISION_SOUND` and `PRIM_PHYSICS_MATERIAL`'s
/// four take would have skipped the first write below and left the part still.
#[test]
fn a_text_rate_spins_the_prim_and_a_vector_rate_leaves_it() {
    let frame = pps_frame(vec![pps_part(
        PPS_TEXT_UUID,
        1,
        PPS_AT,
        PPS_IDENTITY,
        [0.0; 3],
        Some(PPS_TEXT_ITEM),
    )]);
    let says = start_pps_script(
        &frame,
        Uuid::from_u128(PPS_TEXT_UUID),
        PPS_TEXT_ITEM,
        r#"default {
    state_entry() {
        llSetPrimitiveParams([32, <0.0, 0.0, 1.0>, "2.0", 1.0]);
        llSetPrimitiveParams([32, <0.0, 0.0, 1.0>, <1.0, 0.0, 0.0>, 1.0]);
        llSay(0, "text-rate");
    }
}"#,
        1,
    );
    assert_eq!(
        says.len(),
        1,
        "the witness script spoke more than its one channel-0 line"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(PPS_TEXT_UUID))
        .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_TEXT_UUID));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part is not live in the frame"));
    // The text rate converted: `<0,0,1>` at a spin rate of 2.0, the gain 1.0
    // leaving the axis's own scale alone, which is `target_omega`'s else branch.
    assert_eq!(part.angular_velocity, [0.0, 0.0, 2.0]);
    // The vector rate was refused, so the entry still describes the first write
    // and not a zero spin rate a permissive reading would have taken from it.
    assert_eq!(
        frame.objects.prim_omega(local),
        Some(([0.0, 0.0, 1.0], 2.0, 1.0)),
        "the stored spin does not describe the write the prim took"
    );
}

/// `llTargetOmega` records the spin it was given through the pin's one shared
/// setter — `LSLSystemAPI.cs` 11204-11208 into `PrimTargetOmega`
/// 11218-11226 — so `PRIM_OMEGA`'s read answers the gain that function asked
/// for and not the 1 the scene synthesises off an angular velocity alone
/// (`LSLSystemAPI.cs` 11252, and Q504's review, whose running script read
/// `1.000000` where the pin answers `0.25`).
///
/// The second write is the shape the review names: "including writes that
/// leave angular velocity unchanged". A gain plays no part in the nonphysical
/// omega, so `<0,0,1>` at a rate of 2.0 lands on `(0,0,2.0)` twice and
/// `UpdateAngularVelocity`'s `NotEqual` gate (`SceneObjectPart.cs`
/// 1076-1083) offers nothing the second time, while the pin's `AddOrUpdate`
/// (11225) still takes the entry. A read that synthesised the gain off the
/// omega would answer 1.0, and one that kept only the first write's entry
/// would answer 0.25.
#[test]
fn ll_target_omega_records_the_gain_and_a_write_that_changes_nothing() {
    let frame = pps_frame(vec![pps_part(
        PPS_TEXT_UUID,
        1,
        PPS_AT,
        PPS_IDENTITY,
        [0.0; 3],
        Some(PPS_TEXT_ITEM),
    )]);
    let says = start_pps_script(
        &frame,
        Uuid::from_u128(PPS_TEXT_UUID),
        PPS_TEXT_ITEM,
        r#"default {
    state_entry() {
        llTargetOmega(<0.0, 0.0, 1.0>, 2.0, 0.25);
        llTargetOmega(<0.0, 0.0, 1.0>, 2.0, 0.75);
        llSay(0, "target-omega");
    }
}"#,
        1,
    );
    assert_eq!(
        says.len(),
        1,
        "the witness script spoke more than its one channel-0 line"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(PPS_TEXT_UUID))
        .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_TEXT_UUID));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part is not live in the frame"));
    // Both writes land on the same angular velocity, so the second offered
    // nothing and the part's own field is the one write's.
    assert_eq!(part.angular_velocity, [0.0, 0.0, 2.0]);
    assert_eq!(
        frame.objects.prim_omega(local),
        Some(([0.0, 0.0, 1.0], 2.0, 0.75)),
        "PRIM_OMEGA's read does not answer the gain llTargetOmega last set"
    );
}

/// `PRIM_COLLISION_SOUND`'s name that resolves to nothing, which no recorded
/// case writes: the pin shouts it on DEBUG_CHANNEL and returns before either
/// setter (`LSLSystemAPI.cs` 9895-9899), so the prim keeps the sound it had, the
/// volume with it, and the walk runs on past the miss.
///
/// This is the review's own scenario — a script that asked for `'Missing bell'`
/// and then spoke on channel zero, and got only the channel-zero reply — so the
/// witness is both halves: the shout, and the line after it. A miss that stopped
/// the walk would answer the second half wrong, and one that stored the name it
/// could not resolve would answer the third.
#[test]
fn a_collision_sound_miss_keeps_the_sound_and_speaks_the_name() {
    let key = Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").expect("a key");
    let frame = pps_frame(vec![pps_part(
        PPS_TEXT_UUID,
        1,
        PPS_AT,
        PPS_IDENTITY,
        [0.0; 3],
        Some(PPS_TEXT_ITEM),
    )]);
    let says = start_pps_script(
        &frame,
        Uuid::from_u128(PPS_TEXT_UUID),
        PPS_TEXT_ITEM,
        r#"default {
    state_entry() {
        llSetPrimitiveParams([53, "9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 0.25]);
        llSetPrimitiveParams([53, "Missing bell", 0.5]);
        llSay(0, "cs-miss");
    }
}"#,
        1,
    );
    let spoken = |channel: i32| -> Vec<&[u8]> {
        says.iter()
            .filter(|say| say.channel == channel)
            .map(|say| say.message.as_slice())
            .collect()
    };
    assert_eq!(
        spoken(PPS_DEBUG_CHANNEL),
        [&b"Script error: Could not find sound 'Missing bell'"[..]],
        "the miss did not shout the name the pin names, once, on the debug channel"
    );
    assert_eq!(
        spoken(0),
        [&b"cs-miss"[..]],
        "the miss did not leave the walk running"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(PPS_TEXT_UUID))
        .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_TEXT_UUID));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part is not live in the frame"));
    assert_eq!(
        part.collision_sound, key,
        "the miss stored over the sound the first write left"
    );
    assert_eq!(
        part.collision_sound_type, 1,
        "the derived type moved with it"
    );
    assert_eq!(
        part.collision_sound_volume, 0.25,
        "the miss stored the volume the pin's early return never reached"
    );
}

/// Two misses and then a name that resolves, in one call: the two lines the
/// misses cost, in order and ahead of the say that follows them, and the write
/// the third gets.
///
/// The pin's `ShoutError` speaks inside the rule and its `return` leaves the
/// list to run on (9895-9899), so both misses speak and the third write must
/// still store; gating the rule body on the first shout would drop it and leave
/// the part at the nil key, which is what this row's first self-review round
/// found. The call's answer carries both lines and the shim speaks them inside
/// the call, so both reach the debug channel in the order the pin spoke them and
/// ahead of the `llSay` that follows the call. This is Q504's review FIX: the
/// shape it replaced carried the first line on the answer and posted the second
/// on the script thread once the drive had ended (`Scene::post_rule_shouts`,
/// Q372's seam), which put it after that say, and the order asserted below is
/// the witness that separates the two.
#[test]
fn a_collision_sound_miss_before_a_key_still_stores_the_key() {
    let key = Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").expect("a key");
    let frame = pps_frame(vec![pps_part(
        PPS_TEXT_UUID,
        1,
        PPS_AT,
        PPS_IDENTITY,
        [0.0; 3],
        Some(PPS_TEXT_ITEM),
    )]);
    let says = start_pps_script_with_debug(
        &frame,
        Uuid::from_u128(PPS_TEXT_UUID),
        PPS_TEXT_ITEM,
        r#"default {
    state_entry() {
        llSetPrimitiveParams([53, "Missing bell", 0.5, 53, "Another bell", 0.25, 53, "9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 0.75]);
        llSay(0, "cs-order");
    }
}"#,
        1,
        2,
    );
    let spoken = |channel: i32| -> Vec<&[u8]> {
        says.iter()
            .filter(|say| say.channel == channel)
            .map(|say| say.message.as_slice())
            .collect()
    };
    assert_eq!(
        spoken(PPS_DEBUG_CHANNEL),
        [
            &b"Script error: Could not find sound 'Missing bell'"[..],
            &b"Script error: Could not find sound 'Another bell'"[..],
        ],
        "the two misses did not shout both names, in order, on the debug channel"
    );
    assert_eq!(
        spoken(0),
        [&b"cs-order"[..]],
        "the misses did not leave the walk running"
    );
    // The order the FIX is about, which the two assertions above cannot see:
    // both lines are spoken inside the call, so both land ahead of the say the
    // same slice carries. Under the posted repeat the second landed after it.
    let at = |want: &[u8]| -> usize {
        says.iter()
            .position(|say| say.message.as_slice() == want)
            .unwrap_or_else(|| panic!("the line {:?} never arrived", want))
    };
    let first_miss = at(&b"Script error: Could not find sound 'Missing bell'"[..]);
    let second_miss = at(&b"Script error: Could not find sound 'Another bell'"[..]);
    let the_say = at(&b"cs-order"[..]);
    assert!(
        first_miss < second_miss && second_miss < the_say,
        "the two misses and the say did not arrive in the pin's order: \
         {first_miss}, {second_miss}, {the_say}"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(PPS_TEXT_UUID))
        .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_TEXT_UUID));
    let part = frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part is not live in the frame"));
    assert_eq!(
        part.collision_sound, key,
        "the write after the two misses stored nothing"
    );
    assert_eq!(
        part.collision_sound_type, 1,
        "the derived type did not follow the key"
    );
    assert_eq!(
        part.collision_sound_volume, 0.75,
        "the volume of the write after the misses did not follow the key"
    );
}

/// The addressed child's outgoing update, which the review's fifth finding asked
/// to be checked and no recorded line carries. The recording does write this
/// shape — `link-collision` selects `-1`, so both sections of the linkset write
/// the child as well as the root — but its columns are said lines and stored
/// fields, and a viewer update is neither. So the witness needs a feed, and this
/// is the only place one collision-sound write can be seen leaving.
///
/// The frame is the recording's `linkset-root` shape with the write narrowed to
/// one: two prims, the script in the root, `llSetLinkPrimitiveParams(2, ...)`
/// addressing the child by link number, so the host and the addressed part are
/// different parts and the walk re-points before it writes. One open viewer
/// watches the whole group and the feed is cleared before the script starts, so
/// the full updates left in it are this call's alone.
///
/// What the pin schedules is the child's. `PrimSetCollisionSound` ends at
/// `part.aggregateScriptEvents()` (`LSLSystemAPI.cs` 9903), which on a part that
/// is not its own group's root takes the child branch at `SceneObjectPart.cs`
/// 5495-5501 and marks that part for a full update unconditionally; a group root
/// instead reaches `SceneObjectGroup.cs` 3078-3085, which copies the root's
/// effective word onto the children and marks nothing. So the child's uuid is the
/// whole of the list and the root's absence is the other half of the witness.
#[test]
fn a_collision_sound_write_on_a_child_offers_the_child_and_not_the_root() {
    let agent = Uuid::from_u128(PPS_VIEWER_AGENT);
    let frame = pps_frame(vec![
        pps_part(
            PPS_VIEWER_ROOT,
            1,
            PPS_AT,
            PPS_ROOT_ROT,
            [0.0; 3],
            Some(PPS_VIEWER_ITEM),
        ),
        pps_part(
            PPS_VIEWER_CHILD,
            2,
            PPS_AT,
            PPS_IDENTITY,
            PPS_CHILD_OFFSET,
            None,
        ),
    ]);
    let feed = attach(&frame, agent).1;
    login(&frame, agent, pose_at([128.0, 128.0, 25.0]));
    // Initial data runs over the frames after the reply; let it land, then clear
    // it so the feed holds this write's own traffic only. `full_flags` is what
    // drains the initial full updates and the text replay's witness is shaped the
    // same way for the same reason.
    wait_frames(&frame, 6);
    let _ = full_flags(&feed, agent);
    let _ = feed.drain_properties(10_000);
    let says = start_pps_script(
        &frame,
        Uuid::from_u128(PPS_VIEWER_ROOT),
        PPS_VIEWER_ITEM,
        r#"default {
    state_entry() {
        llSetLinkPrimitiveParams(2, [53, "9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35", 0.25]);
        llSay(0, "cs-child");
    }
}"#,
        1,
    );
    let spoken: Vec<&[u8]> = says
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| say.message.as_slice())
        .collect();
    assert_eq!(
        spoken,
        [&b"cs-child"[..]],
        "the write did not run to the line after it"
    );
    let mut fulls = Vec::new();
    feed.drain_pass(
        false,
        &mut Vec::<u32>::new(),
        |_: &Vec<u32>, _| true,
        |_, update| {
            if let crate::terse::ViewerUpdate::Full { part, .. } = update {
                fulls.push(part.uuid);
            }
        },
    );
    assert_eq!(
        fulls,
        vec![Uuid::from_u128(PPS_VIEWER_CHILD)],
        "the write did not offer the addressed child's full update, and offered no other part's"
    );
    // The stored half, read where the recording reads it: the child holds the key,
    // the derived type and the clamped volume, and the root — which the selection
    // never named — holds nothing.
    let child = frame
        .objects
        .script_part(
            frame
                .objects
                .local_id_of_uuid(Uuid::from_u128(PPS_VIEWER_CHILD))
                .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_VIEWER_CHILD)),
        )
        .unwrap_or_else(|| panic!("the child is not live in the frame"));
    assert_eq!(
        child.collision_sound,
        Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").expect("a key"),
        "the write did not store the key on the part it addressed"
    );
    assert_eq!(
        child.collision_sound_type, 1,
        "the derived type did not follow the key"
    );
    assert_eq!(
        child.collision_sound_volume, 0.25,
        "the volume did not follow the key"
    );
    let root = frame
        .objects
        .script_part(
            frame
                .objects
                .local_id_of_uuid(Uuid::from_u128(PPS_VIEWER_ROOT))
                .unwrap_or_else(|| panic!("no live part carries {:#x}", PPS_VIEWER_ROOT)),
        )
        .unwrap_or_else(|| panic!("the root is not live in the frame"));
    assert_eq!(
        root.collision_sound,
        Uuid::nil(),
        "a write that named only the child also stored on the root"
    );
}
