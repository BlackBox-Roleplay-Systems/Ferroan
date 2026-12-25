// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q461's sun, moon and day seam replayed: `fixtures/script-oracle/
//! sun-moon-day.txt`, written by `tools/script-oracle` from the pin's own
//! `EnvironmentModule` registered on a harness scene (`Sets/EnvironmentModule.cs`
//! at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, the class at 48,
//! `Initialise` 76-92 and `AddRegion` 108-116), matched here against
//! [`EnvironmentModule`]'s getters — the ones the row's fifteen LSL bodies call,
//! which are the twelve of the `// ── Tier 1: EEP / Environment` banner at
//! `LSLSystemAPI.cs` 19666-19756 plus `llGetSunDirection` at 10157-10168.
//!
//! **What the recording carries.** Six of its eight sections are clock
//! independent and are compared bit for bit: the rig's two day cycles beside the
//! pin's own field initialisers and beside the pin's `Altitudes` thresholds; the
//! two day words through both overloads the module carries (`GetRegionDayLength`
//! 1063-1072 and `GetDayLength(env)` 1027-1035); the four direction and rotation
//! getters over both environments at three altitudes; and the zero day length's
//! fraction.
//!
//! The directions answer `Vector3.Zero` and `Quaternion.Identity` at every
//! altitude and over both environments, and that is the pin's answer and not the
//! rig's poverty. `FindTrack` (573-593) walks `Cycle.skyTrack0` and
//! `Cycle.skyTracks`; `Cycle` is a **private** field (`ViewerEnvironment.cs` 78)
//! so the rig cannot install a track; `skyTrack0` is an empty list and
//! `skyTracks` is an array of three nulls (`ViewerDaycycle.cs` 56-60); and
//! `getPositions_sundir` (700-720) assigns `Vector3.Zero` at 702 and returns
//! false at 704-706 — **before it reads `dayfrac` at 708** — while
//! `getPositions_sunrot` (722-741) assigns `Quaternion.Identity` at 724.
//! `GetSunDir(env, altitude)` (1038-1042) discards that false and returns the `out`
//! parameter. So the file fixes the bits the port's `.unwrap_or` answers, and this
//! replay checks them at three instants over each recorded day cycle: the three
//! times of day the row's brief asks for.
//!
//! **The three times of day are the replay's and not the recording's**, and the
//! reason is worth stating because it is the row's brief's own requirement met
//! somewhere other than where it asked. The pin's clock has no seam:
//! `GetDayFractionTime` (1013-1018) reads `Util.UnixTimeSinceEpochSecs`
//! (`Util.cs` 1136-1140, `DateTime.UtcNow`) inside the method, the engine clock's
//! `Clock.SetSourceForTesting` is not that clock, and the LSL layer's two
//! time-of-day names read `DateTime.UtcNow.TimeOfDay` too (1915-1919). An instant
//! derived from `now` would therefore move the fixture on every run and only lines
//! *beginning* `clock ` are masked, so a recording cannot hold three times of day.
//! The two sections that do depend on the instant carry the pin's own instants
//! beside their answers (`clock t <before> <after> answer <value>`) and
//! `RecordingSet.ClockRecorded` masks them on both sides; this replay recomputes
//! the fraction at both recorded instants and requires the recorded answer inside
//! that window, with the vacuity guard Q803's replay established — half a day of
//! offset moved on, the answer is a different number, so the window admits nothing
//! arbitrary — and then takes three named times of day over each recorded day
//! cycle: the bottom of the day, its middle and one second before it ends.
//!
//! **No clock is frozen here, and none can be.** `get_day_fraction_time` takes
//! `now` as an argument, because the pin reads `Util.UnixTimeSinceEpochSecs`
//! inside the method and has no seam, so the instant is the caller's and not the
//! process's. The `TerrainFrame::set_wallclock_override` freeze is a different
//! file and a different question: `src/frame/tests/sun_moon_day_replay.rs` fixes
//! the instant for the fifteen LSL handlers. The wrap is asserted on its own and
//! is not counted among the three — either side of `length - day_offset
//! .rem_euclid(length)` the fraction falls from above 0.99 to below 0.01 —
//! because the parcel's middle lands exactly on its wrap point (43200 = 86400 -
//! 43200) and the region's does not (5400 against a middle of 3600).
//!
//! **The six position forms are measured out of reach, not assumed.**
//! `m_landChannel` is declared at 58 and assigned only at 144 inside
//! `RegionLoaded`, which disables the module outright unless the scene carries an
//! `IEstateModule`, an `IEventQueue`, an asset service and a land channel
//! (118-152), and the harness scene carries the last two (`SceneHelpers.cs` 203
//! installs a `TestLandChannel`) and neither of the first two — no file in
//! `Tests/OpenSim.Tests.Common` registers an `IEstateModule`. `GetEnvironment(pos)`
//! (987-994) dereferences `m_landChannel.GetLandObject` at 989 with no null check,
//! so the six forms would answer a null dereference. The C# set probes
//! `GetDayLength(pos)` and records what it answers, and **requires** the answer, so
//! a pin that hands the module a land channel fails the run and the set is
//! re-measured rather than left stale; `the_rig_carries_two_day_cycles…` re-asserts
//! the recorded answer here. The parcel's environment is therefore handed to the
//! module the way Q803 hands it to `GetDayFractionTime` — as an explicit object —
//! and the region-versus-parcel split this replay checks is the split between those
//! two objects, not between two rows of a land channel.
//!
//! **The region route through the port is not replayed**, and that is the same
//! scope Q803's replay sets rather than a gap this file hides:
//! `get_region_day_length` reads the module's stored row, which only
//! `store_on_region` fills and that needs a store. The C# run requires the region
//! words instead — `Require(iface.GetRegionDayLength() == <the rig's word>)` and
//! `ReferenceEquals(iface.GetRegionEnvironment(), region)` — and what this replay
//! adds is that the numbers in the file are the rig's and not the pin's field
//! initialisers, so a module answering from a default reads numbers no other line
//! carries. The region direction lines below are therefore read against the day
//! cycle the rig put on the scene, rebuilt here, and not against a stored row.
//! That the frame reads the region's own module rather than a copy is
//! `crates/ferroan-region/tests/environment_door.rs`'s business.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scene::{EnvironmentModule, ViewerEnvironment};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SUN_MOON_DAY_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The region the module is built for. The recording carries no region id — the
/// pin's `AddRegion` reads it off the scene (115) and no line answers with it — so
/// the replay's own is as good as any, and it carries the item's number the way
/// Q803's carries its own.
const REGION: Uuid = Uuid::from_u128(0x0461_0000_0000_0000_0000_0000_0000_0000);

