// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q506's text, sit and touch text, click action, particle and sit-flag
//! recording against the pin: `fixtures/script-oracle/text.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the
//! entry the production region start runs and the entry the bridge's part
//! owner serves (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while this frame thread answers its own request
//! loop).
//!
//! The row's functions have no read-back but `llGetLinkSitFlags`, so the
//! recording's evidence is the part dump: every section records every part
//! of its group before the run — the pin's fresh-part state, which the
//! replay's fixture has to reproduce field for field, the opaque-black text
//! colour and the fresh ALLOW_UNSIT default included — and after it: the
//! floating text and its packed ARGB colour, the touch and sit labels, the
//! click byte, the particle blob and the sit-flag word. Each dump line also
//! carries the part's `PseudoCRC`, which the pin's `ScheduleFullUpdate`
//! increments even with zero clients: the after-minus-before delta is the
//! number of full updates the section's calls scheduled, and the replay
//! compares it against the wire CRC the frame's own `revise_steps` advanced
//! (the fixture pins a fixed baseline so the delta is exact).
//!
//! Nineteen sections, one per part state or function cluster, each with its
//! own script (`TEXT_SCRIPTS` ties every section name to its file, and the
//! recording's `script` line ties the file to the said lines). The compare
//! per section: every recorded part's before and after state, every said
//! line byte for byte, the queue empty, and each part's CRC delta.
//!
//! What the recording cannot carry is recorded beside it, not here: the PAY
//! fallback's money-event half (the pin keeps PAY when a script in the part
//! or its root declares a money event; Ferroan has no declared-event mask
//! and applies the fallback unconditionally — docs/found/Q506.md) and
//! `KeyOrName`'s inventory-name branch (the pin searches the part's task
//! inventory first; the Ferroan scene carries no per-part task inventory).
//! A section whose script declared a money event or named an inventory item
//! would record the divergence as a failure, so none does.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const TEXT_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const TEXT_WAIT: Duration = Duration::from_secs(30);

/// The part ids the replay's fixtures carry, as the oracle sets them
/// (Text.cs): the shared Source id for the solo sections — the fallback
/// section's blob embeds it as the `SRC_TARGET_KEY` answer — and the fixed
/// linkset root and child.
const TEXT_SOLO_UUID: u128 = 0x0000_0000_0000_0000_0000_0000_0000_1111;
const TEXT_ROOT_UUID: u128 = 0x0000_0000_0000_0000_0000_0000_0050_6001;
const TEXT_CHILD_UUID: u128 = 0x0000_0000_0000_0000_0000_0000_0050_6002;

/// The replay's rezzed item ids, distinct per part shape.
const TEXT_ITEM_SOLO: u128 = 0x5060_0000_0000_0000_0000_0000_0000_0011;
const TEXT_ITEM_CHILD: u128 = 0x5060_0000_0000_0000_0000_0000_0000_0012;

/// The fixture's wire-CRC baseline. The pin's own baseline is the clock's
/// low bits and moves every run, so only its deltas are recorded; the
/// fixture pins one, `restored_crc` keeps a stored non-zero value, and the
/// replay's deltas are the frame's own arithmetic on it.
const TEXT_CRC_BASE: u32 = 0x5060_0001;

/// The pin's script-load machinery, which the recording's linkset sections
/// carry on the script part's CRC on top of the functions' own: the rez
/// posts the load, the pump processes it, and the interpreter's creation
/// reports the script's event mask (`SetScriptEventFlags`,
/// PhloxExecutionScheduler.cs 374, LSLSystemAPI.cs 559-570),
/// `SetScriptEvents` takes it (SceneObjectPart.cs 4256-4272 — a fresh
/// script id never early-returns), and a script part that is NOT the
/// linkset root schedules one full update there (`aggregateScriptEvents`,
/// 5451-5500: the non-root branch's `ScheduleFullUpdate` at 5499, while
/// the root's branch only re-aggregates the group and schedules nothing).
/// A later call with an unchanged mask early-returns in `SetScriptEvents`,
/// so the child carries exactly one. The solo sections' script part is the
/// root and carries none. The linkset root carries one schedule of its own
/// in the BEFORE dump — the link itself: `AdjustChildPrimPermissions` ends
/// with `RootPart.ScheduleFullUpdate()`, SceneObjectGroup.cs 5501 — and it
/// cancels, the compare taking the deltas from the recording's own before
/// values. The compare subtracts this one increment from the script part's
/// delta in the linkset sections; docs/found/Q506.md carries the mechanism.
const ENGINE_SCRIPT_LOAD_SCHEDULE: u32 = 1;

