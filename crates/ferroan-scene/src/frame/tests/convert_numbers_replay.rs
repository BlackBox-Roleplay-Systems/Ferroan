// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q877's row through a running script: the `convert-numbers` recording's one
//! script section, replayed on the Ferroan frame through the region-start path.
//!
//! `fixtures/script-oracle/convert-numbers-hollow.lsl` says a line, writes
//! `PRIM_TYPE`'s case 0 hollow with `llUnescapeURL("%E2%80%AF%E2%88%9E")` — a
//! narrow no-break space (U+202F) before the infinity sign (U+221E) — and says a
//! second line. The text reaches `Convert.ToDouble` at 8410, the arm
//! `prim_shape`'s `type_double` ports, and the two answers part the whole way:
//! the runtime's word arm trims every `White_Space` code point, takes the
//! infinity, and the clamp at 8814-8815 leaves `50000 * 0.99` as the profile,
//! which is the recording's `hollow-profile after 49500`; a conversion that
//! trimmed only the six ASCII whites refuses the text instead, and nothing
//! between 8410 and the syscall's caller catches it, so the throw leaves the
//! call and stops the script the way Q502's `type-throw-hole` section records.
//! A Ferroan that refused would speak the first line and no more.
//!
//! The says are compared byte for byte against the recording, in the order the
//! engine spoke them, and the hollow profile is read from the stored part after
//! the run — the read the script cannot make of its own host, and the one the
//! clamp leaves. The script's own digest is checked against the recording's
//! `script` line, so this replay cannot drift from the fixture it claims to run.

use super::*;

use std::sync::mpsc;
use std::time::Duration;

use ferroan_scripting::RegionNote;
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const CONVERT_NUMBERS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note.
const CONVERT_NUMBERS_WAIT: Duration = Duration::from_secs(30);

/// This replay's part and item ids, in a family no other replay uses. The
/// recording names none of them: the run carries no kill, so no shout names an
/// asset key and no line renders an id.
const CONVERT_UUID: u128 = 0x5087_0001;
const CONVERT_ITEM: u128 = 0x5087_0011;

/// The placement and the scale the pin's harness gives the part: a region-centre
/// position, identity, and the default box's half metre (`PrimitiveBaseShape.cs`
/// 315-322 at Pin10, as `prim_params_replay`'s own part takes them).
const CONVERT_AT: [f32; 3] = [128.0, 128.0, 30.0];
const CONVERT_IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const CONVERT_SCALE: [f32; 3] = [0.5, 0.5, 0.5];

/// The flat ground under the part, as every other shape replay runs on.
const CONVERT_GROUND: f32 = 20.0;

const CONVERT_SOURCE: &str =
    include_str!("../../../../../fixtures/script-oracle/convert-numbers-hollow.lsl");
const CONVERT_RECORDING: &str =
    include_str!("../../../../../fixtures/script-oracle/convert-numbers.txt");

/// What the recording's one script section holds.
struct ConvertSection {
    engine: String,
    script: String,
    says: Vec<(i32, Vec<u8>)>,
    hollow_before: u16,
    hollow_after: u16,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).unwrap())
        .collect()
}

