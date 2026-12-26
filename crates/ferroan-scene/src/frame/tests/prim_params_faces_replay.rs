// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q503's face and material prim-param rules against the pin:
//! `fixtures/script-oracle/prim-params-faces.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the entry
//! the production region start runs and the entry the bridge's part owner serves
//! (D39: the frame owns the scene state, and the script thread blocks for the
//! answer while this frame thread answers its own request loop).
//!
//! Five sections, one harness each on the pin's side and one frame each here:
//! the lone six-sided box at every rule's initial read and its writes on
//! `ALL_SIDES` and on one face, the walk's stops over these rules, the one key
//! script on the two owner masks, and the linkset with the script in the root.
//! Every channel-0 said line is compared byte for byte in the order the pin
//! spoke them, and the debug channel is held empty: the pin's two rule-level
//! `ShoutError`s in the stops section are the one divergence, recorded in
//! [docs/found/Q503.md](../../../../../../docs/found/Q503.md).
//!
//! The scene-side lines after each run are the row's "the bot sees the texture
//! entry" evidence: every face's stored id, RGBA, repeats, offsets, rotation,
//! glow, fullbright, shiny, bump, texgen mapping and material id, and the
//! default face's beside them. The replay reads the same fields back through the
//! stored entry's own effective face — the face the wire created when there is
//! one, the default face when there is not — because the pin's run seeds six
//! created faces and a Ferroan part carries none until a rule writes one; a
//! created face with no attribute of its own answers its default's values, so
//! the two read the same numbers and the comparison is of values and not of face
//! existence.
//!
//! The floats are compared to within half of the stored field's own quantum
//! rather than bit for bit. The pin's dump reads the face object's in-memory
//! float, while a Ferroan write stores the entry's bytes and the read-back
//! decodes them: the colour and the glow travel as bytes and the offset and the
//! rotation as shorts, so a value the wire cannot carry exactly comes back one
//! quantum off. Half a quantum is the largest error that round trip can make.
//! The two uuids, the repeat pair, the fullbright bit and every integer field are
//! still compared exactly.
//!
//! The parse refuses a `queue` line: `PRIM_COLOR` raises the pin's
//! `SendFullUpdateToAllClients` unconditionally and the texture-entry rules
//! raise its changed event, so the queue a run leaves is the engine's event
//! posting and not this row's subject.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PPF_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a say note. The start answer itself is the
/// region start's own wait; the notes ride the same channel.
const PPF_WAIT: Duration = Duration::from_secs(30);

/// The debug channel the pin's rule-level shouts speak on (`SlConst.cs`).
const PPF_DEBUG_CHANNEL: i32 = 2147483647;

/// The pinned part and item ids of the recording (PrimParamsFaces.cs).
const PPF_ROOT_UUID: u128 = 0x5030_0001;
const PPF_CHILD_UUID: u128 = 0x5030_0002;
const PPF_ITEM_UUID: u128 = 0x5030_0003;

/// The `ppftex` inventory item's asset id, the name it carries and the asset
/// type number its stored row holds.
const PPF_TEX_ASSET: u128 = 0x5030_00a1;
const PPF_ITEM_NAME: &str = "ppftex";
const PPF_ASSET_TYPE_TEXTURE: i32 = 0;

/// The rezzed script's item id, one per section so a section's frame cannot be
/// started with another's script. The recording does not carry it: the pin's
/// harness rezzes the script and keeps the id to itself.
const PPF_SCRIPT_ITEMS: [u128; 4] = [0x5030_0011, 0x5030_0012, 0x5030_0013, 0x5030_0014];

/// The group's placement (Program.cs `PrimAt`). No case reads it: the row's
/// rules are face rules and none of them moves or measures a prim.
const PPF_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// One quantum of each stored float field, as `ferroan-types`' texture entry
/// encodes them: the colour and the glow are bytes, the offset and the rotation
/// are shorts, and the repeat pair travels as an IEEE float and so has no
/// quantum and is compared exactly.
const PPF_COLOUR_QUANTUM: f32 = 1.0 / 255.0;
const PPF_OFFSET_QUANTUM: f32 = 1.0 / 32767.0;
const PPF_ROTATION_QUANTUM: f32 = std::f32::consts::TAU / 32768.0;