/// Every section's script, in the recording's section order: the name the
/// section line carries and the file the tool wrote beside it. A section the
/// table does not carry, or a file whose hash the recording's `script` line
/// does not match, fails the parse.
const TEXT_SCRIPTS: &[(&str, &str)] = &[
    (
        "text",
        include_str!("../../../../../fixtures/script-oracle/text.lsl"),
    ),
    (
        "touch_sit",
        include_str!("../../../../../fixtures/script-oracle/touch-sit.lsl"),
    ),
    (
        "click",
        include_str!("../../../../../fixtures/script-oracle/click.lsl"),
    ),
    (
        "click_pay",
        include_str!("../../../../../fixtures/script-oracle/click-pay.lsl"),
    ),
    (
        "click_wrap_300",
        include_str!("../../../../../fixtures/script-oracle/click-wrap-300.lsl"),
    ),
    (
        "click_wrap_minus",
        include_str!("../../../../../fixtures/script-oracle/click-wrap-minus.lsl"),
    ),
    (
        "particles_full",
        include_str!("../../../../../fixtures/script-oracle/particles-full.lsl"),
    ),
    (
        "particles_defaults",
        include_str!("../../../../../fixtures/script-oracle/particles-defaults.lsl"),
    ),
    (
        "particles_empty",
        include_str!("../../../../../fixtures/script-oracle/particles-empty.lsl"),
    ),
    (
        "particles_limits",
        include_str!("../../../../../fixtures/script-oracle/particles-limits.lsl"),
    ),
    (
        "particles_nan",
        include_str!("../../../../../fixtures/script-oracle/particles-nan.lsl"),
    ),
    (
        "particles_fallback",
        include_str!("../../../../../fixtures/script-oracle/particles-fallback.lsl"),
    ),
    (
        "particles_odd",
        include_str!("../../../../../fixtures/script-oracle/particles-odd.lsl"),
    ),
    (
        "particles_pack",
        include_str!("../../../../../fixtures/script-oracle/particles-pack.lsl"),
    ),
    (
        "sitflags",
        include_str!("../../../../../fixtures/script-oracle/sitflags.lsl"),
    ),
    (
        "sitflags_linkset",
        include_str!("../../../../../fixtures/script-oracle/sitflags-linkset.lsl"),
    ),
    (
        "link_particles",
        include_str!("../../../../../fixtures/script-oracle/link-particles.lsl"),
    ),
    (
        "host_linkset",
        include_str!("../../../../../fixtures/script-oracle/host-linkset.lsl"),
    ),
    (
        "link_numbers",
        include_str!("../../../../../fixtures/script-oracle/link-numbers.lsl"),
    ),
];

/// One recorded part dump line: the fields the replay reads back, keyed by
/// the UUID the dump carries.
struct PartDump {
    uuid: String,
    link_num: i32,
    text: Vec<u8>,
    color: u32,
    touch: Vec<u8>,
    sit: Vec<u8>,
    click: u8,
    particles: Vec<u8>,
    sit_flags: i32,
    stored: i32,
    unsit: bool,
    scripted: bool,
    target: bool,
    crc: i32,
}

/// One recorded section: its name, its script and the script's hash, the
/// said bytes in order, the part dumps before and after, and the queue the
/// run left.
struct TextSection {
    name: String,
    script_file: &'static str,
    script: &'static str,
    script_hash: String,
    says: Vec<Vec<u8>>,
    before: Vec<PartDump>,
    after: Vec<PartDump>,
    queue: Option<usize>,
}