/// `ViewerEnvironment.cs` 79-80's field initialisers, which none of the rig's day
/// cycles may be.
const PIN_DAY_LENGTH: i32 = 14400;
const PIN_DAY_OFFSET: i32 = 57600;

/// The window the C# set requires its own two clock reads to fall inside.
const CLOCK_WINDOW_CAP: f64 = 1.0;

/// One direction or rotation reading: the section and the name say which getter
/// and which environment, the altitude is the one it was read at and the values are
/// the bits the pin answered — three for a direction, four for a rotation.
#[derive(Clone, Debug)]
struct Direction {
    section: String,
    name: String,
    altitude: f32,
    values: Vec<f32>,
}

/// One `clock t <before> <after> answer <value>` line.
#[derive(Clone, Copy, Debug)]
struct ClockCase {
    section: &'static str,
    before: f64,
    after: f64,
    answer: f32,
}

/// The recording, parsed. The parse fails loudly on any line it does not know, so a
/// recording that grows a fact this replay ignores fails here rather than passing
/// quietly.
#[derive(Default)]
struct Recording {
    module_name: String,
    region_day_length: i32,
    region_day_offset: i32,
    parcel_day_length: i32,
    parcel_day_offset: i32,
    zero_day_length: i32,
    zero_day_offset: i32,
    altitudes: Vec<f32>,
    pin_altitudes: Vec<f32>,
    region_environment_is_the_scene_object: bool,
    position_forms: String,
    region_day_length_interface: i32,
    region_day_offset_interface: i32,
    region_day_length_field: i32,
    region_day_offset_field: i32,
    parcel_day_length_field: i32,
    parcel_day_offset_field: i32,
    directions: Vec<Direction>,
    zero_day_length_fraction: f32,
    clock: Vec<ClockCase>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn recording() -> Recording {
    let text = include_str!("../../../fixtures/script-oracle/sun-moon-day.txt");
    let digest = include_str!("../../../fixtures/script-oracle/sun-moon-day.sha256");
    assert_eq!(
        hex(&Sha256::digest(text.as_bytes())),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut out = Recording::default();
    let mut section = String::new();
    let mut pin_seen = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert!(section.is_empty(), "a pin line inside a section");
                assert!(!pin_seen, "two pin lines");
                assert_eq!(words.next(), Some(SUN_MOON_DAY_PIN), "the pin moved");
                assert!(
                    words.next().is_none(),
                    "a pin line carries more than the revision: {line}"
                );
                pin_seen = true;
            }
            Some("section") => {
                section = words
                    .next()
                    .unwrap_or_else(|| panic!("a section has no name"))
                    .to_owned();
                assert!(!section.is_empty(), "an empty section name: {line}");
                assert!(
                    words.next().is_none(),
                    "a section name carries more than a word: {line}"
                );
            }
            Some(field) => {
                assert!(
                    !section.is_empty(),
                    "the line {field} is above every section"
                );
                match (section.as_str(), field) {
                    (_, "clock") => out.clock.push(clock_case(&section, line)),
                    ("rig", "module-name") => out.module_name = value(line, field).to_owned(),
                    ("rig", "region-day-length") => out.region_day_length = number(line, field),
                    ("rig", "region-day-offset") => out.region_day_offset = number(line, field),
                    ("rig", "parcel-day-length") => out.parcel_day_length = number(line, field),
                    ("rig", "parcel-day-offset") => out.parcel_day_offset = number(line, field),
                    ("rig", "zero-day-length") => out.zero_day_length = number(line, field),
                    ("rig", "zero-day-offset") => out.zero_day_offset = number(line, field),
                    ("rig", "altitudes") => out.altitudes = floats(line, field),
                    ("rig", "pin-altitudes") => out.pin_altitudes = floats(line, field),
                    ("rig", "region-environment-is-the-scene-object") => {
                        out.region_environment_is_the_scene_object = flag(line, field);
                    }
                    ("rig", "position-forms-without-a-land-channel") => {
                        out.position_forms = value(line, field).to_owned();
                    }
                    ("region-day-cycle", "region-day-length-interface") => {
                        out.region_day_length_interface = number(line, field);
                    }
                    ("region-day-cycle", "region-day-offset-interface") => {
                        out.region_day_offset_interface = number(line, field);
                    }
                    ("region-day-cycle", "region-day-length-field") => {
                        out.region_day_length_field = number(line, field);
                    }
                    ("region-day-cycle", "region-day-offset-field") => {
                        out.region_day_offset_field = number(line, field);
                    }
                    ("parcel-day-cycle", "parcel-day-length-field") => {
                        out.parcel_day_length_field = number(line, field);
                    }
                    ("parcel-day-cycle", "parcel-day-offset-field") => {
                        out.parcel_day_offset_field = number(line, field);
                    }
                    ("directions-region" | "directions-parcel", _) => {
                        out.directions.push(direction(&section, line));
                    }
                    ("zero-day-length", "zero-day-length-fraction") => {
                        out.zero_day_length_fraction = float(line, field);
                    }
                    _ => panic!("the recording holds a line this replay does not know: {line}"),
                }
            }
            None => panic!("an empty line in the recording"),
        }
    }
    assert!(pin_seen, "the recording carries no pin line");
    out
}