/// One prim line's identity: the role, the uuid and the owner mask. The mask is
/// carried because the two privacy sections differ in nothing but it.
struct PPFPrim {
    role: String,
    uuid: Uuid,
    mask: u32,
}

/// One recorded face of one part's texture entry after its run: `null` when the
/// pin's entry held no face there, and otherwise every stored field in the order
/// the state line carries them.
#[derive(Debug)]
struct PPFFace {
    null: bool,
    texture: Uuid,
    material: Uuid,
    rgba: [f32; 4],
    repeat: [f32; 2],
    offset: [f32; 2],
    rotation: f32,
    glow: f32,
    fullbright: bool,
    shiny: i32,
    bump: i32,
    texgen: i32,
}

impl PPFFace {
    /// A face the pin's entry held none of, which the shape assertion below
    /// refuses: the run seeds its faces, so a null here means the recording and
    /// the run disagree about the part.
    fn absent() -> Self {
        Self {
            null: true,
            texture: Uuid::nil(),
            material: Uuid::nil(),
            rgba: [0.0; 4],
            repeat: [0.0; 2],
            offset: [0.0; 2],
            rotation: 0.0,
            glow: 0.0,
            fullbright: false,
            shiny: 0,
            bump: 0,
            texgen: 0,
        }
    }
}

/// One recorded entry line: the label the run wrote it under (`faces`, `root` or
/// `child`), the face's index when it is a face rather than the default, and the
/// face itself.
struct PPFEntryLine {
    label: String,
    index: Option<i32>,
    face: PPFFace,
}

/// One recorded section: its name, engine, script hash, side count, the prim
/// identity lines, the said lines in the order they fired with their channels,
/// and the parts' texture entries after it.
struct PPFSection {
    name: String,
    engine: String,
    script: String,
    sides: i32,
    prims: Vec<PPFPrim>,
    says: Vec<(i32, Vec<u8>)>,
    entries: Vec<PPFEntryLine>,
}

impl PPFSection {
    /// One prim line by role, panicking when the section does not record it.
    fn prim(&self, role: &str) -> &PPFPrim {
        self.prims
            .iter()
            .find(|part| part.role == role)
            .unwrap_or_else(|| panic!("the {} section records no {role} prim", self.name))
    }

    /// The channel-0 said lines, in the order they fired.
    fn spoken(&self) -> Vec<&Vec<u8>> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, bytes)| bytes)
            .collect()
    }

    /// The debug-channel said lines the pin spoke: the two rule-level
    /// `ShoutError`s, which the carried half does not speak.
    fn shouted(&self) -> Vec<&Vec<u8>> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == PPF_DEBUG_CHANNEL)
            .map(|(_, bytes)| bytes)
            .collect()
    }

    /// One recorded face line by its label and index, or `None` for the default
    /// face with `index` `None`.
    fn face(&self, label: &str, index: Option<i32>) -> &PPFFace {
        self.entries
            .iter()
            .find(|line| line.label == label && line.index == index)
            .map(|line| &line.face)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section records no {label} {} line",
                    self.name,
                    match index {
                        Some(index) => format!("face {index}"),
                        None => "default".to_owned(),
                    }
                )
            })
    }
}

/// One section's script source, its case count and the hash of its bytes.
struct PPFScript {
    source: &'static str,
    hash: String,
    cases: usize,
}

