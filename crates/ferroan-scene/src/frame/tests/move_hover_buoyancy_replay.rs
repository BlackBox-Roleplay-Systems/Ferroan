// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q466a's (P4.G8.3a) drive recording against the pin:
//! `fixtures/script-oracle/move-hover-buoyancy.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin at
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, replayed here on the Ferroan
//! frame through the region-start path — the entry the production region start
//! runs and the entry the bridge's part owner serves (D39: the frame owns the
//! scene state, and the script thread blocks for the answer while this frame
//! thread answers its own request loop).
//!
//! The row's six calls are `LSLSystemAPI.cs` 2350-2429 at Pin10, into
//! `SceneObjectGroup.MoveToTarget` (3663-3696), `StopMoveToTarget`
//! (3698-3720) and `SetHoverHeight` (3866-3911), and `SceneObjectPart`'s
//! `Buoyancy` property (1730-1758). The recording witnesses the guard, the
//! store and the shape of every write the root's actor takes — not a motion:
//! the pin's harness replaces the physical part's absorbing stub actor with a
//! stand-in over `NullPhysicsActor` (`SceneObjectHoverRepelTests.cs` 26-48's
//! Recorder, widened to the move members and the buoyancy), so neither side of
//! this replay watches an engine move a body. The motion the same handlers
//! drive is `frame/tests/move_hover_buoyancy.rs`'s stepping-worker runs, and
//! the laws under them are replayed bit-exactly at the host level in
//! `crates/ferroan-physics`'s recorded courses.
//!
//! Two sections, one frame each, running **one script text** — the recording's
//! two `script` lines carry the same hash — so the sections' only difference is
//! the part, and every compare below names the section:
//!
//! * `physical` — the part carries the `PrimFlags.Physics` bit and the frame's
//!   worker runs, so every guard passes and the run walks the whole surface:
//!   an arm, a replacement, the two silent fails (tau 0 and a NaN tau, `tau >
//!   0` at 3667 being false for both and an earlier target staying), the
//!   outside target whose X and Y clamp to `[0, size - 0.01]` while Z passes
//!   untouched (2354-2358), an inside target kept as it came, a stop and a
//!   re-arm, the hover's Ground and GroundAndWater forms, `llGroundRepel`'s
//!   repel flag, a plain hover clearing the repel a previous call set, the
//!   zero-height clear that leaves the remember, and the buoyancy finite,
//!   out-of-range finite and NaN. Its 46 `write` lines are the recorder's own
//!   vocabulary — the sixteen move writes, the twenty-seven hover writes and
//!   the three buoyancy writes — and its three `state` lines read the group's
//!   remembered fields back by reflection.
//! * `nonphys` — the part carries the `Phantom` bit, the framework's own
//!   actor-null path (`SceneObjectPart.cs` 2356's condition refusing a phantom
//!   that is not physical, the else nulling the actor at 2365). The three guard
//!   families answer differently and the recording says all three: the hover
//!   trio's LSL guard (2408, 2417, 2424) returns and nothing is remembered,
//!   the move pair passes its own guard but the group's `pa is not null`
//!   (3680, 3713) swallows the remember, and `llSetBuoyancy` still stores —
//!   the property's `m_buoyancy` store (1756) runs whatever the actor holds.
//!   So this section holds no write lines, its move and hover state lines are
//!   the pin's field defaults, and its buoyancy state line is the NaN the last
//!   call stored.
//!
//! The replay drives each section the way the pin's harness drives its run. The
//! region start runs the entry — all eighteen calls and their markers in one
//! drive, `START_SAYS` being 128 — and the start's answer against the
//! recording's leading `said` lines and the sink against that answer, every
//! said line compared byte for byte in both directions, so a guard that
//! answers where the pin refuses, or a call that stops the run short, fails by
//! name. The write log is then compared family by family: the frame's three
//! forwarded records (`TerrainFrame::move_forwarded`, `hover_forwarded` and
//! `buoyancy_forwarded`, the handlers' own observation that the forward ran,
//! refusals included) expand into the recorder's vocabulary — `MoveWrite::Arm`
//! into `PIDTarget`/`PIDTau`/`PIDActive true`, `Disarm` into `PIDActive
//! false`, `HoverWrite::Set` into the five hover writes and `Clear` into
//! `PIDHoverActive false`, a buoyancy pair into its `Buoyancy` line — and the
//! expansion is compared against the recording's own lines in order. The three
//! `state` lines are read back through the stored scene's `move_state`,
//! `hover_state` and `buoyancy`, an absent move or hover entry reading as the
//! pin's field defaults, and the session's queue is read empty beside the
//! recording's `queue 0`.
//!
//! Every float in the recording is eight lowercase hex digits of its bits, as
//! the rot-first bits run's writer does (`Program.cs` 706-712), and the compare
//! is exact on both sides: the expansion formats the record's floats with
//! `to_bits`, the state compares read `to_bits` against the parsed digits, and
//! the two run-time NaNs — `llSqrt(-1.0)` as a tau and as a buoyancy — are the
//! sign-set NaN the hardware sqrt answers, `0xffc00000` on x86-64
//! (`ExprBits.cs` 33-35), a float `==` never holding for. The recording's
//! second line names the platform it was taken on and this replay asserts it,
//! the `expr-bits.txt` precedent (`crates/ferroan-scripting/tests/expr_math.rs`
//! 297-300): the tool guards the file on a host whose answer differs, and a
//! replay elsewhere fails here by name rather than comparing bits that cannot
//! match.
//!
//! The family census is the recording's own shape: nine families over 98 lines,
//! `pin` 1, `platform` 1, `section` 2, `engine` 2, `script` 2, `said` 36,
//! `write` 46, `state` 6 and `queue` 2, and each section's eighteen says are
//! the markers `m1 m2 m3 m4 m5 m6 s1 m7 h1 h2 g1 h3 s2 g2 h4 b1 b2 b3` in the
//! script's own call order — a dropped, reordered or duplicated call fails the
//! census before a single compare runs. What the recording does not hold is
//! carried beside it: the attachment branches of the six calls (the wearer's
//! presence needs the avatar stack, P3.26/Q174), the `IsDeleted` guard on
//! `llSetBuoyancy` (2402) and the child-to-root buoyancy route
//! (`SceneObjectPart.cs` 1738-1746) are `frame/tests/move_hover_buoyancy.rs`'s
//! runs, and the seams' own refusals and folds are `ferroan-physics`'s host
//! tests.
//!
//! `move-hover-buoyancy.lsl` is the one script the recording is of; the
//! recording's two `script` lines tie both sections to it by hash, and
//! `move-hover-buoyancy.sha256` covers the recording itself.

