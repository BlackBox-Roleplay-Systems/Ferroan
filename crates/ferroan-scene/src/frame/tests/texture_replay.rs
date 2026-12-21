// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q500's P4.G12.6 Textures and texture animation recording against the pin:
//! `fixtures/script-oracle/texture.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin (Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a) and replayed here on the Ferroan
//! frame through the region-start path (D39: the frame owns the scene state and
//! the script thread blocks for the answer while this frame thread answers its
//! own request loop).
//!
//! Q432d's `texture-animation` set records the link form
//! (`llSetLinkTextureAnim`) and the shared animation blob; this recording holds
//! the ten functions that set did not bind — `llSetTexture`,
//! `llScaleTexture`, `llOffsetTexture`, `llRotateTexture`, `llGetTexture`,
//! `llGetTextureOffset`, `llGetTextureScale`, `llGetTextureRot`,
//! `llSetTextureAnim` and `llSetLinkTexture` — in six sections, one per fact
//! that must stay separately observable:
//!
//! - privacy: a solo full-perm prim carrying a texture item named `tex`. The
//!   script sets a face by that name, by a key the inventory does not hold and
//!   by a name nothing holds, then reads each face back. The name answers the
//!   inventory name, the key answers the key (`ConditionalTextureNameOrUUID`
//!   reveals it on a full-perm object) and the missing name answers `NULL_KEY`.
//! - noperm: the same three cases on an object one permission bit short of
//!   full. The name still answers (an inventory item is named whatever the
//!   permissions), the key now answers `NULL_KEY` (`AssetKeyIfFullPerm` hides
//!   it) and the missing name still answers `NULL_KEY`. The owner mask the
//!   recording carries is therefore load-bearing here, and the replay sets it
//!   on the part.
//! - faces: a solo prim. `llScaleTexture`, `llOffsetTexture` and
//!   `llRotateTexture` write one face then `ALL_SIDES`, and the three getters
//!   read a face inside the side count, `ALL_SIDES` (which reads face zero) and
//!   a face past the count (which answers zero).
//! - anim: a root and a child with the script in the root. The non-link
//!   `llSetTextureAnim` writes the script's own prim (the root), so the root's
//!   16 animation bytes and the child's empty bytes are both recorded; a write
//!   that took the link selection instead of the host fails.
//! - anim-off: a solo prim writes an animation then the off mode; the recorded
//!   root bytes are the empty blob the pin stores for the off mode, which also
//!   clears what the part carried.
//! - link: a root and a child with the script in the root, carrying the `tex`
//!   item. `llSetLinkTexture` writes the child (link 2) then the root (link 1);
//!   each case reads `llGetTexture`, which answers the script's own prim, so the
//!   child write leaves the root `NULL_KEY` and the root write answers the name.
//!   The child's face-zero asset id rides a `child-tex` state line the replay
//!   reads off the stored entry, the child having no getter of its own.
//!
//! The five entry writes end in the pin's `ScriptSleep(200)`, which the
//! recording's pump absorbs, and the animation posts no script event, so every
//! section's queue is 0 and the case says are the script's own markers. The
//! compare reads the parts' stored animation bytes and the child's face-zero
//! texture back through the frame, as Q432d's does its bytes.
//!
//! Each section carries its own script (`texture-<section>.lsl`) and case list
//! (`-cases.txt`), and the recording's `script` line ties each section to its
//! source's SHA-256; `texture.sha256` covers the recording. The `sides` and
//! `prim` lines are the recording's identity of the parts the state lines refer
//! to: the replay ties them by the pinned uuids below, carries the owner mask
//! (the privacy rule turns on it) and treats the side count as the fixture's
//! own shape fact.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const TX_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note.
const TX_WAIT: Duration = Duration::from_secs(30);

/// The recorded part uuids of the replay (the oracle's TxRoot/TxChild), in the
/// `0x5000_` block this row's bindings and fixtures hold, distinct from every
/// other replay file's item block.
const TX_ROOT_UUID: u128 = 0x5000_0001;
const TX_CHILD_UUID: u128 = 0x5000_0002;

