// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q803's environment-module seam replayed: `fixtures/script-oracle/
//! environment-module.txt`, written by `tools/script-oracle` from the pin's own
//! `EnvironmentModule` registered on a harness scene (`EnvironmentModule.cs`
//! at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, the class at 48,
//! `Initialise` 76-92 and `AddRegion` 108-116), matched here against
//! [`EnvironmentModule`]'s port.
//!
//! **What the recording carries and what it cannot.** Four of its five sections
//! are deterministic and are compared byte for byte in effect: the module's
//! name, the two day-cycle words the rig set on the scene, the two answers the
//! module gave for them and the four `GetDefaultAsset` uuids (846-855), which
//! are the pin's three `static readonly` asset ids at 65, 67 and 69 and not
//! anything the rig chose.
//!
//! The fifth — the two `day-fraction` sections — carries the clock.
//! `GetDayFractionTime` (1013-1018) reads `Util.UnixTimeSinceEpochSecs`
//! (`Util.cs` 1136-1140) inside the method and there is no seam to inject, so
//! the answer cannot be fixed by the rig and a recording of it cannot be
//! reproduced byte for byte. The set therefore writes the instant beside each
//! answer — `clock t <before> <after> answer <value>`, the two instants read
//! through the pin's own clock either side of the call — and the tool masks
//! every `clock ` line to `clock *` on both sides before it compares
//! (`RecordingSet.ClockRecorded`). That leaves the numbers to this replay,
//! which is the division Q803's manager chose: the arithmetic is compared at
//! the pin's own time.
//!
//! So each clock case recomputes `((t + DayOffset) % DayLength) / DayLength`,
//! clamped, through [`EnvironmentModule::get_day_fraction_time`] at both
//! recorded instants and requires the recorded answer inside that window. The
//! window is about a microsecond wide against a day length of two hours, so it
//! moves the fraction by roughly 1.4e-10 and a `f32` cannot represent the
//! difference: the check is an exact equality unless the window straddles a
//! wrap of the modulo, and a port with another day length, another offset or no
//! clamp answers outside it. Each case carries the vacuity guard that proves
//! this — half a day of offset moved on, the answer is a different number — so
//! the window is not wide enough to admit anything.
//!
//! The registration section's four flags are the C# run's own assertions, not
//! this replay's: the set requires the gate to refuse a cap that is not
//! `localhost` and requires the scene to answer with the instance it
//! registered, and a run that failed either wrote no file. What the replay adds
//! is that Ferroan's port has the same gate — [`EnvironmentModule::initialise`]
//! over the same three answers — so the rig's proof and the port's agree.
//!
//! The region path through the module is not replayed here, and that is a
//! scope the row set rather than a gap this file hides: `get_region_day_fraction_time`
//! reads the module's stored row, which only `store_on_region` fills and that
//! needs a store. The two clock cases go through `GetDayFractionTime(env)`,
//! which is what `GetRegionDayFractionTime` (1021-1024) delegates to and the
//! one the pin's clock has no seam in. That the frame reads the region's own
//! module rather than a copy is `crates/ferroan-region/tests/environment_door.rs`'s
//! `the_frame_reads_the_regions_own_module_and_not_a_copy`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scene::{
    DEFAULT_DAY_ASSET, DEFAULT_SKY_ASSET, DEFAULT_WATER_ASSET, EnvironmentModule, ViewerEnvironment,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const ENVIRONMENT_MODULE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The region the module is built for. The recording carries no region id — the
/// pin's `AddRegion` reads it off the scene (115) and none of the five sections
/// answers with it — so the replay's own is as good as any, and the module's
/// name is the one the recording carries.
const REGION: Uuid = Uuid::from_u128(0x0803_0000_0000_0000_0000_0000_0000_0000);