use super::*;
use ferroan_scripting::RegionNote;
use std::sync::mpsc;

/// The pin the recording is of (`REFERENCES.md`, `OpenSim-Tranquillity`), the
/// engine it names, the platform its bits were taken on, and the two waits: the
/// longest a drive may take, and the quiet that ends a batch of says.
const MH_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const MH_ENGINE: &str = "InWorldz.Phlox";
const MH_PLATFORM: &str = "linux-x86_64";
const MH_WAIT: Duration = Duration::from_secs(90);
const MH_SETTLE: Duration = Duration::from_millis(500);

/// The frozen clock reading the pump drives at. The row's script never reads the
/// clock; the freeze only makes the drain deterministic, as the targets replay's
/// does.
const MH_BASE_MS: u64 = 4096;

/// The replay's part and item ids, drawn from the row's number and in no line of
/// the recording.
const MH_ROOT_UUID: u128 = 0x466A_0001;
const MH_ITEM: u128 = 0x466A_0011;

/// Where the part starts and its rotation (`MoveHoverBuoyancy.cs`'s
/// `MoveHoverBuoyancyAt`): round and binary-exact, so every target and tau the
/// script sends is an exact float on both engines and the clamp's `255.99` is
/// the value it is and not an ulp away.
const MH_AT: [f32; 3] = [100.0, 100.0, 20.0];
const MH_ROT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The one script both sections run, the recording's `Inputs`.
const MH_SCRIPT: &str =
    include_str!("../../../../../fixtures/script-oracle/move-hover-buoyancy.lsl");