/// The `tex` inventory item the privacy, noperm and link sections carry: named
/// `tex`, at the pinned asset id, with its own pinned item id (the oracle's
/// TxFaceTex/TxItem).
const TX_TEX_ASSET: u128 = 0x5000_00a1;
const TX_TEX_ITEM: u128 = 0x5000_00b1;

/// `OpenMetaverse.AssetType.Texture`, the asset type the pin's texture item
/// carries (`sky::ASSET_TYPE_TEXTURE`). The resolution reads neither it nor the
/// inventory type — `KeyOrName` matches by name and `InventoryName` by asset id
/// — so this is the fixture's shape fact, set to mirror the pin's item.
const TX_ASSET_TYPE_TEXTURE: i32 = 0;

/// The rezzed script's item id per section, distinct per run so no two sections
/// share a session.
const TX_ITEM_PRIVACY: u128 = 0x5000_0011;
const TX_ITEM_NOPERMS: u128 = 0x5000_0012;
const TX_ITEM_FACES: u128 = 0x5000_0013;
const TX_ITEM_ANIM: u128 = 0x5000_0014;
const TX_ITEM_ANIM_OFF: u128 = 0x5000_0015;
const TX_ITEM_LINK: u128 = 0x5000_0016;

/// One prim line's identity: the role, the uuid and the owner mask. The mask is
/// carried, not discarded as Q432d's is, because the privacy rule's key read
/// turns on it (`AssetKeyIfFullPerm`) and the replay sets it on the part.
struct TxPrim {
    role: String,
    uuid: Uuid,
    mask: u32,
}

/// One part's recorded animation bytes: the hex the pin's `AddTextureAnimation`
/// stored, or the off mode's empty blob.
#[derive(Debug)]
enum TxAnim {
    Empty,
    Bytes(Vec<u8>),
}

/// One recorded section: its name, engine, script hash, sides, the prim
/// identity lines, the said bytes in case order, the parts' final animation
/// bytes, the child's face-zero texture and the queue the run left.
struct TxSection {
    name: String,
    engine: String,
    script: String,
    sides: i32,
    prims: Vec<TxPrim>,
    says: Vec<Vec<u8>>,
    root_anim: Option<TxAnim>,
    child_anim: Option<TxAnim>,
    child_tex: Option<Uuid>,
    queue: Option<usize>,
}

impl TxSection {
    /// One prim line by role, panicking when the section does not record it.
    fn prim(&self, role: &str) -> &TxPrim {
        self.prims
            .iter()
            .find(|part| part.role == role)
            .unwrap_or_else(|| panic!("the {} section records no {role} prim", self.name))
    }
}

/// One section's script source and case list, keyed by the section name.
struct TxScript {
    name: &'static str,
    source: &'static str,
    cases: Vec<(String, String)>,
    hash: String,
}

/// The recording and its twelve input files, every tie checked: the digest over
/// the recording, the pin, the engine, each section's script hash, the per-section
/// case counts, and the shape — six sections in the order the oracle runs them,
/// the two linkset sections with a child prim line, the animation lines only on
/// the two animation sections and the `child-tex` line only on the link section,
/// and the queues empty everywhere.
struct TxRecording {
    sections: Vec<TxSection>,
    scripts: Vec<TxScript>,
}

impl TxRecording {
    fn section(&self, name: &str) -> &TxSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    fn script(&self, name: &str) -> &TxScript {
        self.scripts
            .iter()
            .find(|script| script.name == name)
            .unwrap_or_else(|| panic!("the replay holds no {name} script"))
    }
}

/// One word of a line, panicking with the line's kind when it is missing.
fn tx_word(words: &mut std::str::Split<'_, char>, what: &str, line: &str) -> String {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} is missing from: {line}"))
        .to_owned()
}

/// A uuid word, parsed and checked for the recording's form.
fn tx_uuid(words: &mut std::str::Split<'_, char>, what: &str, line: &str) -> Uuid {
    let text = tx_word(words, what, line);
    text.parse()
        .unwrap_or_else(|error| panic!("a {what} is not a uuid ({error}): {line}"))
}