/// The recording and its eight input files, every tie checked: the digest over
/// the recording, the pin, the engine, each section's script hash against the
/// four scripts, the per-section case counts against the four case lists, and
/// the shape — five sections in the order the oracle runs them, six sides
/// everywhere, every face seeded, the linkset section with a child prim line and
/// two entry labels and the other four with one.
fn ppf_recording() -> (Vec<PPFSection>, Vec<PPFScript>) {
    let text = include_str!("../../../../../fixtures/script-oracle/prim-params-faces.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/prim-params-faces.sha256");
    assert_eq!(
        ppf_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let scripts = vec![
        ppf_script("prim-params-faces"),
        ppf_script("prim-params-faces-stops"),
        ppf_script("prim-params-faces-key"),
        ppf_script("prim-params-faces-link"),
    ];
    assert!(
        scripts.iter().all(|script| script.cases > 0),
        "a case list is empty"
    );

    let mut sections: Vec<PPFSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(PPF_PIN),
                    "prim-params-faces.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = ppf_word(&mut words, "a section name", line).to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(PPFSection {
                    name,
                    engine: String::new(),
                    script: String::new(),
                    sides: 0,
                    prims: Vec::new(),
                    says: Vec::new(),
                    entries: Vec::new(),
                });
            }
            Some("engine") => {
                let engine = ppf_word(&mut words, "an engine name", line).to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
                assert_eq!(
                    engine, "InWorldz.Phlox",
                    "prim-params-faces.txt was not recorded on the pinned Phlox engine"
                );
                current_ppf_section(&mut sections).engine = engine;
            }
            Some("script") => {
                let hash = ppf_word(&mut words, "a script hash", line).to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                let section = current_ppf_section(&mut sections);
                assert!(
                    scripts.iter().any(|script| script.hash == hash),
                    "the {} section's script is not one of the four the set writes",
                    section.name
                );
                section.script = hash;
            }
            Some("sides") => {
                let sides: i32 = ppf_word(&mut words, "a side count", line)
                    .parse()
                    .unwrap_or_else(|error| panic!("a sides count is not a number ({error})"));
                assert!(words.next().is_none(), "a sides line has extra words");
                current_ppf_section(&mut sections).sides = sides;
            }
            Some("prim") => {
                let role = ppf_word(&mut words, "a prim role", line).to_owned();
                let uuid = Uuid::parse_str(ppf_word(&mut words, "a prim uuid", line))
                    .unwrap_or_else(|error| panic!("a prim uuid does not parse ({error})"));
                assert_eq!(
                    ppf_word(&mut words, "an owner label", line),
                    "owner",
                    "a prim line's owner label is missing: {line}"
                );
                let owner = Uuid::parse_str(ppf_word(&mut words, "an owner uuid", line))
                    .unwrap_or_else(|error| panic!("an owner uuid does not parse ({error})"));
                assert!(
                    !owner.is_nil(),
                    "a prim line's owner is the null key: {line}"
                );
                assert_eq!(
                    ppf_word(&mut words, "a mask label", line),
                    "mask",
                    "a prim line's mask label is missing: {line}"
                );
                let mask: u32 = u32::from_str_radix(ppf_word(&mut words, "a mask", line), 16)
                    .unwrap_or_else(|error| panic!("a prim mask is not hex ({error}): {line}"));
                assert!(words.next().is_none(), "a prim line has extra words");
                current_ppf_section(&mut sections)
                    .prims
                    .push(PPFPrim { role, uuid, mask });
            }
            Some("said") => {
                let channel: i32 = ppf_word(&mut words, "a said channel", line)
                    .parse()
                    .unwrap_or_else(|error| panic!("a said channel is not a number ({error})"));
                let bytes = ppf_hex(ppf_word(&mut words, "a said hex", line));
                assert!(words.next().is_none(), "a said line has extra words");
                assert!(
                    channel == 0 || channel == PPF_DEBUG_CHANNEL,
                    "the recording holds a say on channel {channel}"
                );
                current_ppf_section(&mut sections)
                    .says
                    .push((channel, bytes));
            }
            // The scene-side entry lines: `<label>-face <index> …`,
            // `<label>-face <index> null`, `<label>-default …` and
            // `<label>-default null`. The label holds no dash of its own; the
            // uuids inside the line do, which is why the split is on the first
            // word and not on the line.
            Some(word) if word.ends_with("-face") || word.ends_with("-default") => {
                let (label, kind) = word.split_once('-').expect("an entry line with no label");
                let index = match kind {
                    "face" => Some(
                        ppf_word(&mut words, "a face index", line)
                            .parse::<i32>()
                            .unwrap_or_else(|error| {
                                panic!("a face index is not a number ({error}): {line}")
                            }),
                    ),
                    _ => None,
                };
                let face = ppf_face(&mut words, label, kind, line);
                assert!(words.next().is_none(), "a {word} line has extra words");
                current_ppf_section(&mut sections)
                    .entries
                    .push(PPFEntryLine {
                        label: label.to_owned(),
                        index,
                        face,
                    });
            }
            // Anything else — a `queue` line above all — fails here rather than
            // being compared: the colour rule raises the pin's full-update event
            // unconditionally and the texture-entry rules raise its changed
            // event, so the queue a run leaves is the engine's event posting and
            // not this row's subject.
            Some(word) => panic!("unknown line in prim-params-faces.txt: {word}"),
            None => panic!("an empty line in prim-params-faces.txt"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "box-faces",
            "box-stops",
            "key-fullperm",
            "key-noperm",
            "linkset"
        ],
        "the recording's sections are not the five the set runs"
    );
    for section in &sections {
        assert!(
            !section.engine.is_empty() && !section.script.is_empty(),
            "the {} section records no engine or script line",
            section.name
        );
        assert_eq!(
            section.sides, 6,
            "the {} section records {} sides, not the six-sided box",
            section.name, section.sides
        );
        let root = section.prim("root");
        assert_eq!(
            root.uuid,
            Uuid::from_u128(PPF_ROOT_UUID),
            "the {} section's root is not the pinned uuid",
            section.name
        );
        let linkset = section.name == "linkset";
        assert_eq!(
            section.prims.len(),
            usize::from(linkset) + 1,
            "the {} section records {} prim lines",
            section.name,
            section.prims.len()
        );
        if linkset {
            let child = section.prim("child");
            assert_eq!(
                child.uuid,
                Uuid::from_u128(PPF_CHILD_UUID),
                "the {} section's child is not the pinned uuid",
                section.name
            );
        }
        // Every section says one channel-0 line per case, and only the stops
        // section shouts: the two rule-level `ShoutError`s the pin raises from
        // inside a rule body.
        let script = scripts
            .iter()
            .find(|script| script.hash == section.script)
            .unwrap_or_else(|| panic!("the {} section's script matches none", section.name));
        assert_eq!(
            section.spoken().len(),
            script.cases,
            "the {} section recorded {} channel-0 says for {} cases",
            section.name,
            section.spoken().len(),
            script.cases
        );
        assert_eq!(
            section.shouted().len(),
            usize::from(section.name == "box-stops") * 2,
            "the {} section recorded {} debug-channel lines",
            section.name,
            section.shouted().len()
        );
        // The entry lines: the three solo and privacy sections carry one part's
        // entry under `faces`, the linkset carries both under `root` and
        // `child`, and every part carries its six faces and its default beside
        // them, in face order.
        let labels: Vec<&str> = if linkset {
            vec!["root", "child"]
        } else {
            vec!["faces"]
        };
        let mut want = Vec::new();
        for label in &labels {
            for index in 0..section.sides {
                want.push(((*label).to_owned(), Some(index)));
                let face = section.face(label, Some(index));
                assert!(
                    !face.null,
                    "the {} section's {label} face {index} is null; the run seeds its faces",
                    section.name
                );
            }
            want.push(((*label).to_owned(), None));
        }
        let got: Vec<(String, Option<i32>)> = section
            .entries
            .iter()
            .map(|line| (line.label.clone(), line.index))
            .collect();
        assert_eq!(
            got, want,
            "the {} section's entry lines are out of order",
            section.name
        );
    }
    // The two privacy sections run the one script, so their `script` lines are
    // the same and the mask is the only difference between them.
    assert_eq!(
        sections[2].script, sections[3].script,
        "the two privacy sections do not run one script"
    );
    assert_ne!(
        sections[2].prim("root").mask,
        sections[3].prim("root").mask,
        "the two privacy sections carry the same owner mask"
    );
    (sections, scripts)
}