/// The eighteen markers the script says, in its own call order: the seven moves
/// (`m3` and `m4` the two silent fails, `s1` the stop), the six hovers and their
/// stop (`s2`), the two repels and the three buoyancies.
const MH_MARKERS: [&str; 18] = [
    "m1", "m2", "m3", "m4", "m5", "m6", "s1", "m7", "h1", "h2", "g1", "h3", "s2", "g2", "h4", "b1",
    "b2", "b3",
];

/// The nine line families the recording is allowed to hold, and the count each
/// carries over both sections: one pin and one platform line, two sections each
/// with an engine line and a script line, 36 says (18 per section), the 46
/// writes the physical section's recorder logged, the 6 state lines (three per
/// section) and 2 queue lines — 98 lines in all. A family the parse does not
/// know fails at the parse; a family renamed or dropped fails the census; a line
/// added to any family fails its count.
const MH_FAMILIES: [(&str, usize); 9] = [
    ("pin", 1),
    ("platform", 1),
    ("section", 2),
    ("engine", 2),
    ("script", 2),
    ("said", 36),
    ("write", 46),
    ("state", 6),
    ("queue", 2),
];

/// The physical section's write log: the sixteen move writes, the twenty-seven
/// hover writes and the three buoyancy writes, in the script's call order. The
/// nonphys section holds none — its part has no actor and its recorder is null.
const MH_WRITES: [(&str, usize); 2] = [("physical", 46), ("nonphys", 0)];

/// One section's `state move` line: the pin's `m_scriptMoveActive`,
/// `m_scriptMoveTarget` and `m_scriptMoveTau` as bits.
#[derive(Clone, Copy, Debug, Default)]
struct MoveRead {
    active: bool,
    target: [u32; 3],
    tau: u32,
}

/// One section's `state hover` line: the pin's five `m_scriptHover*` fields,
/// the height and the tau as bits and the type as its integer.
#[derive(Clone, Copy, Debug, Default)]
struct HoverRead {
    active: bool,
    height: u32,
    hover_type: u8,
    tau: u32,
    repel: bool,
}

/// One recorded section: its name, what it said, the writes its recorder logged,
/// the three state lines it ends in, and the queue count it left.
struct Section {
    name: String,
    says: Vec<Vec<u8>>,
    writes: Vec<String>,
    move_read: MoveRead,
    hover_read: HoverRead,
    buoy_read: u32,
    queue: usize,
}

/// The half-open section the parser fills, so the close-off takes one argument
/// and not nine.
#[derive(Default)]
struct Open {
    name: String,
    says: Vec<Vec<u8>>,
    writes: Vec<String>,
    move_read: MoveRead,
    hover_read: HoverRead,
    buoy_read: Option<u32>,
    queue: Option<usize>,
    engine_seen: bool,
    script_seen: bool,
}