fn tx_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One animation word: the off mode's `empty`, or the recorded hex.
fn tx_anim(words: &mut std::str::Split<'_, char>, line: &str) -> TxAnim {
    let value = tx_word(words, "animation", line);
    assert!(words.next().is_none(), "an animation line has extra words");
    if value == "empty" {
        return TxAnim::Empty;
    }
    TxAnim::Bytes(tx_hex(&value, line))
}

/// Hex bytes, the recording's own encoding.
fn tx_hex(text: &str, line: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0, "an odd-length hex in: {line}");
    (0..text.len() / 2)
        .map(|i| {
            u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("a hex byte is invalid ({error}): {line}"))
        })
        .collect()
}

fn tx_recording() -> TxRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/texture.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/texture.sha256");
    assert_eq!(
        tx_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    // The six scripts and case lists, each hashed against its section's
    // `script` line below.
    let mut scripts: Vec<TxScript> = Vec::new();
    for (name, source) in [
        (
            "privacy",
            include_str!("../../../../../fixtures/script-oracle/texture-privacy.lsl"),
        ),
        (
            "noperm",
            include_str!("../../../../../fixtures/script-oracle/texture-noperm.lsl"),
        ),
        (
            "faces",
            include_str!("../../../../../fixtures/script-oracle/texture-faces.lsl"),
        ),
        (
            "anim",
            include_str!("../../../../../fixtures/script-oracle/texture-anim.lsl"),
        ),
        (
            "anim-off",
            include_str!("../../../../../fixtures/script-oracle/texture-anim-off.lsl"),
        ),
        (
            "link",
            include_str!("../../../../../fixtures/script-oracle/texture-link.lsl"),
        ),
    ] {
        let cases_text = match name {
            "privacy" => {
                include_str!("../../../../../fixtures/script-oracle/texture-privacy-cases.txt")
            }
            "noperm" => {
                include_str!("../../../../../fixtures/script-oracle/texture-noperm-cases.txt")
            }
            "faces" => {
                include_str!("../../../../../fixtures/script-oracle/texture-faces-cases.txt")
            }
            "anim" => include_str!("../../../../../fixtures/script-oracle/texture-anim-cases.txt"),
            "anim-off" => {
                include_str!("../../../../../fixtures/script-oracle/texture-anim-off-cases.txt")
            }
            _ => include_str!("../../../../../fixtures/script-oracle/texture-link-cases.txt"),
        };
        let cases: Vec<(String, String)> = cases_text
            .lines()
            .map(|line| {
                let (case, expr) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (case.to_owned(), expr.to_owned())
            })
            .collect();
        assert!(!cases.is_empty(), "the {name} case list is empty");
        scripts.push(TxScript {
            name,
            source,
            cases,
            hash: tx_sha256(source.as_bytes()),
        });
    }

    let mut sections: Vec<TxSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        let kind = words
            .next()
            .unwrap_or_else(|| panic!("an empty line in texture.txt"));
        match kind {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(TX_PIN),
                    "texture.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                let name = tx_word(&mut words, "section name", line);
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(TxSection {
                    name,
                    engine: String::new(),
                    script: String::new(),
                    sides: -1,
                    prims: Vec::new(),
                    says: Vec::new(),
                    root_anim: None,
                    child_anim: None,
                    child_tex: None,
                    queue: None,
                });
            }
            "engine" => {
                let engine = tx_word(&mut words, "engine name", line);
                assert!(words.next().is_none(), "an engine line has extra words");
                current_tx_section(&mut sections).engine = engine;
            }
            "script" => {
                let hash = tx_word(&mut words, "script hash", line);
                assert!(words.next().is_none(), "a script line has extra words");
                current_tx_section(&mut sections).script = hash;
            }
            "sides" => {
                let sides: i32 =
                    tx_word(&mut words, "sides", line)
                        .parse()
                        .unwrap_or_else(|error| {
                            panic!("a sides line is not a number ({error}): {line}")
                        });
                assert!(words.next().is_none(), "a sides line has extra words");
                current_tx_section(&mut sections).sides = sides;
            }
            "prim" => {
                let role = tx_word(&mut words, "prim role", line);
                let uuid = tx_uuid(&mut words, "prim uuid", line);
                // The line reads `owner <uuid> mask <x8>`; the labels tie
                // each word to its field and the mask is carried.
                assert_eq!(
                    tx_word(&mut words, "prim owner label", line),
                    "owner",
                    "a prim line's owner label is missing: {line}"
                );
                let _owner = tx_uuid(&mut words, "prim owner", line);
                assert_eq!(
                    tx_word(&mut words, "prim mask label", line),
                    "mask",
                    "a prim line's mask label is missing: {line}"
                );
                let mask: u32 = u32::from_str_radix(&tx_word(&mut words, "prim mask", line), 16)
                    .unwrap_or_else(|error| panic!("a prim mask is not hex ({error}): {line}"));
                assert!(words.next().is_none(), "a prim line has extra words");
                current_tx_section(&mut sections)
                    .prims
                    .push(TxPrim { role, uuid, mask });
            }
            "said" => {
                let channel: i32 = tx_word(&mut words, "said channel", line)
                    .parse()
                    .unwrap_or_else(|error| {
                        panic!("the said channel is not a number ({error}): {line}")
                    });
                let bytes = tx_hex(&tx_word(&mut words, "said hex", line), line);
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_tx_section(&mut sections).says.push(bytes);
            }
            "root-anim" | "child-anim" => {
                let anim = tx_anim(&mut words, line);
                let section = current_tx_section(&mut sections);
                if kind == "root-anim" {
                    assert!(
                        section.root_anim.is_none(),
                        "the {} section records two root animation lines",
                        section.name
                    );
                    section.root_anim = Some(anim);
                } else {
                    assert!(
                        section.child_anim.is_none(),
                        "the {} section records two child animation lines",
                        section.name
                    );
                    section.child_anim = Some(anim);
                }
            }
            "child-tex" => {
                let uuid = tx_uuid(&mut words, "child-tex uuid", line);
                assert!(words.next().is_none(), "a child-tex line has extra words");
                let section = current_tx_section(&mut sections);
                assert!(
                    section.child_tex.is_none(),
                    "the {} section records two child-tex lines",
                    section.name
                );
                section.child_tex = Some(uuid);
            }
            "queue" => {
                let count: usize = tx_word(&mut words, "queue count", line)
                    .parse()
                    .unwrap_or_else(|error| {
                        panic!("the queue count is not a number ({error}): {line}")
                    });
                assert!(words.next().is_none(), "a queue line has extra words");
                current_tx_section(&mut sections).queue = Some(count);
            }
            other => panic!("unknown line in texture.txt: {other}"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["privacy", "noperm", "faces", "anim", "anim-off", "link"],
        "the recording's sections are not the six texture facts"
    );
    // Every section's part is built from `blank_part`, a box, and the texture
    // handlers read the side count through `number_of_sides` on that shape (the
    // same `part_texture` path `read_texture_id` uses); the recording's `sides`
    // line is the pin's count for the same box, so each section must record
    // exactly it. The recorded cases do not tell six sides from four — a face
    // past the count answers zero and the ALL_SIDES write reads back on face
    // three either way — so a part reporting the wrong count would otherwise
    // answer every case and leave the compare green.
    let box_sides = crate::prim_appearance::number_of_sides(&crate::xml::blank_part().shape);
    for section in &sections {
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {} section was not recorded on the pinned Phlox engine",
            section.name
        );
        let script = scripts
            .iter()
            .find(|script| script.name == section.name)
            .unwrap_or_else(|| panic!("the {} section has no script of its own", section.name));
        assert_eq!(
            section.script, script.hash,
            "the {} section is not the recording of its own script",
            section.name
        );
        assert_eq!(
            section.says.len(),
            script.cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            script.cases.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        assert_eq!(
            section.sides, box_sides,
            "the {} section records {} sides; Ferroan's box part reports {}",
            section.name, section.sides, box_sides
        );
        let root = section.prim("root");
        assert_eq!(
            root.uuid,
            Uuid::from_u128(TX_ROOT_UUID),
            "the {} section's root prim is not the pinned uuid",
            section.name
        );
        // The two linkset sections (anim, link) carry a child prim; the four
        // solo sections do not.
        let linkset = section.name == "anim" || section.name == "link";
        let child_count = section
            .prims
            .iter()
            .filter(|prim| prim.role == "child")
            .count();
        assert_eq!(
            child_count,
            usize::from(linkset),
            "the {} section records {} child prim lines, the run's shape is {}",
            section.name,
            child_count,
            linkset
        );
        if linkset {
            let child = section.prim("child");
            assert_eq!(
                child.uuid,
                Uuid::from_u128(TX_CHILD_UUID),
                "the {} section's child prim is not the pinned uuid",
                section.name
            );
        }
        // The animation lines ride only the two animation sections, the child's
        // only the linkset one of them, and the `child-tex` line only the link
        // section.
        let anim = section.name == "anim" || section.name == "anim-off";
        assert_eq!(
            section.root_anim.is_some(),
            anim,
            "the {} section's root animation lines do not match its shape",
            section.name
        );
        assert_eq!(
            section.child_anim.is_some(),
            section.name == "anim",
            "the {} section's child animation lines do not match its shape",
            section.name
        );
        assert_eq!(
            section.child_tex.is_some(),
            section.name == "link",
            "the {} section's child-tex lines do not match its shape",
            section.name
        );
    }

    TxRecording { sections, scripts }
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_tx_section(sections: &mut [TxSection]) -> &mut TxSection {
    sections
        .last_mut()
        .expect("a texture.txt line before any section")
}

/// One stored part for the replay: a blank part with the given uuid, link number
/// and owner mask, holding the rezzed script's running LSL item when it names one
/// and the `tex` inventory item when the section carries it.
fn tx_part(
    uuid: Uuid,
    link_num: i32,
    mask: u32,
    script_item: Option<u128>,
    tex: bool,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    // The pin's harness nils the default texture on every part it builds —
    // `part.Shape.Textures = new Primitive.TextureEntry(UUID.Zero)` (Texture.cs
    // 276 solo, 331-332 linkset) — so a face the run never writes reads nil, not
    // `PrimitiveBaseShape.Default`'s plywood (`89556747-…`). `blank_part` carries
    // the plywood `DEFAULT_BOX_TEXTURE`; emptying it sends `parsed_entry` down
    // its unparseable-bytes arm to `TextureEntry::new(Uuid::nil())`, the same
    // nil-default entry the pin builds, and `number_of_sides` reads the box shape
    // rather than the texture, so the recorded `sides 6` is unchanged
    // (prim_appearance.rs 218, 399-411).
    part.shape.texture = Vec::new();
    part.uuid = uuid;
    part.link_num = link_num;
    part.owner_mask = mask;
    if let Some(item) = script_item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    if tex {
        // `KeyOrName` resolves the name against this item and `InventoryName`
        // names the asset id back, so the name and the asset id are what the
        // resolution reads; the inventory type and the permissions are the
        // fixture's shape facts and stay at `blank_item`'s defaults.
        let mut item = crate::xml::blank_item(1);
        item.item_id = Uuid::from_u128(TX_TEX_ITEM);
        item.asset_id = Uuid::from_u128(TX_TEX_ASSET);
        item.name = "tex".to_owned();
        item.asset_type = TX_ASSET_TYPE_TEXTURE;
        item.running = false;
        part.items.push(item);
    }
    part
}

/// A frame holding one group with the given parts.
fn tx_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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

/// The region start of one stored item through the frame, and the section's
/// whole say sequence collected off the sink, the production path's (D39).
///
/// The region start answers **one drive, not the whole sequence**, and the five
/// entry writes end in the pin's `ScriptSleep(200)`: the frame hands that sleep
/// back as a delayed answer the engine parks the drive on, so `state_entry` runs
/// across several drives the script thread's own scheduler resumes, and every
/// drive hands its says to the sink. This therefore collects from the sink until
/// the section's recorded say count (`expected`) has arrived rather than taking
/// the first drive's readout, which a parked drive leaves short — the same
/// accommodation Q432d's `start_ta_script` makes for the slowness punishment's
/// sleep on a loaded host, and the region-start-window flake family records. A
/// fault or a kill fails the run here, as no texture body faults or shouts.
fn start_tx_script(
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
    while said.len() < expected {
        match rx.recv_timeout(TX_WAIT) {
            Ok(RegionNote::Says(says)) => said.extend(says),
            // The ran-event trace rides the drives; this collection carries the
            // section's says.
            Ok(RegionNote::Ran(_)) => {}
            Ok(RegionNote::Fault(fault)) => panic!("the section's script faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => {
                panic!("the section's script was killed: {message}")
            }
            Err(error) => panic!(
                "the section said {} of its {} lines, then no more arrived: {error}",
                said.len(),
                expected
            ),
        }
    }
    said
}

/// The replay's read of one part's animation bytes, through the frame: the
/// stored scene's own read, on the frame thread, after the run's writes landed.
fn read_anim(frame: &TerrainFrame, uuid: Uuid) -> Vec<u8> {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .part_state(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
        .texture_animation
}

/// The replay's read of one part's face-zero texture asset id, through the
/// stored entry: the child of the link section has no getter of its own, so the
/// recording's `child-tex` line is the compare and this is how the replay reads
/// the same asset id back (`part_texture` then the pin's face-zero rule).
fn read_texture_id(frame: &TerrainFrame, uuid: Uuid) -> Uuid {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let (sides, entry) = frame
        .objects
        .part_texture(local)
        .unwrap_or_else(|| panic!("the part {uuid} carries no texture entry"));
    crate::prim_appearance::texture_id_at(&entry, sides, 0)
}

/// The recorded animation against the replay's bytes: the off mode's empty
/// blob, or the pin's stored 16 bytes byte for byte.
fn assert_anim(what: &str, want: &TxAnim, got: &[u8]) {
    match want {
        TxAnim::Empty => assert!(
            got.is_empty(),
            "the {what} animation is {} bytes, the pin's off mode stored none",
            got.len()
        ),
        TxAnim::Bytes(bytes) => assert_eq!(
            got,
            bytes.as_slice(),
            "the {what} animation: Ferroan holds {:02x?}, the pin recorded {:02x?}",
            got,
            bytes
        ),
    }
}

/// Every said line against the recording, byte for byte, each one named by its
/// case: the marker, the channel and the order are all the pin's.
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

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn scene_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(TX_WAIT).expect("the frame did not answer")
}

/// The privacy section: the full-perm prim's three reads — the inventory name,
/// the key `ConditionalTextureNameOrUUID` reveals on a full-perm object and
/// `NULL_KEY` for a name nothing holds. A getter that always reveals or always
/// hides the key, or a write that took the wrong face, fails the compare.
#[test]
fn the_privacy_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("privacy");
    let script = recording.script("privacy");
    let root = section.prim("root");
    let frame = tx_frame(vec![tx_part(
        root.uuid,
        1,
        root.mask,
        Some(TX_ITEM_PRIVACY),
        true,
    )]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_PRIVACY,
        script.source,
        section.says.len(),
    );
    assert_says("privacy", &script.cases, &says, &section.says);
}