/// One script's source, its case list length and the hash of its bytes.
fn ppf_script(stem: &str) -> PPFScript {
    let source: &str = match stem {
        "prim-params-faces" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces.lsl")
        }
        "prim-params-faces-stops" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-stops.lsl")
        }
        "prim-params-faces-key" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-key.lsl")
        }
        "prim-params-faces-link" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-link.lsl")
        }
        other => panic!("no script named {other}"),
    };
    let cases = match stem {
        "prim-params-faces" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-cases.txt")
        }
        "prim-params-faces-stops" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-stops-cases.txt")
        }
        "prim-params-faces-key" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-key-cases.txt")
        }
        "prim-params-faces-link" => {
            include_str!("../../../../../fixtures/script-oracle/prim-params-faces-link-cases.txt")
        }
        other => panic!("no case list named {other}"),
    };
    PPFScript {
        source,
        hash: ppf_sha256(source.as_bytes()),
        cases: cases.lines().filter(|line| !line.is_empty()).count(),
    }
}

/// The section the parse is filling: every line but `pin` belongs to the section
/// above it, and a line before any section fails the test.
fn current_ppf_section(sections: &mut [PPFSection]) -> &mut PPFSection {
    sections
        .last_mut()
        .expect("a prim-params-faces.txt line before any section")
}