/// The recording and its nineteen script files, every tie checked: the
/// digest over the recording, the pin, the engine, the section order against
/// the script table, and the script hash per section.
fn text_recording() -> Vec<TextSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/text.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/text.sha256");
    assert_eq!(
        text_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<TextSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(TEXT_PIN),
                    "text.txt is not the recording at the pin"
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
                    index < TEXT_SCRIPTS.len(),
                    "the recording holds a section past the script table: {name}"
                );
                let (script_name, script) = TEXT_SCRIPTS[index];
                assert_eq!(
                    script_name, name,
                    "the recording's section order and the script table diverge at {name}"
                );
                sections.push(TextSection {
                    name: name.to_owned(),
                    script_file: script_name,
                    script,
                    script_hash: text_sha256(script.as_bytes()),
                    says: Vec::new(),
                    before: Vec::new(),
                    after: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "text.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = current_text_section(&mut sections);
                assert_eq!(
                    section.script_hash, hash,
                    "the {} section is not the recording of {}",
                    section.name, section.script_file
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = text_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_text_section(&mut sections).says.push(bytes);
            }
            Some("part") => {
                let dump = parse_part_line(&mut words);
                let section = current_text_section(&mut sections);
                match dump.when {
                    "before" => section.before.push(dump.dump),
                    _ => section.after.push(dump.dump),
                }
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_text_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in text.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        TEXT_SCRIPTS.len(),
        "the recording holds {} sections, the script table {}",
        sections.len(),
        TEXT_SCRIPTS.len()
    );
    for section in &sections {
        assert!(
            !section.says.is_empty(),
            "the {} section recorded no said lines",
            section.name
        );
        assert!(
            !section.before.is_empty() && section.before.len() == section.after.len(),
            "the {} section's dumps do not pair: {} before, {} after",
            section.name,
            section.before.len(),
            section.after.len()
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
fn current_text_section(sections: &mut [TextSection]) -> &mut TextSection {
    sections
        .last_mut()
        .expect("a text.txt line before any section")
}

/// One recorded part dump line, split into its `when` and its fields.
fn parse_part_line<'a>(words: &mut impl Iterator<Item = &'a str>) -> PartLine<'a> {
    let when = words
        .next()
        .unwrap_or_else(|| panic!("a part line has no before/after"));
    assert!(
        when == "before" || when == "after",
        "a part line is neither before nor after: {when}"
    );
    let link_num: i32 = words
        .next()
        .unwrap_or_else(|| panic!("a part line has no link number"))
        .parse()
        .expect("the link number is a number");
    let uuid = part_field(words, "uuid").to_owned();
    let text = text_or_dash(part_field(words, "text"));
    let color = u32::from_str_radix(part_field(words, "color"), 16)
        .unwrap_or_else(|error| panic!("a part line's colour is not hex: {error}"));
    let touch = text_or_dash(part_field(words, "touch"));
    let sit = text_or_dash(part_field(words, "sit"));
    let click: u8 = part_field(words, "click")
        .parse()
        .unwrap_or_else(|error| panic!("a part line's click is not a byte: {error}"));
    let particles = text_or_dash(part_field(words, "particles"));
    let sit_flags: i32 = part_field(words, "sitflags")
        .parse()
        .unwrap_or_else(|error| panic!("a part line's sit flags are not a number: {error}"));
    let stored: i32 = part_field(words, "stored")
        .parse()
        .unwrap_or_else(|error| panic!("a part line's stored flags are not a number: {error}"));
    let unsit = part_bit(words, "unsit");
    let scripted = part_bit(words, "scripted");
    let target = part_bit(words, "target");
    let crc: i32 = part_field(words, "crc")
        .parse()
        .unwrap_or_else(|error| panic!("a part line's CRC is not a number: {error}"));
    assert!(words.next().is_none(), "a part line has extra words");
    PartLine {
        when,
        dump: PartDump {
            uuid,
            link_num,
            text,
            color,
            touch,
            sit,
            click,
            particles,
            sit_flags,
            stored,
            unsit,
            scripted,
            target,
            crc,
        },
    }
}

/// A parsed part line's `when` beside its fields.
struct PartLine<'a> {
    when: &'a str,
    dump: PartDump,
}

/// One keyed field of a part line: the key must be the one the format names,
/// in the order the format names it.
fn part_field<'a>(words: &mut impl Iterator<Item = &'a str>, label: &str) -> &'a str {
    let key = words
        .next()
        .unwrap_or_else(|| panic!("a part line has no {label} field"));
    assert_eq!(key, label, "a part line's {label} field moved");
    words
        .next()
        .unwrap_or_else(|| panic!("the {label} field has no value"))
}