/// The one word a `field value` line carries after its field, and nothing else.
fn value<'a>(line: &'a str, field: &'a str) -> &'a str {
    let mut words = line.split(' ');
    assert_eq!(
        words.next(),
        Some(field),
        "the line does not begin with its field: {line}"
    );
    let value = words
        .next()
        .unwrap_or_else(|| panic!("the {field} line has no value"));
    assert!(
        words.next().is_none(),
        "the {field} line carries more than one word: {line}"
    );
    value
}

fn flag(line: &str, field: &str) -> bool {
    match value(line, field) {
        "true" => true,
        "false" => false,
        other => panic!("the {field} line reads {other:?}, not true or false: {line}"),
    }
}

fn number(line: &str, field: &str) -> i32 {
    value(line, field)
        .parse()
        .unwrap_or_else(|error| panic!("the {field} line does not parse: {error}"))
}

fn float(line: &str, field: &str) -> f32 {
    value(line, field)
        .parse()
        .unwrap_or_else(|error| panic!("the {field} line does not parse: {error}"))
}

/// A line whose value is a space-separated run of round-trip floats. Unlike
/// [`value`], which a one-word field's line must carry exactly one of, this
/// takes every word after the field: `altitudes 500 1500 3500` is three.
fn floats(line: &str, field: &str) -> Vec<f32> {
    let mut words = line.split(' ');
    assert_eq!(
        words.next(),
        Some(field),
        "the line does not begin with its field: {line}"
    );
    let rest: Vec<&str> = words.collect();
    assert!(
        !rest.is_empty(),
        "the {field} line carries no numbers: {line}"
    );
    rest.iter()
        .map(|word| {
            word.parse()
                .unwrap_or_else(|error| panic!("the {field} line does not parse: {error}"))
        })
        .collect()
}