/// One word of a line, panicking with the line when it is missing.
fn ppf_word<'a>(words: &mut impl Iterator<Item = &'a str>, label: &str, line: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("the {label} is missing: {line}"))
}

/// One labelled value: the label the state line carries, checked so a shifted
/// line fails here and not deep in a comparison, and the value after it.
fn ppf_value<'a>(words: &mut impl Iterator<Item = &'a str>, label: &str, line: &str) -> &'a str {
    let got = ppf_word(words, "a label", line);
    assert_eq!(
        got, label,
        "a state line's label is {got}, not {label}: {line}"
    );
    ppf_word(words, label, line)
}

/// One recorded face's fields, in the order the state line carries them.
fn ppf_face<'a>(
    mut words: &mut impl Iterator<Item = &'a str>,
    label: &str,
    kind: &str,
    line: &str,
) -> PPFFace {
    match ppf_word(words, "a face kind", line) {
        "null" => {
            assert!(
                words.next().is_none(),
                "a null {label} {kind} line has extra words: {line}"
            );
            return PPFFace::absent();
        }
        "tex" => {}
        other => panic!("a {label} {kind} line reads {other} where the texture id follows: {line}"),
    }
    // Read in the order the line carries them: the id, then the three groups
    // whose label the line spells once over several values, then the singles.
    let texture = ppf_uuid(ppf_word(words, "the texture id", line), line);
    let rgba = ppf_group(&mut words, "rgba", 4, line);
    let repeat = ppf_group(&mut words, "rep", 2, line);
    let offset = ppf_group(&mut words, "off", 2, line);
    let rotation = ppf_float(ppf_value(words, "rot", line), line);
    let glow = ppf_float(ppf_value(words, "glow", line), line);
    let fullbright = ppf_flag(ppf_value(words, "fullbright", line), line);
    let shiny = ppf_int(ppf_value(words, "shiny", line), line);
    let bump = ppf_int(ppf_value(words, "bump", line), line);
    let texgen = ppf_int(ppf_value(words, "texgen", line), line);
    let material = ppf_uuid(ppf_value(words, "material", line), line);
    PPFFace {
        null: false,
        texture,
        rgba: [
            ppf_float(rgba[0], line),
            ppf_float(rgba[1], line),
            ppf_float(rgba[2], line),
            ppf_float(rgba[3], line),
        ],
        repeat: [ppf_float(repeat[0], line), ppf_float(repeat[1], line)],
        offset: [ppf_float(offset[0], line), ppf_float(offset[1], line)],
        rotation,
        glow,
        fullbright,
        shiny,
        bump,
        texgen,
        material,
    }
}

/// One labelled group: the label the state line carries once, then `count`
/// values under it, so a line whose fields shifted fails here and not deep in a
/// comparison.
fn ppf_group<'a>(
    words: &mut impl Iterator<Item = &'a str>,
    label: &str,
    count: usize,
    line: &str,
) -> Vec<&'a str> {
    let got = ppf_word(words, "a label", line);
    assert_eq!(
        got, label,
        "a state line's label is {got}, not {label}: {line}"
    );
    (0..count).map(|_| ppf_word(words, label, line)).collect()
}

fn ppf_uuid(word: &str, line: &str) -> Uuid {
    Uuid::parse_str(word)
        .unwrap_or_else(|error| panic!("a uuid does not parse ({error}): {word} in {line}"))
}

fn ppf_float(word: &str, line: &str) -> f32 {
    word.parse()
        .unwrap_or_else(|error| panic!("a float does not parse ({error}): {word} in {line}"))
}

fn ppf_int(word: &str, line: &str) -> i32 {
    word.parse()
        .unwrap_or_else(|error| panic!("an integer does not parse ({error}): {word} in {line}"))
}