/// One 0/1 field of a part line.
fn part_bit<'a>(words: &mut impl Iterator<Item = &'a str>, label: &str) -> bool {
    let value = part_field(words, label);
    match value {
        "0" => false,
        "1" => true,
        other => panic!("a part line's {label} field is not 0 or 1: {other}"),
    }
}

/// A hex-or-dash field: "-" is the empty text or blob.
fn text_or_dash(value: &str) -> Vec<u8> {
    if value == "-" {
        Vec::new()
    } else {
        text_hex_decode(value)
    }
}

/// One stored part for the replay: a blank part with the given uuid, link
/// number and item, carrying the pin's fresh-part defaults the recording's
/// before dumps prove — the opaque-black text colour (`SceneObjectPart.cs`
/// 362), not zero — and the fixed CRC baseline.
fn text_part(uuid: u128, link_num: i32, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.link_num = link_num;
    part.color = 0xFF00_0000;
    part.pseudo_crc = Some(TEXT_CRC_BASE as i32);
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
fn text_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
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
/// and the sink's notes (the scale replay's own path — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39)).
fn start_text_script(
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
    let notes = match rx.recv_timeout(TEXT_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// The replay's read of one part's state, through the frame: the stored
/// scene's own read, on the frame thread.
fn read_state(frame: &TerrainFrame, uuid: Uuid) -> crate::stored_scene::PartState {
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
}

/// Every said line against the recording, byte for byte.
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

/// One recorded part dump against the replay's read of the same part: the
/// UUID ties the two, and every field the dump carries compares.
fn assert_dump(what: &str, dump: &PartDump, state: &crate::stored_scene::PartState) {
    let uuid = Uuid::parse_str(&dump.uuid).unwrap_or_else(|error| {
        panic!(
            "the recording's part UUID is not one: {}: {error}",
            dump.uuid
        )
    });
    assert_eq!(
        dump.uuid,
        uuid.to_string(),
        "{what}: the recording's UUID is not canonical"
    );
    assert_eq!(&dump.text, &state.text, "{what}: the floating text");
    assert_eq!(dump.color, state.color, "{what}: the packed ARGB colour");
    assert_eq!(&dump.touch, &state.touch_name, "{what}: the touch label");
    assert_eq!(&dump.sit, &state.sit_name, "{what}: the sit label");
    assert_eq!(dump.click, state.click_action, "{what}: the click action");
    assert_eq!(
        &dump.particles, &state.particles,
        "{what}: the particle blob"
    );
    assert_eq!(dump.unsit, state.allow_unsit, "{what}: ALLOW_UNSIT");
    assert_eq!(
        dump.scripted, state.scripted_sit_only,
        "{what}: SCRIPTED_ONLY"
    );
    assert_eq!(
        dump.stored, state.sit_flags_stored,
        "{what}: SitFlagsStored"
    );
    assert_eq!(
        dump.target, state.sit_target_active,
        "{what}: the sit target"
    );
    assert_eq!(dump.sit_flags, state.sit_flags, "{what}: the sit flags");
}

/// One section's full replay: the fixture's parts, the before dumps, the
/// run, the said lines, the after dumps and each part's CRC delta.
///
/// `fixture` are the frame's stored parts as (UUID, link number): the pin's
/// `SetRootPart` gives a solo root link number 0 and a link puts the root at
/// 1 and the child at 2 (`SceneObjectGroup.cs` 2898, 2912-2915), and the
/// dumps record the same numbers — a dump whose link number the fixture does
/// not carry for that part fails here. `script_part`/`script_item` name the
/// part the script rezzes into and the item it rezzes as, and
/// `engine_script_load` the engine's script-load schedule the script part
/// carries on top of the functions' own (zero for the solo sections, whose
/// script part is the root).
fn replay_section(
    section: &TextSection,
    frame: &TerrainFrame,
    fixture: &[(Uuid, i32)],
    script_part: Uuid,
    script_item: u128,
    engine_script_load: u32,
) {
    for dump in &section.before {
        let uuid = Uuid::parse_str(&dump.uuid).unwrap_or_else(|error| {
            panic!(
                "the {} before dump carries a bad UUID: {error}",
                section.name
            )
        });
        let Some((_, want_link_num)) = fixture.iter().find(|(part, _)| *part == uuid) else {
            panic!(
                "the {} before dump names {}, which the fixture does not carry",
                section.name, dump.uuid
            );
        };
        assert_eq!(
            dump.link_num, *want_link_num,
            "the {} section's part {} is link number {}, the fixture's is {}",
            section.name, uuid, dump.link_num, want_link_num
        );
        let state = read_state(frame, uuid);
        assert_eq!(
            state.crc,
            Some(TEXT_CRC_BASE),
            "the {} section's {} baseline is not the fixture's: the admit path moved it",
            section.name,
            uuid
        );
        assert_dump(&format!("{} before {}", section.name, uuid), dump, &state);
    }
    assert_eq!(
        section.before.len(),
        fixture.len(),
        "the {} section dumps {} parts, the fixture carries {}",
        section.name,
        section.before.len(),
        fixture.len()
    );

    let (says, notes) = start_text_script(frame, script_part, script_item, section.script);
    assert_says(&section.name, &says, &section.says);
    assert_says(&format!("{} sink", section.name), &notes, &section.says);

    for dump in &section.after {
        let uuid = Uuid::parse_str(&dump.uuid).unwrap_or_else(|error| {
            panic!(
                "the {} after dump carries a bad UUID: {error}",
                section.name
            )
        });
        let state = read_state(frame, uuid);
        assert_dump(&format!("{} after {}", section.name, uuid), dump, &state);
        let before = section
            .before
            .iter()
            .find(|line| line.uuid == dump.uuid)
            .unwrap_or_else(|| panic!("the {} after dump has no before line", section.name));
        // The pin's delta as the frame's own arithmetic answers it: the
        // recording's CRCs are the part's `PseudoCRC`, pinned to one base
        // by the set so the lines do not move between runs, the delta the
        // bit pattern the two readings differ by, and the fixture's
        // baseline cancels the frame's side. The script part of a linkset
        // section additionally carries the engine's script-load schedule,
        // which the functions do not run.
        let mut want = dump.crc.wrapping_sub(before.crc) as u32;
        if uuid == script_part {
            want = want.wrapping_sub(engine_script_load);
        }
        let got = state
            .crc
            .unwrap_or_else(|| panic!("the {} part's after read has no CRC", section.name))
            .wrapping_sub(TEXT_CRC_BASE);
        assert_eq!(
            got, want,
            "the {} part {} scheduled {} full updates, the pin recorded {}",
            section.name, uuid, got, want
        );
    }
}

/// One solo section's replay: the shared Source part, with the sit target
/// the sitflags section sets.
fn replay_solo(name: &str, sit_target: bool) {
    let sections = text_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let mut part = text_part(TEXT_SOLO_UUID, 0, Some(TEXT_ITEM_SOLO));
    if sit_target {
        // The pin's SetSitTarget(true, <0,1,0>, Identity): the explicit
        // active state and the offset, as SceneObjectPart.cs 211-216 records
        // them and IsSitTargetSet derives from them.
        part.sit_target_position = [0.0, 1.0, 0.0];
        part.sit_target_active = true;
    }
    let frame = text_frame(vec![part]);
    replay_section(
        section,
        &frame,
        &[(Uuid::from_u128(TEXT_SOLO_UUID), 0)],
        Uuid::from_u128(TEXT_SOLO_UUID),
        TEXT_ITEM_SOLO,
        0,
    );
}

/// One linkset section's replay: the fixed root and child, the script in the
/// child (the pin's m_host is the part itself).
fn replay_linkset(name: &str) {
    let sections = text_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let root = text_part(TEXT_ROOT_UUID, 1, None);
    let child = text_part(TEXT_CHILD_UUID, 2, Some(TEXT_ITEM_CHILD));
    let frame = text_frame(vec![root, child]);
    replay_section(
        section,
        &frame,
        &[
            (Uuid::from_u128(TEXT_ROOT_UUID), 1),
            (Uuid::from_u128(TEXT_CHILD_UUID), 2),
        ],
        Uuid::from_u128(TEXT_CHILD_UUID),
        TEXT_ITEM_CHILD,
        ENGINE_SCRIPT_LOAD_SCHEDULE,
    );
}

// ── The sections ─────────────────────────────────────────────────────────────
//
// One test per section, named after it: a section that drifts fails alone,
// by name, and the compare inside is the same for all of them.

/// The text section: llSetText's plain write, its identical rewrite (the
/// no-schedule case the pin's SetText comparison answers), the clamped
/// colour and over-one alpha, the 254-byte cap, the character-boundary cut
/// that drops both e-acute, the empty write — and the two echo rewrites
/// that re-send what each cut stored: their no-schedule answer is the
/// cut's proof, because a cut that landed at another width leaves the
/// echo a change and the section one schedule more. The section still
/// schedules five.
#[test]
fn the_text_section_matches_the_phlox_recording() {
    replay_solo("text", false);
}

/// The touch_sit section: the two labels' caps and empties — the section
/// ends with the over-limit touch write, so the final dump carries both
/// 36-byte cuts — the touch calls scheduling unconditionally and the sit
/// calls not.
#[test]
fn the_touch_sit_section_matches_the_phlox_recording() {
    replay_solo("touch_sit", false);
}

/// The click section: the ten CLICK_ACTION_* values in order, the last one
/// final, every call scheduling.
#[test]
fn the_click_section_matches_the_phlox_recording() {
    replay_solo("click", false);
}

/// The click_pay section: PAY's fallback to NONE — the pin's money-event
/// rule's no-money-event half, which the recording can carry and Ferroan's
/// unconditional fallback answers the same.
#[test]
fn the_click_pay_section_matches_the_phlox_recording() {
    replay_solo("click_pay", false);
}

/// The click_wrap_300 section: the byte cast's upper wrap, 300 to 44, final
/// in its own section so a saturating handler fails.
#[test]
fn the_click_wrap_300_section_matches_the_phlox_recording() {
    replay_solo("click_wrap_300", false);
}

/// The click_wrap_minus section: the byte cast's lower wrap, -1 to 255,
/// final in its own section for the same reason.
#[test]
fn the_click_wrap_minus_section_matches_the_phlox_recording() {
    replay_solo("click_wrap_minus", false);
}

/// The particles_full section: every rule with distinctive binary-exact
/// values, the deprecated angle rules before the replacement rules, and the
/// blob's bytes — the order-sensitive PartFlags bit and the final angles
/// both proving it.
#[test]
fn the_particles_full_section_matches_the_phlox_recording() {
    replay_solo("particles_full", false);
}

/// The particles_defaults section: a one-rule list over the SL defaults —
/// the blob proves every default value the pin's system starts with.
#[test]
fn the_particles_defaults_section_matches_the_phlox_recording() {
    replay_solo("particles_defaults", false);
}

/// The particles_empty section: the empty list's clear and its schedule.
#[test]
fn the_particles_empty_section_matches_the_phlox_recording() {
    replay_solo("particles_empty", false);
}

/// The particles_limits section: every clamp's over-limit answer, and the
/// unlimited SRC_MAX_AGE going negative into the packer's zero.
#[test]
fn the_particles_limits_section_matches_the_phlox_recording() {
    replay_solo("particles_limits", false);
}

/// The particles_nan section: the NaN burst rate riding the `if` floor to
/// the packer's zero.
#[test]
fn the_particles_nan_section_matches_the_phlox_recording() {
    replay_solo("particles_nan", false);
}

/// The particles_fallback section: the unparseable texture's UUID.Zero and
/// the unparseable target's answer of the part's own UUID — the blob embeds
/// the fixture's, so a wrong fallback or a wrong UUID order fails the bytes.
#[test]
fn the_particles_fallback_section_matches_the_phlox_recording() {
    replay_solo("particles_fallback", false);
}

/// The particles_odd section: the pair loop's three refusals — an unknown
/// rule id, a string rule id and a trailing odd element.
#[test]
fn the_particles_odd_section_matches_the_phlox_recording() {
    replay_solo("particles_odd", false);
}

/// The particles_pack section: the two byte positions the port's fixed
/// packing divergences sat in — a texture and a target key whose first
/// eight bytes are all non-zero (the probed UUID and the index run, packed
/// in the text order the pin's own compiled packer answers, BitPack.cs
/// 250-273, where every other recorded UUID is zero there), and a glow
/// pair (-1.0 against 1.0) whose start byte is the pin's unchecked-cast
/// wrap (1, ParticleSystem.cs 364-365, HasGlow's || at 218 keeping the
/// two bytes on the blob), where a saturating cast answers 0. A wrong pack
/// order or a saturating glow cast reddens this section's blob.
#[test]
fn the_particles_pack_section_matches_the_phlox_recording() {
    replay_solo("particles_pack", false);
}

/// The sitflags section: the row's only in-script observable — eight
/// llGetLinkSitFlags readbacks said by the script itself, across LINK_THIS,
/// the empty solo selection and LINK_ROOT, with the sit-target bit surviving
/// every write and nothing scheduling.
#[test]
fn the_sitflags_section_matches_the_phlox_recording() {
    replay_solo("sitflags", true);
}

/// The sitflags_linkset section: the same word over a linked root and child
/// with the script in the child — the LINK_SET, ALL_CHILDREN and ROOT
/// selections and the first-part-of-each readbacks, per part.
#[test]
fn the_sitflags_linkset_section_matches_the_phlox_recording() {
    replay_linkset("sitflags_linkset");
}

/// The link_particles section: llLinkParticleSystem over LINK_SET,
/// LINK_ALL_OTHERS and LINK_THIS with the script in the child — the root's
/// and the child's final blobs differ, and each part's CRC advanced twice.
#[test]
fn the_link_particles_section_matches_the_phlox_recording() {
    replay_linkset("link_particles");
}

/// The host_linkset section: the four m_host writes landing on the child
/// with the root untouched, and the child's three schedules (text, touch,
/// click — sit schedules nothing).
#[test]
fn the_host_linkset_section_matches_the_phlox_recording() {
    replay_linkset("host_linkset");
}

/// The link_numbers section: the numeric link selectors — the child picked
/// by its positive link number 2 (the readbacks around the sit-flags write
/// and the particle write that lands on the child alone), the four negative
/// selectors as literals with the pin's own SlConst.cs 134-138 values (the
/// child's written word and the root's fresh word differ, so a transposed
/// OTHERS/CHILDREN pair reads back swapped words), and the number past the
/// last prim and the unknown negative each answering 0 with the unknown
/// negative's particle write landing nowhere.
#[test]
fn the_link_numbers_section_matches_the_phlox_recording() {
    replay_linkset("link_numbers");
}

/// The stored-link-number guard: a group whose stored child carries a link
/// number past the part count — the state the OAR read keeps (`finish_parts`'
/// original branch, xml_read.rs) and the MySQL loader keeps (objects.rs'
/// group build) — selects nothing for that number, as `GetLinkParts`'
/// `1 < n <= PrimCount` guard does (LSLSystemAPI.cs 7072-7077). The pin's
/// `GetLinkNumPart` scan (SceneObjectGroup.cs 4192-4215) would find the
/// child, but the script path never calls it past the count (the comment at
/// 7047). The recording cannot carry this state — a fresh linkset's stored
/// order is its link order, contiguous `1..count` — so the script below runs
/// it through the production start path: the child's link number 3 answers 0
/// for the read, the out-of-guard sit-flags and particle writes land
/// nowhere, and the LINK_ALL_CHILDREN write — which selects the child in
/// both answers — leaves the child's own word as the readback. Under the
/// unguarded scan the first two says carry the child's words (6 and 18) and
/// the child carries a blob instead.
#[test]
fn a_stored_link_number_past_the_part_count_selects_nothing() {
    const SCRIPT: &str = r#"default
{
    state_entry()
    {
        llSetLinkSitFlags(-3, 6);
        llSay(0, "get_child_by_3 " + (string)(llGetLinkSitFlags(3)));
        llSetLinkSitFlags(3, 18);
        llSay(0, "get_children_by_minus3 " + (string)(llGetLinkSitFlags(-3)));
        llLinkParticleSystem(3, [PSYS_PART_MAX_AGE, 12.0]);
        llSay(0, "particles_by_3");
    }
}
"#;
    let root = text_part(TEXT_ROOT_UUID, 1, None);
    let child = text_part(TEXT_CHILD_UUID, 3, Some(TEXT_ITEM_CHILD));
    let frame = text_frame(vec![root, child]);
    let (says, notes) = start_text_script(
        &frame,
        Uuid::from_u128(TEXT_CHILD_UUID),
        TEXT_ITEM_CHILD,
        SCRIPT,
    );
    let want = [
        b"get_child_by_3 0".to_vec(),
        b"get_children_by_minus3 6".to_vec(),
        b"particles_by_3".to_vec(),
    ];
    assert_says("stored_link_number", &says, &want);
    assert_says("stored_link_number sink", &notes, &want);
    // The stored state behind the words: the out-of-guard writes landed
    // nowhere, so the child carries the LINK_ALL_CHILDREN write's flags
    // (6 = ALLOW_UNSIT | SCRIPTED_ONLY) and no blob; the root, which no
    // selector here addresses, keeps its fresh word.
    let child_state = read_state(&frame, Uuid::from_u128(TEXT_CHILD_UUID));
    assert_eq!(
        child_state.sit_flags, 6,
        "the child carries the LINK_ALL_CHILDREN write, not the link-3 write"
    );
    assert!(
        child_state.particles.is_empty(),
        "the link-3 particle write selected nothing, as the pin's guard does"
    );
    let root_state = read_state(&frame, Uuid::from_u128(TEXT_ROOT_UUID));
    assert_eq!(root_state.sit_flags, 2, "the root keeps its fresh word");
    assert!(root_state.particles.is_empty(), "the root carries no blob");
}

// ── The viewer side ──────────────────────────────────────────────────────────
//
// The section replays run on frames with no viewers: `offer_properties_all`
// walks an empty order there and the `Offer::Full` emissions have nowhere to
// go, so the replays compare stored fields and CRC counters only. This test
// carries the viewer-facing half they cannot: one open viewer, the touch_sit
// section's five label writes, and the feed between them and the wire. Both
// queues merge per part (`PropertyQueue` and `EntityUpdateQueue` key on the
// local id), so the five writes leave one properties block and one full
// update — the three touch writes' schedules — for the addressed part, and
// the block carries the recording's own stored labels: what the pin's client
// would receive, byte for byte.

/// The wire form of a stored label: the recording's bytes plus the NUL
/// terminator `limited_text` appends to every non-empty field — the
/// recording holds the stored value, the feed carries the wire's.
fn wire_label(stored: &[u8]) -> Vec<u8> {
    let mut bytes = stored.to_vec();
    if !bytes.is_empty() {
        bytes.push(0);
    }
    bytes
}

#[test]
fn an_open_viewer_hears_the_label_writes_and_the_scheduled_full_update() {
    let agent = Uuid::from_u128(5061);
    let frame = text_frame(vec![text_part(TEXT_SOLO_UUID, 0, Some(TEXT_ITEM_SOLO))]);
    let feed = attach(&frame, agent).1;
    login(&frame, agent, pose_at([128.0, 128.0, 25.0]));
    // Initial data runs over the frames after the reply; let it land, then
    // clear it so the feed holds the section's own traffic only — the sale
    // test's shape.
    wait_frames(&frame, 6);
    let _ = full_flags(&feed, agent);
    let _ = feed.drain_properties(10_000);

    let sections = text_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "touch_sit")
        .unwrap_or_else(|| panic!("the recording holds no touch_sit section"));
    let recorded = section
        .after
        .iter()
        .find(|dump| dump.uuid == Uuid::from_u128(TEXT_SOLO_UUID).to_string())
        .unwrap_or_else(|| panic!("the touch_sit after dump has no solo part"));
    start_text_script(
        &frame,
        Uuid::from_u128(TEXT_SOLO_UUID),
        TEXT_ITEM_SOLO,
        section.script,
    );

    let drained = feed.drain_properties(10_000);
    assert_eq!(
        drained.objects.len(),
        1,
        "the five label writes leave one merged properties reply"
    );
    let mut reader = ferroan_protocol::Reader::new(&drained.objects[0]);
    let block = ferroan_protocol::msgs::object_properties::ObjectData::decode(&mut reader)
        .expect("an object properties block");
    assert_eq!(block.object_id, Uuid::from_u128(TEXT_SOLO_UUID));
    assert_eq!(
        block.touch_name,
        wire_label(&recorded.touch),
        "the pin's stored touch label"
    );
    assert_eq!(
        block.sit_name,
        wire_label(&recorded.sit),
        "the pin's stored sit label"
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
        vec![Uuid::from_u128(TEXT_SOLO_UUID)],
        "the three touch schedules leave one full update for the addressed part"
    );
}

fn text_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn text_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