/// The noperm section: the same three cases one permission bit short of full.
/// The name still answers and the missing name still answers `NULL_KEY`, but the
/// key the privacy section revealed now answers `NULL_KEY` — a replay that did
/// not set the part's owner mask from the recording, or a handler that ignored
/// it, fails here.
#[test]
fn the_noperm_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("noperm");
    let script = recording.script("noperm");
    let root = section.prim("root");
    let frame = tx_frame(vec![tx_part(
        root.uuid,
        1,
        root.mask,
        Some(TX_ITEM_NOPERMS),
        true,
    )]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_NOPERMS,
        script.source,
        section.says.len(),
    );
    assert_says("noperm", &script.cases, &says, &section.says);
}

/// The faces section: the scale, offset and rotation writes on one face and on
/// `ALL_SIDES`, read back inside the side count, at `ALL_SIDES` (face zero) and
/// past the count (zero). A setter that ignored the face argument or a getter
/// that averaged instead of reading face zero fails the compare, as does an
/// offset or rotation that did not round-trip through the entry's stored shorts.
#[test]
fn the_faces_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("faces");
    let script = recording.script("faces");
    let root = section.prim("root");
    let frame = tx_frame(vec![tx_part(
        root.uuid,
        1,
        root.mask,
        Some(TX_ITEM_FACES),
        false,
    )]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_FACES,
        script.source,
        section.says.len(),
    );
    assert_says("faces", &script.cases, &says, &section.says);
}