fn ppf_flag(word: &str, line: &str) -> bool {
    match word {
        "0" => false,
        "1" => true,
        other => panic!("a flag is not 0 or 1: {other} in {line}"),
    }
}

/// A lowercase hex byte string.
fn ppf_hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "a hex string has a half byte");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("a hex byte does not parse ({error})"))
        })
        .collect()
}

fn ppf_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One stored part for the replay: a blank part with the given uuid, link number
/// and owner mask, the texture entry emptied to the pin's nil default, and the
/// rezzed script's running LSL item and the `ppftex` item when the section
/// carries them.
fn ppf_part(
    uuid: Uuid,
    link_num: i32,
    mask: u32,
    at: [f32; 3],
    script_item: Option<u128>,
    tex: bool,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    // The pin's run nils the default texture on every part it builds and seeds
    // six created faces over it, so a face the run never writes reads the nil
    // default and not `PrimitiveBaseShape.Default`'s plywood. `blank_part`
    // carries that plywood; emptying it sends `parsed_entry` down its
    // unparseable-bytes arm to `TextureEntry::new(Uuid::nil())`, the same
    // nil-default entry, and `number_of_sides` reads the box shape rather than
    // the texture, so the recorded `sides 6` is unchanged.
    part.shape.texture = Vec::new();
    part.uuid = uuid;
    part.link_num = link_num;
    part.owner_mask = mask;
    part.group_position = at;
    if let Some(item) = script_item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    if tex {
        // `TextureKeyOrName` resolves the item name against this item and
        // `ConditionalTextureNameOrUUID` names the asset id back, so the name and
        // the asset id are what the resolution reads; the inventory type and the
        // permissions stay at `blank_item`'s defaults, as the texture replay's
        // item does, because `TextureKeyOrName` filters on the asset type alone.
        let mut item = crate::xml::blank_item(1);
        item.item_id = Uuid::from_u128(PPF_ITEM_UUID);
        item.asset_id = Uuid::from_u128(PPF_TEX_ASSET);
        item.name = PPF_ITEM_NAME.to_owned();
        item.asset_type = PPF_ASSET_TYPE_TEXTURE;
        item.running = false;
        part.items.push(item);
    }
    part
}

/// A frame holding one group with the given parts.
fn ppf_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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
/// accommodation the texture replay makes for the same sleep. A fault or a kill
/// fails the run here.
fn start_ppf_script(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
    expected: usize,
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
    while spoken < expected {
        match rx.recv_timeout(PPF_WAIT) {
            Ok(RegionNote::Says(says)) => {
                spoken += says.iter().filter(|say| say.channel == 0).count();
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
                "the section said {} of its {} channel-0 lines, then no more arrived: {error}",
                spoken, expected,
            ),
        }
    }
    said
}