/// The recording, parsed strictly and tied to the row.
fn mh_recording() -> Vec<Section> {
    let text = include_str!("../../../../../fixtures/script-oracle/move-hover-buoyancy.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/move-hover-buoyancy.sha256");
    assert_eq!(
        mh_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut families: Vec<(&str, usize)> = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut open = Open::default();
    let mut platform_seen = false;

    for line in text.lines() {
        let mut words = line.split(' ');
        let family = words
            .next()
            .unwrap_or_else(|| panic!("a blank line in move-hover-buoyancy.txt"));
        assert!(
            MH_FAMILIES.iter().any(|(name, _)| *name == family),
            "unknown line {family:?} in move-hover-buoyancy.txt"
        );
        match families.iter_mut().find(|(name, _)| *name == family) {
            Some(slot) => slot.1 += 1,
            None => families.push((family, 1)),
        }
        match family {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(MH_PIN),
                    "move-hover-buoyancy.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "platform" => {
                platform_seen = true;
                assert_eq!(
                    words.next(),
                    Some(MH_PLATFORM),
                    "the bits recording is not of this platform"
                );
                assert!(words.next().is_none(), "a platform line has extra words");
            }
            "section" => {
                if !open.name.is_empty() {
                    finish(&mut sections, &mut open);
                }
                open = Open {
                    name: words.next().expect("a section line has no name").to_owned(),
                    ..Open::default()
                };
                assert!(words.next().is_none(), "a section line has extra words");
            }
            "engine" => {
                assert!(
                    !open.name.is_empty(),
                    "an engine line before any section in move-hover-buoyancy.txt"
                );
                assert_eq!(
                    words.next(),
                    Some(MH_ENGINE),
                    "move-hover-buoyancy.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
                open.engine_seen = true;
            }
            "script" => {
                assert!(
                    !open.name.is_empty(),
                    "a script line before any section in move-hover-buoyancy.txt"
                );
                let hash = words.next().expect("a script line has no hash");
                assert_eq!(
                    hash,
                    mh_sha256(MH_SCRIPT.as_bytes()),
                    "the {} section is not the recording of the shared script",
                    open.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
                open.script_seen = true;
            }
            "said" => {
                let channel = mh_int(&mut words, "said", "channel");
                let bytes = mh_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                open.says.push(bytes);
            }
            "write" => {
                let payload: Vec<&str> = words.collect();
                assert!(
                    !payload.is_empty(),
                    "a write line in the {} section has no payload",
                    open.name
                );
                open.writes.push(payload.join(" "));
            }
            "state" => {
                let key = words
                    .next()
                    .unwrap_or_else(|| panic!("a state line has no key"));
                match key {
                    "move" => {
                        open.move_read = MoveRead {
                            active: mh_word(&mut words, "state move", "active"),
                            target: [
                                mh_bits(&mut words, "state move target X"),
                                mh_bits(&mut words, "state move target Y"),
                                mh_bits(&mut words, "state move target Z"),
                            ],
                            tau: mh_bits(&mut words, "state move tau"),
                        };
                        assert!(words.next().is_none(), "a state move line has extra words");
                    }
                    "hover" => {
                        let active = mh_word(&mut words, "state hover", "active");
                        let height = mh_bits(&mut words, "state hover height");
                        let type_word = words
                            .next()
                            .unwrap_or_else(|| panic!("a state hover line has no type"));
                        let hover_type = type_word.parse::<u8>().unwrap_or_else(|error| {
                            panic!("a state hover type is not a number: {type_word}: {error}")
                        });
                        assert!(
                            hover_type <= 1,
                            "the recording holds hover type {hover_type}, outside the pin's two"
                        );
                        let tau = mh_bits(&mut words, "state hover tau");
                        let repel = mh_word(&mut words, "state hover", "repel");
                        assert!(words.next().is_none(), "a state hover line has extra words");
                        open.hover_read = HoverRead {
                            active,
                            height,
                            hover_type,
                            tau,
                            repel,
                        };
                    }
                    "buoyancy" => {
                        open.buoy_read = Some(mh_bits(&mut words, "state buoyancy"));
                        assert!(
                            words.next().is_none(),
                            "a state buoyancy line has extra words"
                        );
                    }
                    other => panic!("unknown state {other} in move-hover-buoyancy.txt"),
                }
            }
            "queue" => {
                let count = mh_int(&mut words, "queue", "count");
                assert!(words.next().is_none(), "a queue line has extra words");
                open.queue = Some(usize::try_from(count).expect("the queue count is not negative"));
            }
            other => unreachable!("the census above admitted {other}"),
        }
    }
    assert!(
        !open.name.is_empty(),
        "move-hover-buoyancy.txt holds no sections"
    );
    finish(&mut sections, &mut open);
    assert!(
        platform_seen,
        "move-hover-buoyancy.txt holds no platform line for its bits"
    );

    // The family census, both directions.
    for (name, count) in &MH_FAMILIES {
        let seen = families
            .iter()
            .find(|(family, _)| family == name)
            .unwrap_or_else(|| panic!("move-hover-buoyancy.txt holds no {name} line"));
        assert_eq!(
            seen.1, *count,
            "the {name} family carries {} lines, the replay expects {count}",
            seen.1
        );
    }
    assert_eq!(
        families.len(),
        MH_FAMILIES.len(),
        "move-hover-buoyancy.txt holds a family the replay does not count: {families:?}"
    );

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["physical", "nonphys"],
        "the recording's sections are not the two the oracle runs"
    );
    for section in &sections {
        // An absent queue line reads as a count that fails this check.
        assert_eq!(
            section.queue, 0,
            "the {} section left events queued",
            section.name
        );
        // The eighteen markers, in the script's own call order.
        let markers: Vec<String> = section
            .says
            .iter()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .collect();
        assert_eq!(
            markers,
            MH_MARKERS
                .iter()
                .map(|marker| (*marker).to_owned())
                .collect::<Vec<String>>(),
            "the {} section's says are not the script's own markers in order",
            section.name
        );
        let want_writes = MH_WRITES
            .iter()
            .find(|(name, _)| *name == section.name)
            .unwrap_or_else(|| panic!("the replay has no {} section", section.name))
            .1;
        assert_eq!(
            section.writes.len(),
            want_writes,
            "the {} section's write log carries {} lines, the replay expects {want_writes}",
            section.name,
            section.writes.len()
        );
    }
    sections
}

/// Close one section off, with the failure that names what the recording owes.
fn finish(sections: &mut Vec<Section>, open: &mut Open) {
    let name = std::mem::take(&mut open.name);
    assert!(
        open.engine_seen,
        "the {name} section records no engine line"
    );
    assert!(
        open.script_seen,
        "the {name} section records no script line"
    );
    let buoy_read = open
        .buoy_read
        .take()
        .unwrap_or_else(|| panic!("the {name} section records no state buoyancy line"));
    sections.push(Section {
        name: name.clone(),
        says: std::mem::take(&mut open.says),
        writes: std::mem::take(&mut open.writes),
        move_read: open.move_read,
        hover_read: open.hover_read,
        buoy_read,
        queue: open.queue.take().unwrap_or(usize::MAX),
    });
    open.move_read = MoveRead::default();
    open.hover_read = HoverRead::default();
}

fn mh_int<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str, field: &str) -> i32 {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no {field}"));
    word.parse()
        .unwrap_or_else(|error| panic!("a {what} {field} is not a number: {word}: {error}"))
}