/// The animation section: the non-link `llSetTextureAnim` writes the script's
/// own prim, so the root carries the full flag word's 16 bytes and the child
/// carries none. A write that took the link selection instead of the host fails
/// the child compare, and a face, size or float in the wrong place fails the
/// root's.
#[test]
fn the_anim_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("anim");
    let script = recording.script("anim");
    let root = section.prim("root");
    let child = section.prim("child");
    let frame = tx_frame(vec![
        tx_part(root.uuid, 1, root.mask, Some(TX_ITEM_ANIM), false),
        tx_part(child.uuid, 2, child.mask, None, false),
    ]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_ANIM,
        script.source,
        section.says.len(),
    );
    assert_says("anim", &script.cases, &says, &section.says);
    let want_root = section
        .root_anim
        .as_ref()
        .expect("the parse checked the root animation line");
    assert_anim("anim root", want_root, &read_anim(&frame, root.uuid));
    let want_child = section
        .child_anim
        .as_ref()
        .expect("the parse checked the child animation line");
    assert_anim("anim child", want_child, &read_anim(&frame, child.uuid));
}

/// The animation-off section: an animation on, then the off mode. The recorded
/// root bytes are the empty blob the pin stores for the off mode — a Ferroan
/// write that kept the first animation, or stored a zeroed 16 bytes instead of
/// the empty blob, fails the compare.
#[test]
fn the_anim_off_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("anim-off");
    let script = recording.script("anim-off");
    let root = section.prim("root");
    let frame = tx_frame(vec![tx_part(
        root.uuid,
        1,
        root.mask,
        Some(TX_ITEM_ANIM_OFF),
        false,
    )]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_ANIM_OFF,
        script.source,
        section.says.len(),
    );
    assert_says("anim-off", &script.cases, &says, &section.says);
    let want = section
        .root_anim
        .as_ref()
        .expect("the parse checked the root animation line");
    assert_anim("anim-off", want, &read_anim(&frame, root.uuid));
}