/// One `<name> <altitude> <value>…` line of a directions section.
fn direction(section: &str, line: &str) -> Direction {
    let mut words = line.split(' ');
    let name = words
        .next()
        .unwrap_or_else(|| panic!("a directions line carries no name"));
    assert!(
        matches!(
            name,
            "region-sun-dir"
                | "region-sun-rot"
                | "region-moon-dir"
                | "region-moon-rot"
                | "parcel-sun-dir"
                | "parcel-sun-rot"
                | "parcel-moon-dir"
                | "parcel-moon-rot"
        ),
        "a directions line names {name}, which no getter answers: {line}"
    );
    let altitude = words
        .next()
        .unwrap_or_else(|| panic!("a {name} line carries no altitude"))
        .parse::<f32>()
        .unwrap_or_else(|error| panic!("the altitude does not parse: {error}"));
    let values: Vec<f32> = words
        .map(|word| {
            word.parse()
                .unwrap_or_else(|error| panic!("the {name} line does not parse: {error}"))
        })
        .collect();
    let width = if name.ends_with("-rot") { 4 } else { 3 };
    assert_eq!(
        values.len(),
        width,
        "the {name} line carries {} values, not the {} its getter answers: {line}",
        values.len(),
        width
    );
    Direction {
        section: section.to_owned(),
        name: name.to_owned(),
        altitude,
        values,
    }
}

/// One `clock t <before> <after> answer <value>` line, which is the shape the tool
/// masks and the only shape a clock-bearing section may carry.
fn clock_case(section: &str, line: &str) -> ClockCase {
    let name: &'static str = match section {
        "day-fraction-region" => "day-fraction-region",
        "day-fraction-parcel" => "day-fraction-parcel",
        other => panic!("a clock line in the section {other}, which carries none: {line}"),
    };
    let mut words = line.split(' ');
    assert_eq!(
        words.next(),
        Some("clock"),
        "a clock line does not begin with its tag: {line}"
    );
    assert_eq!(
        words.next(),
        Some("t"),
        "a clock line is not of the shape `clock t …`: {line}"
    );
    let instant = |word: Option<&str>, what: &str| {
        word.unwrap_or_else(|| panic!("a clock line has no instant {what}: {line}"))
            .parse::<f64>()
            .unwrap_or_else(|error| panic!("the instant {what} does not parse: {error}"))
    };
    let before = instant(words.next(), "before the call");
    let after = instant(words.next(), "after the call");
    assert_eq!(
        words.next(),
        Some("answer"),
        "a clock line carries no answer marker: {line}"
    );
    let answer = words
        .next()
        .unwrap_or_else(|| panic!("a clock line has no answer"))
        .parse::<f32>()
        .unwrap_or_else(|error| panic!("the answer does not parse: {error}"));
    assert!(
        words.next().is_none(),
        "a clock line carries more than the shape: {line}"
    );
    ClockCase {
        section: name,
        before,
        after,
        answer,
    }
}

/// The module the recording's rig section describes: the pin's own name, enabled
/// through the cap the pin accepts.
fn module(recording: &Recording) -> EnvironmentModule {
    let mut module = EnvironmentModule::new(REGION, recording.module_name.clone());
    module.initialise(Some("localhost"));
    module
}

/// One day cycle, the rest of the environment at the port's defaults — which are
/// the pin's field initialisers, `ViewerEnvironment.cs` 79-80 and 83.
fn day_environment(day_length: i32, day_offset: i32) -> ViewerEnvironment {
    ViewerEnvironment {
        day_length,
        day_offset,
        ..Default::default()
    }
}