/// One of the recording's two boolean words, `true` or `false`.
fn mh_word<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str, field: &str) -> bool {
    match words.next() {
        Some("true") => true,
        Some("false") => false,
        Some(other) => panic!("a {what} {field} is not a boolean word: {other}"),
        None => panic!("a {what} line has no {field}"),
    }
}

/// One of the recording's floats, eight lowercase hex digits of its bits.
fn mh_bits<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> u32 {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("a {what} value is missing"));
    assert_eq!(
        word.len(),
        8,
        "a {what} value is not eight hex digits: {word}"
    );
    u32::from_str_radix(word, 16)
        .unwrap_or_else(|error| panic!("a {what} value is not hex: {word}: {error}"))
}

fn mh_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is a byte"))
        .collect()
}

fn mh_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame and its run ─────────────────────────────────────────────────────

/// One stored part at the section's start pose: the root, and the running LSL
/// item the region start rezzes. `mh_frame` sets the flags.
fn mh_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(MH_ROOT_UUID);
    part.group_position = MH_AT;
    part.rotation = MH_ROT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(MH_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The region ini both sections run under: the startup line that builds the
/// frame's worker (`default_jolt_config`, the stock ini `vehicle_replay.rs`'s
/// frame runs on). The worker is the guard's first half; its second half is the
/// actor the region placed, and the section's flag word answers that — the
/// nonphys section's `Phantom` bit is the word that leaves its part without one
/// (`SceneObjectPart.cs` 2350-2366), so the guard refuses the forward the way
/// the pin's null actor does. A part carrying neither bit holds an actor and
/// the six calls drive it, which is the case this recording does not carry
/// (`MoveHoverBuoyancy.cs` 65-70 and 342 flag its non-physical section
/// `Phantom`); the frame tests carry it instead.
const MH_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// A frame holding the section's part, on the stock ini, with the part flagged
/// `Physics` or `Phantom` as the section names.
fn mh_frame(physical: bool) -> TerrainFrame {
    let mut part = mh_part();
    part.flags = if physical {
        crate::prim_flags::PHYSICS
    } else {
        crate::prim_flags::PHANTOM
    };
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(MH_INI).unwrap(),
    )
    .expect("the frame starts")
}