/// Every channel-0 said line against the recording in the order the pin spoke
/// them, and the debug channel held empty: the pin's two rule-level shouts in the
/// stops section are the one divergence, and a Ferroan say on that channel is a
/// divergence the recording cannot carry.
fn assert_ppf_said(what: &str, section: &PPFSection, got: &[HostSay]) {
    let want = section.spoken();
    let spoken: Vec<&HostSay> = got.iter().filter(|say| say.channel == 0).collect();
    assert_eq!(
        spoken.len(),
        want.len(),
        "the {what} said {} channel-0 lines, the pin recorded {}",
        spoken.len(),
        want.len()
    );
    // Collected rather than asserted one by one, so one run reports every say
    // line the section got wrong and not only the first.
    let mut wrong: Vec<String> = Vec::new();
    for (index, (say, bytes)) in spoken.iter().zip(want.iter()).enumerate() {
        if &say.message != *bytes {
            wrong.push(format!(
                "the {what} say {index}: Ferroan says {:?}, the pin recorded {:?}",
                String::from_utf8_lossy(&say.message),
                String::from_utf8_lossy(bytes)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let debug: Vec<String> = got
        .iter()
        .filter(|say| say.channel == PPF_DEBUG_CHANNEL)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert!(
        debug.is_empty(),
        "the {what} section spoke {:?} on the debug channel, and the pin's rule-level \
         shouts are not carried (docs/found/Q503.md); the pin's own two were {:?}",
        debug,
        section
            .shouted()
            .iter()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .collect::<Vec<String>>()
    );
    let other: Vec<i32> = got
        .iter()
        .map(|say| say.channel)
        .filter(|channel| *channel != 0 && *channel != PPF_DEBUG_CHANNEL)
        .collect();
    assert!(
        other.is_empty(),
        "the {what} section said on channel(s) {other:?}"
    );
}

/// One part's recorded entry against the stored entry's own faces, every field
/// compared: the uuids and the repeat pair exactly and every other float to
/// within half of its stored quantum, because the pin's dump reads the face
/// object's float while a Ferroan write stores the entry's bytes and the
/// read-back decodes them.
fn assert_ppf_entry(
    what: &str,
    frame: &TerrainFrame,
    uuid: Uuid,
    section: &PPFSection,
    label: &str,
) {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let (sides, entry) = frame
        .objects
        .part_texture(local)
        .unwrap_or_else(|| panic!("the part {uuid} carries no texture entry"));
    assert_eq!(
        sides, section.sides,
        "the {what} part carries {sides} sides, the recording's is {}",
        section.sides
    );
    for index in 0..section.sides {
        let want = section.face(label, Some(index));
        let got =
            crate::prim_appearance::effective_face(&entry, index as usize).unwrap_or_else(|| {
                panic!(
                    "the {what} face {index} is absent and so is the default's; the recording's \
                 face carries values"
                )
            });
        assert_ppf_face(&format!("{what} face {index}"), want, got);
    }
    let want = section.face(label, None);
    let got = entry.default_view().unwrap_or_else(|| {
        panic!("the {what} entry carries no default face; the recording's default carries values")
    });
    assert_ppf_face(&format!("{what} default"), want, got);
}

/// One recorded face against the stored one, field by field.
fn assert_ppf_face(what: &str, want: &PPFFace, got: ferroan_types::TextureFaceView) {
    assert!(
        !want.null,
        "the {what} is null in the recording; the run seeds its faces"
    );
    assert_eq!(
        got.texture_id, want.texture,
        "the {what} texture is {}, the recording's is {}",
        got.texture_id, want.texture
    );
    assert_eq!(
        got.material_id, want.material,
        "the {what} material is {}, the recording's is {}",
        got.material_id, want.material
    );
    for (name, got_component, want_component) in [
        ("r", got.rgba.r, want.rgba[0]),
        ("g", got.rgba.g, want.rgba[1]),
        ("b", got.rgba.b, want.rgba[2]),
        ("a", got.rgba.a, want.rgba[3]),
    ] {
        assert!(
            ppf_within(got_component, want_component, PPF_COLOUR_QUANTUM),
            "the {what} colour component {name} is {got_component}, the recording's is \
             {want_component}"
        );
    }
    for (name, got_component, want_component, quantum) in [
        ("repeat u", got.repeat_u, want.repeat[0], 0.0),
        ("repeat v", got.repeat_v, want.repeat[1], 0.0),
        ("offset u", got.offset_u, want.offset[0], PPF_OFFSET_QUANTUM),
        ("offset v", got.offset_v, want.offset[1], PPF_OFFSET_QUANTUM),
        (
            "rotation",
            got.rotation,
            want.rotation,
            PPF_ROTATION_QUANTUM,
        ),
        ("glow", got.glow, want.glow, PPF_COLOUR_QUANTUM),
    ] {
        // The repeat pair travels as an IEEE float on both sides and is exact;
        // the offset and the rotation travel as shorts and the glow as a byte.
        assert!(
            ppf_within(got_component, want_component, quantum),
            "the {what} {name} is {got_component}, the recording's is {want_component}"
        );
    }
    assert_eq!(
        got.fullbright, want.fullbright,
        "the {what} fullbright bit is {}, the recording's is {}",
        got.fullbright, want.fullbright
    );
    assert_eq!(
        i32::from(got.shiny >> 6),
        want.shiny,
        "the {what} shiny is {}, the recording's is {}",
        got.shiny >> 6,
        want.shiny
    );
    assert_eq!(
        i32::from(got.bump),
        want.bump,
        "the {what} bump is {}, the recording's is {}",
        got.bump,
        want.bump
    );
    assert_eq!(
        i32::from(got.mapping >> 1),
        want.texgen,
        "the {what} texgen mapping is {}, the recording's is {}",
        got.mapping >> 1,
        want.texgen
    );
}

/// Whether the stored value is the recording's to within half of the field's own
/// quantum, which is the largest error the byte round trip can make. A quantum of
/// zero is exactness.
fn ppf_within(got: f32, want: f32, quantum: f32) -> bool {
    (got - want).abs() <= quantum * 0.501
}

/// The faces section: the lone six-sided box with the script in it as the group's
/// root and its own host, every rule at its initial read and at its writes on
/// `ALL_SIDES` and on one face, and the entry the run left on the scene-side
/// lines.
#[test]
fn the_box_faces_section_matches_the_phlox_recording() {
    let (sections, scripts) = ppf_recording();
    let section = &sections[0];
    let root = section.prim("root");
    let frame = ppf_frame(vec![ppf_part(
        root.uuid,
        1,
        root.mask,
        PPF_AT,
        Some(PPF_SCRIPT_ITEMS[0]),
        true,
    )]);
    let says = start_ppf_script(
        &frame,
        root.uuid,
        PPF_SCRIPT_ITEMS[0],
        scripts[0].source,
        section.spoken().len(),
    );
    assert_ppf_said("box-faces", section, &says);
    assert_ppf_entry("box-faces", &frame, root.uuid, section, "faces");
}

/// The stops section: the walk's stops over these rules, each read back beside
/// the rule after it so the recording shows whether the walk stopped or skipped
/// the one rule. Ferroan speaks no debug-channel line here, which is the one
/// divergence the recording carries.
#[test]
fn the_box_stops_section_matches_the_phlox_recording() {
    let (sections, scripts) = ppf_recording();
    let section = &sections[1];
    let root = section.prim("root");
    let frame = ppf_frame(vec![ppf_part(
        root.uuid,
        1,
        root.mask,
        PPF_AT,
        Some(PPF_SCRIPT_ITEMS[1]),
        true,
    )]);
    let says = start_ppf_script(
        &frame,
        root.uuid,
        PPF_SCRIPT_ITEMS[1],
        scripts[1].source,
        section.spoken().len(),
    );
    assert_ppf_said("box-stops", section, &says);
    assert_ppf_entry("box-stops", &frame, root.uuid, section, "faces");
}

/// The two privacy sections: the one key script on the two owner masks, so the
/// two frames differ in nothing but the mask the part carries.
#[test]
fn the_key_sections_match_the_phlox_recording() {
    let (sections, scripts) = ppf_recording();
    for (position, label) in [(2usize, "key-fullperm"), (3, "key-noperm")] {
        let section = &sections[position];
        assert_eq!(section.name, label, "the recording's privacy section moved");
        let root = section.prim("root");
        let frame = ppf_frame(vec![ppf_part(
            root.uuid,
            1,
            root.mask,
            PPF_AT,
            Some(PPF_SCRIPT_ITEMS[2]),
            true,
        )]);
        let says = start_ppf_script(
            &frame,
            root.uuid,
            PPF_SCRIPT_ITEMS[2],
            scripts[2].source,
            section.spoken().len(),
        );
        assert_ppf_said(label, section, &says);
        assert_ppf_entry(label, &frame, root.uuid, section, "faces");
    }
}

/// The linkset section: a root and a child as one group with the script in the
/// root, the face rules through the link selectors and the link target
/// mid-list, and both parts' entries after the run.
#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let (sections, scripts) = ppf_recording();
    let section = &sections[4];
    let root = section.prim("root");
    let child = section.prim("child");
    let frame = ppf_frame(vec![
        ppf_part(
            root.uuid,
            1,
            root.mask,
            PPF_AT,
            Some(PPF_SCRIPT_ITEMS[3]),
            true,
        ),
        ppf_part(child.uuid, 2, child.mask, PPF_AT, None, false),
    ]);
    let says = start_ppf_script(
        &frame,
        root.uuid,
        PPF_SCRIPT_ITEMS[3],
        scripts[3].source,
        section.spoken().len(),
    );
    assert_ppf_said("linkset", section, &says);
    assert_ppf_entry("linkset root", &frame, root.uuid, section, "root");
    assert_ppf_entry("linkset child", &frame, child.uuid, section, "child");
}