/// Three instants over one day cycle: the bottom of the day, its middle, and one
/// second before it ends. The direction getters answer the same at all three and
/// that constancy is the measurement, not a coincidence of the choice.
fn times_of_day(day_length: i32) -> [f64; 3] {
    let length = f64::from(day_length);
    [0.0, length / 2.0, length - 1.0]
}

/// The bits of an answer and of a recorded line. Two `f32` arrays compared with
/// `==` would also call `-0.0` and `0.0` the same, and the row's claim is the bits.
fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|value| value.to_bits()).collect()
}

/// The recording is the pin's at the pinned revision, under the module the rig's
/// own name and the scene's own region environment.
#[test]
fn the_recording_is_the_pins_and_its_digest_covers_it() {
    let recording = recording();
    assert_eq!(recording.module_name, "EnvironmentModule");
    assert!(
        recording.region_environment_is_the_scene_object,
        "the region environment the module answered is not the object the rig put on the scene"
    );
}

/// The rig's two day cycles are its own, the pin's `Altitudes` are the port's, the
/// three altitudes straddle the pin's thresholds, and the six position forms are
/// out of the rig's reach — measured in the C# run and re-asserted here.
#[test]
fn the_rig_carries_two_day_cycles_neither_of_which_is_the_pins() {
    let recording = recording();

    assert_ne!(
        (recording.region_day_length, recording.region_day_offset),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
        "the region's day cycle is the pin's field initialiser, so a module answering from a \
         default reads numbers this file carries anyway"
    );
    assert_ne!(
        (recording.parcel_day_length, recording.parcel_day_offset),
        (PIN_DAY_LENGTH, PIN_DAY_OFFSET),
        "the parcel's day cycle is the pin's field initialiser"
    );
    assert_ne!(
        (recording.region_day_length, recording.region_day_offset),
        (recording.parcel_day_length, recording.parcel_day_offset),
        "the parcel and the region carry one day cycle, so the split this row is about is not \
         in the file"
    );
    assert_eq!(
        (recording.zero_day_length, recording.zero_day_offset),
        (0, 0),
        "the zero day length the set records is not zero"
    );

    // The pin's own thresholds, which the port carries as its field initialiser.
    assert_eq!(
        recording.pin_altitudes.len(),
        3,
        "the recording carries {} altitude thresholds, not the pin's three",
        recording.pin_altitudes.len()
    );
    assert_eq!(
        bits(&recording.pin_altitudes),
        bits(&ViewerEnvironment::default().altitudes),
        "the pin's Altitudes are not the port's field initialiser"
    );

    // Below the first threshold, between two of them and above all three, so both
    // of `FindTrack`'s routes (573-593) are walked.
    assert_eq!(
        recording.altitudes.len(),
        3,
        "the recording reads {} altitudes, not three",
        recording.altitudes.len()
    );
    assert!(
        recording.altitudes[0] < recording.pin_altitudes[0],
        "the lowest altitude {} is not below the pin's first threshold {}",
        recording.altitudes[0],
        recording.pin_altitudes[0]
    );
    assert!(
        recording.altitudes[2] > recording.pin_altitudes[2],
        "the highest altitude {} is not above the pin's last threshold {}",
        recording.altitudes[2],
        recording.pin_altitudes[2]
    );

    assert_eq!(
        recording.position_forms, "null-land-channel",
        "the six position forms answered '{}': the module now reaches a land channel, so the set \
         must be re-measured to record them instead of the ViewerEnvironment overloads",
        recording.position_forms
    );
}