/// The root's local id — the id every forwarded record and every state read in
/// this row addresses. The recording carries no ids of its own, so unlike the
/// targets replay nothing is seeded.
fn mh_root(frame: &TerrainFrame) -> u32 {
    frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(MH_ROOT_UUID))
        .expect("the stored scene holds no root for the uuid")
}

/// The region start of the shared script into the part: the answer's says and
/// the sink's notes, in the shape the targets and vehicle replays' starts run.
fn start_script(frame: &TerrainFrame) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(MH_ITEM),
        part_id: Uuid::from_u128(MH_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, MH_SCRIPT.as_bytes(), true, sink, shipped_layout())
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            // The whole entry runs in one drive — eighteen calls and their
            // markers, no sleep and no event — so both completion readouts are
            // the run's own yes.
            assert_eq!(
                (ran_state_entry, finished),
                (true, true),
                "the region start's completion readouts are not what the run asked for"
            );
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and assert the session is held, as the
/// targets replay's does. The row's script posts no event, so the pump only
/// witnesses that the run ended held and the drain deterministic.
fn pump(thread: &ScriptThread, item: Uuid) {
    let report = thread
        .set_region_clock(Some(MH_BASE_MS))
        .expect("the clock is frozen");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(item)
            .expect("the session reads")
            .is_some(),
        "the session is not held at the pump"
    );
}

/// The frame's script thread, after the start.
fn mh_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame answers")
        .expect("the frame's worker started no script thread")
}

/// Everything the sink carried, in order, as the said bytes: the batch the start
/// raised and then every later drive's. The notes are read to the quiet, so a
/// run that said nothing more has finished, and every note is checked — an
/// event-trace note passes over, and a fault or a kill fails the run by name
/// rather than showing up as a missing say.
fn drain_says(rx: &mpsc::Receiver<RegionNote>, what: &str) -> Vec<Vec<u8>> {
    let mut says = Vec::new();
    let mut wait = MH_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        wait = MH_SETTLE;
        match note {
            RegionNote::Says(batch) => {
                for say in batch {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} run said on channel {}",
                        say.channel
                    );
                    says.push(say.message);
                }
            }
            RegionNote::Ran(_) => {}
            RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
            RegionNote::Killed { message, .. } => panic!("the {what} run was killed: {message}"),
        }
    }
    says
}

// ── The compare ───────────────────────────────────────────────────────────────