/// The link section: `llSetLinkTexture` writes the child (link 2) then the root
/// (link 1), each read back on the script's own prim, so the child write leaves
/// the root `NULL_KEY` and the root write answers the name. The child's
/// face-zero asset id is the compare for the child write the root's getter
/// cannot see; a link selection that wrote the wrong prim fails both.
#[test]
fn the_link_section_matches_the_phlox_recording() {
    let recording = tx_recording();
    let section = recording.section("link");
    let script = recording.script("link");
    let root = section.prim("root");
    let child = section.prim("child");
    let frame = tx_frame(vec![
        tx_part(root.uuid, 1, root.mask, Some(TX_ITEM_LINK), true),
        tx_part(child.uuid, 2, child.mask, None, false),
    ]);
    let says = start_tx_script(
        &frame,
        root.uuid,
        TX_ITEM_LINK,
        script.source,
        section.says.len(),
    );
    assert_says("link", &script.cases, &says, &section.says);
    let want = section
        .child_tex
        .expect("the parse checked the child-tex line");
    assert_eq!(
        read_texture_id(&frame, child.uuid),
        want,
        "the child's face-zero texture is not the asset the pin recorded"
    );
}

/// The pin's null-host rule that no recording can carry (D181): a scene call
/// whose part is gone — the owner names no live part, in either owner shape —
/// answers what the pin's null host answers for all ten functions of the row
/// (`LSLSystemAPI.cs` 9522-9656 at Pin10): `NULL_KEY` for `llGetTexture`, the
/// zero vector for `llGetTextureOffset` and `llGetTextureScale`, the zero
/// rotation for `llGetTextureRot`, the five entry writes' delayed void carrying
/// the pin's `ScriptSleep(200)` — the sleep running whether or not the host
/// resolved — and `llSetTextureAnim` its plain void. The harness cannot drive it
/// from a recording: a part derezzed before its script rezzes never runs the
/// script at all. The live part beside the gone ones carries the `tex` item and
/// an empty default texture, so a handler that wrote past the missing part moves
/// that part's face-zero texture and the closing read refuses it.
#[test]
fn a_gone_part_answers_the_pins_null_host() {
    let live = Uuid::from_u128(TX_ROOT_UUID);
    let gone = Uuid::from_u128(0x5000_dead);
    let frame = tx_frame(vec![tx_part(live, 1, 0x0000_e000, None, true)]);
    let before = read_texture_id(&frame, live);
    let delayed = SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms: 200,
        shout: None,
    };
    let nil_text = SceneAnswer::Value(SceneValue::Text(Uuid::nil().to_string().into_bytes()));
    let zero_vector = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));

    for owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        let call = |func: i32, args: SceneArgs| {
            scene_call_answer(
                &frame,
                SceneCall {
                    func,
                    owner,
                    session: SessionId::Item(Uuid::nil()),
                    item: None,
                    args,
                },
            )
        };
        assert_eq!(
            call(
                SCENE_GET_TEXTURE,
                SceneArgs {
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            nil_text,
            "the gone part's llGetTexture is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_GET_TEXTURE_OFFSET,
                SceneArgs {
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            zero_vector,
            "the gone part's llGetTextureOffset is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_GET_TEXTURE_SCALE,
                SceneArgs {
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            zero_vector,
            "the gone part's llGetTextureScale is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_GET_TEXTURE_ROT,
                SceneArgs {
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            SceneAnswer::Value(SceneValue::Float(0.0)),
            "the gone part's llGetTextureRot is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_SET_TEXTURE,
                SceneArgs {
                    texts: vec![b"tex".to_vec()],
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            delayed,
            "the gone part's llSetTexture is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_SCALE_TEXTURE,
                SceneArgs {
                    floats: vec![1.0, 1.0],
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            delayed,
            "the gone part's llScaleTexture is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_OFFSET_TEXTURE,
                SceneArgs {
                    floats: vec![1.0, 1.0],
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            delayed,
            "the gone part's llOffsetTexture is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_ROTATE_TEXTURE,
                SceneArgs {
                    floats: vec![0.0],
                    ints: vec![0],
                    ..SceneArgs::default()
                }
            ),
            delayed,
            "the gone part's llRotateTexture is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_SET_TEXTURE_ANIM,
                SceneArgs {
                    ints: vec![0, 0, 1, 1],
                    floats: vec![0.0, 1.0, 1.0],
                    ..SceneArgs::default()
                }
            ),
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's llSetTextureAnim is not the pin's null host"
        );
        assert_eq!(
            call(
                SCENE_SET_LINK_TEXTURE,
                SceneArgs {
                    ints: vec![1, 0],
                    texts: vec![b"tex".to_vec()],
                    ..SceneArgs::default()
                }
            ),
            delayed,
            "the gone part's llSetLinkTexture is not the pin's null host"
        );
    }

    let after = read_texture_id(&frame, live);
    assert_eq!(
        after, before,
        "the gone part's writes moved the live part's face-zero texture"
    );
}