/// The two day words the pin answers through both overloads, and the split between
/// the region's and the parcel's.
#[test]
fn the_day_cycle_is_the_pins_field_through_both_overloads() {
    let recording = recording();
    let module = module(&recording);
    let region = day_environment(recording.region_day_length, recording.region_day_offset);
    let parcel = day_environment(recording.parcel_day_length, recording.parcel_day_offset);

    // `GetDayLength(env)` 1027-1030 and `GetDayOffset(env)` 1033-1036: the field of
    // the environment handed in.
    assert_eq!(
        module.get_day_length(&region),
        recording.region_day_length_field
    );
    assert_eq!(
        module.get_day_offset(&region),
        recording.region_day_offset_field
    );
    assert_eq!(
        module.get_day_length(&parcel),
        recording.parcel_day_length_field
    );
    assert_eq!(
        module.get_day_offset(&parcel),
        recording.parcel_day_offset_field
    );

    // The interface's region pair (1063-1072) reads `GetRegionEnvironment()`, which
    // the C# run requires to be the object the rig put on the scene. The port's own
    // region route needs a store and is not replayed here, so what this checks is
    // that the file's two routes agree with each other and with the rig's words, and
    // that neither is a default.
    assert_eq!(
        recording.region_day_length_interface, recording.region_day_length_field,
        "the region's day length differs between the two overloads the recording reads"
    );
    assert_eq!(
        recording.region_day_offset_interface, recording.region_day_offset_field,
        "the region's day offset differs between the two overloads the recording reads"
    );
    assert_eq!(
        recording.region_day_length_interface, recording.region_day_length,
        "the region's day length is not the word the rig set"
    );
    assert_eq!(
        recording.region_day_offset_interface, recording.region_day_offset,
        "the region's day offset is not the word the rig set"
    );
    assert_eq!(
        recording.parcel_day_length_field, recording.parcel_day_length,
        "the parcel's day length is not the word the rig set"
    );
    assert_eq!(
        recording.parcel_day_offset_field, recording.parcel_day_offset,
        "the parcel's day offset is not the word the rig set"
    );
    assert_ne!(
        recording.parcel_day_length_field, recording.region_day_length_interface,
        "the parcel and the region answer one day length, so the file does not show the split"
    );
}

/// The four direction and rotation getters over both environments at three
/// altitudes, at three times of day: the bits the pin answers, which are the port's
/// refusal defaults.
#[test]
fn the_directions_answer_the_pins_refusal_at_three_times_of_day() {
    let recording = recording();
    let module = module(&recording);
    assert_eq!(
        recording.directions.len(),
        24,
        "the recording carries {} direction readings, not the two environments by four getters by \
         three altitudes",
        recording.directions.len()
    );

    for case in &recording.directions {
        // The region lines were read through `GetRegionSunDir` and friends, which
        // take the region's own environment; the parcel lines through the
        // two-argument overloads. The port's region route reads a stored row and is
        // not replayed (see the header), so each section is read here against the day
        // cycle the rig put on that side.
        let (day_length, environment) = match case.section.as_str() {
            "directions-region" => (
                recording.region_day_length,
                day_environment(recording.region_day_length, recording.region_day_offset),
            ),
            "directions-parcel" => (
                recording.parcel_day_length,
                day_environment(recording.parcel_day_length, recording.parcel_day_offset),
            ),
            other => panic!("a direction in the section {other}"),
        };

        for now in times_of_day(day_length) {
            let answered: Vec<f32> = match case.name.as_str() {
                "region-sun-dir" | "parcel-sun-dir" => {
                    Vec::from(module.get_sun_dir(&environment, case.altitude, now))
                }
                "region-sun-rot" | "parcel-sun-rot" => {
                    Vec::from(module.get_sun_rot(&environment, case.altitude, now))
                }
                "region-moon-dir" | "parcel-moon-dir" => {
                    Vec::from(module.get_moon_dir(&environment, case.altitude, now))
                }
                "region-moon-rot" | "parcel-moon-rot" => {
                    Vec::from(module.get_moon_rot(&environment, case.altitude, now))
                }
                other => panic!("a direction names {other}, which no getter answers"),
            };
            assert_eq!(
                bits(&answered),
                bits(&case.values),
                "{} at altitude {} and instant {now}: Ferroan answered {answered:?}, the pin \
                 answered {:?}",
                case.name,
                case.altitude,
                case.values
            );
        }
    }
}