/// One float as the recorder writes it: eight lowercase hex digits of its bits.
fn mh_bits_text(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

/// The frame's move records expanded into the recorder's vocabulary, one line
/// per PID write the pin's group made: `Arm`'s three and `Disarm`'s one.
fn expand_moves(records: &[(u32, MoveWrite)], root: u32, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (id, write) in records {
        assert_eq!(
            *id, root,
            "the {name} section's move record names another root"
        );
        match write {
            MoveWrite::Arm { target, tau } => {
                out.push(format!(
                    "PIDTarget {} {} {}",
                    mh_bits_text(target[0]),
                    mh_bits_text(target[1]),
                    mh_bits_text(target[2])
                ));
                out.push(format!("PIDTau {}", mh_bits_text(*tau)));
                out.push("PIDActive true".to_owned());
            }
            MoveWrite::Disarm => out.push("PIDActive false".to_owned()),
        }
    }
    out
}

/// The frame's hover records expanded: `Set`'s five writes in the order the
/// group makes them (height, type, tau, repel, then active) and `Clear`'s one.
fn expand_hovers(records: &[(u32, HoverWrite)], root: u32, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (id, write) in records {
        assert_eq!(
            *id, root,
            "the {name} section's hover record names another root"
        );
        match write {
            HoverWrite::Set {
                height,
                hover_type,
                tau,
                repel,
            } => {
                out.push(format!("PIDHoverHeight {}", mh_bits_text(*height)));
                out.push(format!("PIDHoverType {hover_type}"));
                out.push(format!("PIDHoverTau {}", mh_bits_text(*tau)));
                out.push(format!("PIDHoverRepel {repel}"));
                out.push("PIDHoverActive true".to_owned());
            }
            HoverWrite::Clear => out.push("PIDHoverActive false".to_owned()),
        }
    }
    out
}

/// The frame's buoyancy records expanded: one `Buoyancy` line per pair, the
/// value as bits — the record carries refusals, as the handler pushed every pair
/// it sent and the pin's recorder logged every write the property took.
fn expand_buoy(records: &[(u32, f32)], root: u32, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (id, value) in records {
        assert_eq!(
            *id, root,
            "the {name} section's buoyancy record names another root"
        );
        out.push(format!("Buoyancy {}", mh_bits_text(*value)));
    }
    out
}

/// The recording's write log sorted into the three families by the member each
/// line names, in the log's own order.
fn classify(writes: &[String], name: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut moves, mut hovers, mut buoy) = (Vec::new(), Vec::new(), Vec::new());
    for write in writes {
        let member = write
            .split(' ')
            .next()
            .unwrap_or_else(|| panic!("the {name} section holds a blank write line"));
        match member {
            "PIDTarget" | "PIDTau" | "PIDActive" => moves.push(write.clone()),
            "PIDHoverHeight" | "PIDHoverType" | "PIDHoverTau" | "PIDHoverRepel"
            | "PIDHoverActive" => hovers.push(write.clone()),
            "Buoyancy" => buoy.push(write.clone()),
            other => panic!(
                "the {} section's write log holds an unknown member {other:?}",
                name
            ),
        }
    }
    (moves, hovers, buoy)
}