/// The longest window the two instants of a clock case may straddle. The pin's
/// clock is read either side of one call, so the real window is a microsecond;
/// the cap is what keeps a stalled run from recording a window wide enough to
/// admit any answer, and the tool requires the same bound before it writes.
const CLOCK_WINDOW_CAP: f64 = 1.0;

/// The pin's own `ViewerEnvironment` field initialisers
/// (`ViewerEnvironment.cs` 79-80). The rig's two day cycles are neither, so a
/// module answering from a default instead of the scene's row reads numbers no
/// other line in the recording carries.
const PIN_DEFAULT_DAY_LENGTH: i32 = 14400;
const PIN_DEFAULT_DAY_OFFSET: i32 = 57600;

/// One `clock t <before> <after> answer <value>` line.
#[derive(Clone, Copy)]
struct ClockCase {
    section: &'static str,
    before: f64,
    after: f64,
    answer: f32,
}

/// The recording, parsed. The parse fails loudly on any line it does not know,
/// so a recording that grows a fact the replay ignores fails here.
struct Recording {
    module_name: String,
    interface_resolved: bool,
    interface_is_the_module: bool,
    cap_localhost_registers: bool,
    cap_other_registers_nothing: bool,
    region_day_length: i32,
    region_day_offset: i32,
    parcel_day_length: i32,
    parcel_day_offset: i32,
    region_day_length_answer: i32,
    region_day_offset_answer: i32,
    default_asset: [Uuid; 4],
    clock: Vec<ClockCase>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn recording() -> Recording {
    let text = include_str!("../../../fixtures/script-oracle/environment-module.txt");
    let digest = include_str!("../../../fixtures/script-oracle/environment-module.sha256");
    assert_eq!(
        hex(&Sha256::digest(text.as_bytes())),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut out = Recording {
        module_name: String::new(),
        interface_resolved: false,
        interface_is_the_module: false,
        cap_localhost_registers: false,
        cap_other_registers_nothing: false,
        region_day_length: 0,
        region_day_offset: 0,
        parcel_day_length: 0,
        parcel_day_offset: 0,
        region_day_length_answer: 0,
        region_day_offset_answer: 0,
        default_asset: [Uuid::nil(); 4],
        clock: Vec::new(),
    };
    let mut section = String::new();
    let mut pin_seen = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(words.next(), Some(ENVIRONMENT_MODULE_PIN), "the pin moved");
                assert!(
                    words.next().is_none(),
                    "a pin line carries more than the revision"
                );
                assert!(!pin_seen, "two pin lines");
                pin_seen = true;
                assert!(section.is_empty(), "a pin line inside a section");
            }
            Some("section") => {
                section = words
                    .next()
                    .unwrap_or_else(|| panic!("a section has no name"))
                    .to_owned();
                assert!(
                    words.next().is_none(),
                    "a section name carries more than a word"
                );
                assert!(!section.is_empty(), "an empty section name");
            }
            Some(field) => {
                assert!(
                    !section.is_empty(),
                    "the line {field} is above every section"
                );
                match (section.as_str(), field) {
                    (_, "clock") => out.clock.push(clock_case(&section, line)),
                    ("registration", "module-name") => {
                        out.module_name = value(line, field).to_owned();
                    }
                    ("registration", "interface-resolved") => {
                        out.interface_resolved = flag(line, field);
                    }
                    ("registration", "interface-is-the-module") => {
                        out.interface_is_the_module = flag(line, field);
                    }
                    ("registration", "cap-localhost-registers") => {
                        out.cap_localhost_registers = flag(line, field);
                    }
                    ("registration", "cap-other-registers-nothing") => {
                        out.cap_other_registers_nothing = flag(line, field);
                    }
                    ("region-environment", "region-day-length") => {
                        out.region_day_length = number(line, field);
                    }
                    ("region-environment", "region-day-offset") => {
                        out.region_day_offset = number(line, field);
                    }
                    ("region-environment", "parcel-day-length") => {
                        out.parcel_day_length = number(line, field);
                    }
                    ("region-environment", "parcel-day-offset") => {
                        out.parcel_day_offset = number(line, field);
                    }
                    ("deterministic", "region-day-length-answer") => {
                        out.region_day_length_answer = number(line, field);
                    }
                    ("deterministic", "region-day-offset-answer") => {
                        out.region_day_offset_answer = number(line, field);
                    }
                    ("deterministic", asset) if asset.starts_with("default-asset-") => {
                        let kind: usize =
                            asset["default-asset-".len()..]
                                .parse()
                                .unwrap_or_else(|error| {
                                    panic!("the asset index is not a number: {error}")
                                });
                        assert!(
                            kind < out.default_asset.len(),
                            "an asset index past the four"
                        );
                        out.default_asset[kind] = value(line, asset)
                            .parse()
                            .unwrap_or_else(|error| panic!("the uuid does not parse: {error}"));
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
        "the line does not begin with its field"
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
        other => panic!("the {field} line reads {other:?}, not true or false"),
    }
}

fn number(line: &str, field: &str) -> i32 {
    value(line, field)
        .parse()
        .unwrap_or_else(|error| panic!("the {field} line does not parse: {error}"))
}

/// One `clock t <before> <after> answer <value>` line, which is the shape the
/// tool masks and the only shape a clock-bearing section may carry.
fn clock_case(section: &str, line: &str) -> ClockCase {
    let name: &'static str = match section {
        "day-fraction-region" => "day-fraction-region",
        "day-fraction-parcel" => "day-fraction-parcel",
        other => panic!("a clock line in the section {other}, which carries none"),
    };
    let mut words = line.split(' ');
    assert_eq!(
        words.next(),
        Some("clock"),
        "a clock line does not begin with its tag"
    );
    assert_eq!(
        words.next(),
        Some("t"),
        "a clock line is not of the shape `clock t …`"
    );
    let instant = |word: Option<&str>, what: &str| {
        word.unwrap_or_else(|| panic!("a clock line has no instant {what}"))
            .parse::<f64>()
            .unwrap_or_else(|error| panic!("the instant {what} does not parse: {error}"))
    };
    let before = instant(words.next(), "before the call");
    let after = instant(words.next(), "after the call");
    assert_eq!(
        words.next(),
        Some("answer"),
        "a clock line carries no answer marker"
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

/// The module the recording's registration section describes: the pin's own
/// name, enabled through the cap the pin accepts.
fn module(recording: &Recording) -> EnvironmentModule {
    let mut module = EnvironmentModule::new(REGION, recording.module_name.clone());
    module.initialise(Some("localhost"));
    module
}

/// The recording is the pin's at the pinned revision, and its digest covers it.
#[test]
fn the_recording_is_the_pins_and_its_digest_covers_it() {
    let recording = recording();
    assert_eq!(
        recording.module_name, "EnvironmentModule",
        "the module is not the pin's"
    );
}

/// The gate and the resolution: what the C# run required, and what Ferroan's
/// port answers over the same three inputs.
#[test]
fn the_gate_is_the_pins_and_ferroans_module_has_it_too() {
    let recording = recording();
    assert!(
        recording.interface_resolved,
        "the scene did not resolve the interface"
    );
    assert!(
        recording.interface_is_the_module,
        "the scene resolved a different instance than the one it registered"
    );
    assert!(
        recording.cap_localhost_registers,
        "the pin's own cap value did not register the module"
    );
    assert!(
        recording.cap_other_registers_nothing,
        "a cap that is not localhost registered the module, so the gate has no teeth"
    );

    let mut fresh = EnvironmentModule::new(REGION, &recording.module_name);
    assert!(
        !fresh.enabled(),
        "a module before Initialise is disabled, as the pin's field at 54 is"
    );
    fresh.initialise(None);
    assert!(
        !fresh.enabled(),
        "an absent config section leaves the module disabled (80-81)"
    );
    fresh.initialise(Some("remote"));
    assert!(
        !fresh.enabled(),
        "a cap that is not localhost must leave the module disabled (83-89), as the recording's gate section required"
    );
    fresh.initialise(Some("localhost"));
    assert!(
        fresh.enabled(),
        "the pin's own value must enable the module (89)"
    );
}

/// The deterministic answers: the module read the scene's region environment and
/// not a default, and the four default assets are the pin's three literals.
#[test]
fn the_deterministic_answers_are_the_pins_and_not_the_rigs() {
    let recording = recording();

    // The rig's words are not the pin's field initialisers, which is what makes
    // the answers below evidence: a module answering from a default would read
    // 14400 and 57600 and match nothing here.
    assert_ne!(recording.region_day_length, PIN_DEFAULT_DAY_LENGTH);
    assert_ne!(recording.region_day_offset, PIN_DEFAULT_DAY_OFFSET);
    assert_ne!(recording.parcel_day_length, PIN_DEFAULT_DAY_LENGTH);
    assert_ne!(recording.parcel_day_offset, PIN_DEFAULT_DAY_OFFSET);
    assert_ne!(recording.region_day_length, recording.parcel_day_length);

    // The module answered the scene's own words, so the two sections agree.
    assert_eq!(
        recording.region_day_length_answer,
        recording.region_day_length
    );
    assert_eq!(
        recording.region_day_offset_answer,
        recording.region_day_offset
    );

    let module = module(&recording);
    let region = day_environment(recording.region_day_length, recording.region_day_offset);
    assert_eq!(
        module.get_day_length(&region),
        recording.region_day_length_answer
    );
    assert_eq!(
        module.get_day_offset(&region),
        recording.region_day_offset_answer
    );

    // The pin's three default assets and its nil for anything else (846-855).
    let recorded = [
        DEFAULT_SKY_ASSET,
        DEFAULT_WATER_ASSET,
        DEFAULT_DAY_ASSET,
        Uuid::nil(),
    ];
    for (kind, expected) in recorded.iter().enumerate() {
        assert_eq!(
            &module.get_default_asset(kind as i32),
            expected,
            "the port's default asset {kind} is not the pin's constant"
        );
        assert_eq!(
            &recording.default_asset[kind], expected,
            "the recording's default asset {kind} is not the pin's constant"
        );
    }
    assert_eq!(
        recording.default_asset[3],
        Uuid::nil(),
        "the pin answers UUID.Zero for a type it does not know"
    );
}

/// The two clock cases: the pin's arithmetic at the pin's own instants.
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
            // The window straddled a wrap of the modulo, so the fraction fell
            // from the top of the day to the bottom and any answer in either
            // half is the pin's.
            case.answer >= low || case.answer <= high
        };
        assert!(
            inside,
            "{}: the recorded answer {} is outside Ferroan's window [{low}, {high}] \
             at the pin's own instants {}..{}",
            case.section, case.answer, case.before, case.after
        );

        // The vacuity guard. Half a day of offset moved on, the fraction moves
        // by a half and the answer is a different number, so the window above
        // is not wide enough to admit an arbitrary one.
        let shifted = day_environment(day_length, day_offset + day_length / 2);
        let shifted_answer = module.get_day_fraction_time(&shifted, case.before);
        assert_ne!(
            shifted_answer, case.answer,
            "{}: half a day of offset moved on and the answer is the same, so the \
             window admits anything and proves nothing",
            case.section
        );
    }
}

/// One day cycle, the rest of the environment at the port's defaults. The two
/// words the pin's `GetDayFractionTime` reads (1015-1016) are the only ones the
/// recording fixes.
fn day_environment(day_length: i32, day_offset: i32) -> ViewerEnvironment {
    ViewerEnvironment {
        day_length,
        day_offset,
        ..Default::default()
    }
}