/// A day length of zero is the pin's answer and not a refusal: the clamp answers
/// its maximum at every instant, so the number needs no `clock` line.
#[test]
fn a_zero_day_length_is_the_clamped_maximum_at_every_instant() {
    let recording = recording();
    let module = module(&recording);
    let zero = day_environment(recording.zero_day_length, recording.zero_day_offset);

    // Spread over the region's day cycle: the claim is that the answer is the same at
    // every instant, so which cycle the three come from does not matter.
    for now in times_of_day(recording.region_day_length) {
        let answered = module.get_day_fraction_time(&zero, now);
        assert_eq!(
            answered.to_bits(),
            recording.zero_day_length_fraction.to_bits(),
            "at instant {now} Ferroan answered {answered}, the pin answered {}",
            recording.zero_day_length_fraction
        );
        assert_eq!(
            answered, 1.0f32,
            "at instant {now} a zero day length answered {answered}, not the clamped maximum"
        );
    }

    // The section carries no clock line, which is the claim: the number does not move
    // with the run's instant, so the tool has nothing to mask there.
    assert!(
        !recording
            .clock
            .iter()
            .any(|case| case.section == "zero-day-length"),
        "the zero day length section carries a clock line, so its number is not clock independent"
    );
}

/// The two day fractions at the pin's own instants, the wrap the row's brief names
/// as a case, and the day cycles they are taken over.
#[test]
fn the_day_fraction_is_the_pins_arithmetic_at_the_pins_own_instant() {
    let recording = recording();
    assert_eq!(
        recording.clock.len(),
        2,
        "the recording carries {} clock cases, not the two the set writes",
        recording.clock.len()
    );

    let module = module(&recording);
    for case in &recording.clock {
        let (day_length, day_offset) = match case.section {
            "day-fraction-region" => (recording.region_day_length, recording.region_day_offset),
            "day-fraction-parcel" => (recording.parcel_day_length, recording.parcel_day_offset),
            other => panic!("a clock case in the section {other}"),
        };
        let environment = day_environment(day_length, day_offset);

        assert!(
            case.after >= case.before,
            "{}: the instant after the call ({}) is before the one before it ({})",
            case.section,
            case.after,
            case.before
        );
        assert!(
            case.after - case.before <= CLOCK_WINDOW_CAP,
            "{}: the two instants straddle {} s, so the window would admit almost any answer",
            case.section,
            case.after - case.before
        );
        assert!(
            (0.0..=1.0).contains(&case.answer),
            "{}: the recorded answer {} is outside the clamp's 0..1",
            case.section,
            case.answer
        );

        let low = module.get_day_fraction_time(&environment, case.before);
        let high = module.get_day_fraction_time(&environment, case.after);
        let inside = if high >= low {
            case.answer >= low && case.answer <= high
        } else {
            // The window straddled a wrap of the modulo, so the fraction fell from the
            // top of the day to the bottom and any answer in either half is the pin's.
            case.answer >= low || case.answer <= high
        };
        assert!(
            inside,
            "{}: the recorded answer {} is outside Ferroan's window [{low}, {high}] at the pin's \
             own instants {}..{}",
            case.section, case.answer, case.before, case.after
        );

        // The vacuity guard. Half a day of offset moved on, the fraction moves by a
        // half and the answer is a different number, so the window above is not wide
        // enough to admit an arbitrary one.
        let shifted = day_environment(day_length, day_offset + day_length / 2);
        let shifted_answer = module.get_day_fraction_time(&shifted, case.before);
        assert_ne!(
            shifted_answer, case.answer,
            "{}: half a day of offset moved on and the answer is the same, so the window admits \
             anything and proves nothing",
            case.section
        );
    }

    // The wrap. `((now + DayOffset) % DayLength) / DayLength` (1015-1016) falls from
    // the top of the day to the bottom where `now + DayOffset` crosses a whole multiple
    // of `DayLength`, and a port that carried the fraction instead of the modulo would
    // not.
    for (day_length, day_offset) in [
        (recording.region_day_length, recording.region_day_offset),
        (recording.parcel_day_length, recording.parcel_day_offset),
    ] {
        let environment = day_environment(day_length, day_offset);
        let length = f64::from(day_length);
        let wrap = length - f64::from(day_offset).rem_euclid(length);
        let before = module.get_day_fraction_time(&environment, wrap - 1e-3);
        let after = module.get_day_fraction_time(&environment, wrap + 1e-3);
        assert!(
            before > after,
            "a day length of {day_length} with an offset of {day_offset} did not wrap: {before} \
             either side of {wrap}"
        );
        assert!(
            before > 0.99 && after < 0.01,
            "the wrap of a day length of {day_length} with an offset of {day_offset} answered \
             {before} and {after}, not the top and the bottom of the day"
        );
    }
}