/// The script section of `convert-numbers.txt`, after checking its pin and that
/// the section is the one this file replays.
fn convert_section() -> ConvertSection {
    let mut engine = None;
    let mut script = None;
    let mut says = Vec::new();
    let mut hollow_before = None;
    let mut hollow_after = None;
    let mut in_section = false;
    let mut pinned = false;
    for line in CONVERT_RECORDING.lines() {
        if let Some(rest) = line.strip_prefix("pin ") {
            assert_eq!(
                rest, CONVERT_NUMBERS_PIN,
                "the recording is not the one at the pin"
            );
            pinned = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("section ") {
            in_section = rest == "script-hollow";
            continue;
        }
        if !in_section {
            continue;
        }
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a script-hollow line has no value: {line:?}"));
        match key {
            "engine" => engine = Some(rest.to_owned()),
            "script" => script = Some(rest.to_owned()),
            "said" => {
                let (channel, bytes) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line has two words: {line:?}"));
                says.push((channel.parse().unwrap(), hex_bytes(bytes)));
            }
            "hollow-profile" => {
                let (when, value) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a hollow-profile line has two words: {line:?}"));
                let parsed: u16 = value.parse().unwrap();
                match when {
                    "before" => hollow_before = Some(parsed),
                    "after" => hollow_after = Some(parsed),
                    other => panic!("the hollow profile reads {other:?}"),
                }
            }
            other => panic!("an unknown script-hollow line {other:?}"),
        }
    }
    assert!(pinned, "convert-numbers.txt carries no pin line");
    ConvertSection {
        engine: engine.expect("the script section names no engine"),
        script: script.expect("the script section names no script"),
        says,
        hollow_before: hollow_before.expect("the hollow profile is not read before the run"),
        hollow_after: hollow_after.expect("the hollow profile is not read after the run"),
    }
}

/// One stored part for the replay: a blank part with the given uuid at the given
/// position and rotation, the default box's shape at the scale the pin's harness
/// gives it, full perm for its owner as `SceneObjectPart` initialises the mask,
/// and one running LSL item.
fn convert_part(uuid: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.name = "CNPrim".to_owned();
    part.group_position = CONVERT_AT;
    part.rotation = CONVERT_IDENTITY;
    part.offset = [0.0; 3];
    part.link_num = 1;
    part.shape = crate::objects::default_box();
    part.shape.scale = CONVERT_SCALE;
    part.owner_mask = ferroan_types::PERM_ALL_AND_EXPORT;
    part.color = 0xFF00_0000;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(CONVERT_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding that one part over the flat terrain and the one-parcel cover,
/// as every other shape replay's frame does.
fn convert_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![CONVERT_GROUND; 256 * 256]);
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

/// The stored part's hollow profile, read through the same layers the scene's
/// own reads resolve through.
fn convert_hollow(frame: &TerrainFrame, uuid: Uuid) -> u16 {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    let view = frame
        .objects
        .view(local)
        .unwrap_or_else(|| panic!("the part {uuid} has no view"));
    frame.objects.with_edits(view.part).shape.profile_hollow
}

#[test]
fn the_hollow_section_matches_the_phlox_recording() {
    let section = convert_section();
    assert_eq!(
        section.engine, "InWorldz.Phlox",
        "convert-numbers.txt was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        section.script,
        sha256_hex(CONVERT_SOURCE.as_bytes()),
        "convert-numbers-hollow.lsl is not the script the engine ran"
    );
    assert_eq!(
        section.says.len(),
        2,
        "the recording holds {} says",
        section.says.len()
    );

    let uuid = Uuid::from_u128(CONVERT_UUID);
    let frame = convert_frame(vec![convert_part(uuid)]);
    assert_eq!(
        convert_hollow(&frame, uuid),
        section.hollow_before,
        "the part does not start at the hollow the pin read"
    );

    let item = RegionScriptItem {
        item_id: Uuid::from_u128(CONVERT_ITEM),
        part_id: uuid,
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            CONVERT_SOURCE.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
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
        // 8410 sits outside the case's catch, so a refusal here is the kill the
        // pin's own run would have recorded: the script stops where the
        // conversion left the syscall and the say after the call never runs.
        other => panic!("the hollow rule threw and the script stopped: {other:?}"),
    };
    assert_eq!(
        says.len(),
        section.says.len(),
        "Ferroan spoke a different number of says"
    );
    for (index, (say, (channel, want))) in says.iter().zip(&section.says).enumerate() {
        assert_eq!(say.channel, *channel, "say {index} rode the wrong channel");
        assert_eq!(
            &say.message,
            want,
            "say {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    let notes = match rx.recv_timeout(CONVERT_NUMBERS_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    assert_eq!(
        notes.len(),
        section.says.len(),
        "the sink saw a different number of says"
    );
    assert_eq!(
        convert_hollow(&frame, uuid),
        section.hollow_after,
        "the hollow the clamp left is not the one the pin stored"
    );
}