/// The replay of one section: the frame, the start, the says in both directions,
/// the write log against the three forwarded records, the three state lines
/// against the stored scene, and the queue. Every compare names the section.
fn replay_section(name: &str) {
    let sections = mh_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let frame = mh_frame(name == "physical");
    let root = mh_root(&frame);
    let (says, rx) = start_script(&frame);
    let thread = mh_thread(&frame);
    let item = Uuid::from_u128(MH_ITEM);

    // The entry: the start's own answer against the recording's says, and the
    // sink's batch against that answer — the answer is the sink's prefix
    // (`region_start.rs` 152-157's contract) and with one drive the two are the
    // whole of the run.
    assert_eq!(
        says.len(),
        section.says.len(),
        "the {name} section started with {} says, the recording holds {}",
        says.len(),
        section.says.len()
    );
    for (want, say) in section.says.iter().zip(&says) {
        assert_eq!(
            &say.message,
            want,
            "the {name} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    let initial = drain_says(&rx, name);
    assert_eq!(
        initial.len(),
        says.len(),
        "the {name} section's sink carried {} says, the start's answer {} of them",
        initial.len(),
        says.len()
    );
    for (a, b) in initial.iter().zip(&says) {
        assert_eq!(
            a, &b.message,
            "the {name} section's sink and answer disagree"
        );
    }
    for (a, b) in initial.iter().zip(&section.says) {
        assert_eq!(
            a,
            b,
            "the {name} section: the sink says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(a),
            String::from_utf8_lossy(b)
        );
    }

    pump(&thread, item);

    // The write log: the frame's three records expanded against the recording's,
    // family by family and in order. The nonphys section's records and the
    // recording's log are both empty, and the empty compare is the witness that
    // the guards refused every forward.
    let moves = frame.move_forwarded().unwrap().blocking_wait().unwrap();
    let hovers = frame.hover_forwarded().unwrap().blocking_wait().unwrap();
    let buoyancies = frame.buoyancy_forwarded().unwrap().blocking_wait().unwrap();
    let (rec_moves, rec_hovers, rec_buoy) = classify(&section.writes, name);
    assert_eq!(
        expand_moves(&moves, root, name),
        rec_moves,
        "the {name} section's move writes"
    );
    assert_eq!(
        expand_hovers(&hovers, root, name),
        rec_hovers,
        "the {name} section's hover writes"
    );
    assert_eq!(
        expand_buoy(&buoyancies, root, name),
        rec_buoy,
        "the {name} section's buoyancy writes"
    );

    // The state read-back: the group's remembered fields and the root's stored
    // buoyancy, an absent move or hover entry reading as the pin's field
    // defaults — the nonphys section's two defaults lines.
    let want = &section.move_read;
    match frame.objects.move_state(root) {
        Some(state) => {
            assert_eq!(
                state.active, want.active,
                "the {name} section's stored move active flag"
            );
            assert_eq!(
                [
                    state.target[0].to_bits(),
                    state.target[1].to_bits(),
                    state.target[2].to_bits()
                ],
                want.target,
                "the {name} section's stored move target"
            );
            assert_eq!(
                state.tau.to_bits(),
                want.tau,
                "the {name} section's stored move tau"
            );
        }
        None => assert!(
            !want.active && want.target == [0; 3] && want.tau == 0,
            "the {name} section holds a move ask the frame's store lost: {want:?}"
        ),
    }
    let want = &section.hover_read;
    match frame.objects.hover_state(root) {
        Some(state) => {
            assert_eq!(
                state.active, want.active,
                "the {name} section's stored hover active flag"
            );
            assert_eq!(
                state.height.to_bits(),
                want.height,
                "the {name} section's stored hover height"
            );
            assert_eq!(
                state.hover_type, want.hover_type,
                "the {name} section's stored hover type"
            );
            assert_eq!(
                state.tau.to_bits(),
                want.tau,
                "the {name} section's stored hover tau"
            );
            assert_eq!(
                state.repel, want.repel,
                "the {name} section's stored hover repel flag"
            );
        }
        None => assert!(
            !want.active
                && want.height == 0
                && want.hover_type == 0
                && want.tau == 0
                && !want.repel,
            "the {name} section holds a hover ask the frame's store lost: {want:?}"
        ),
    }
    // The buoyancy stores whatever the actor holds, the pin's `m_buoyancy`
    // included, so both sections' line is the last call's value and the NaN
    // bits compare as bits.
    assert_eq!(
        frame.objects.buoyancy(root).to_bits(),
        section.buoy_read,
        "the {name} section's stored buoyancy"
    );

    // The queue the recording left empty, read off the held session.
    let queue = thread
        .session_state(item)
        .expect("the session reads")
        .expect("the session is held")
        .queue;
    assert!(
        queue.is_empty(),
        "the {name} section left {} events queued",
        queue.len()
    );
}

#[test]
fn the_physical_section_matches_the_phlox_recording() {
    replay_section("physical");
}

#[test]
fn the_nonphys_section_matches_the_phlox_recording() {
    replay_section("nonphys");
}
