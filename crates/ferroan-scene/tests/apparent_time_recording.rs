// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q547's four apparent-time names replayed: `fixtures/script-oracle/
//! apparent-time.txt`, recorded by `tools/script-oracle` from the pin's own
//! `EnvironmentModule` and the pin's own four LSL bodies (`Sets/ApparentTime.cs`
//! at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`; the bodies are
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 14127, 14129, 14131 and 14133, over
//! `OsslDayFraction` 14116 and `OsslTimeToString` 14117-14123), matched here
//! against [`EnvironmentModule::get_day_fraction_time`] and
//! `ferroan_scripting::{apparent_time_seconds, apparent_time_string}` — the two
//! halves `Scene::scene_get_apparent_time` and its three siblings are built from,
//! and the only halves an integration test can reach.
//!
//! **What the recording carries, and why that is more than a comparison.** Every
//! answer in the file came out of a **script**: one LSL source — the same source in
//! all nine sections, which is why all nine `script` lines carry one hash — rez'd
//! nine times, saying eight readings plus a `before` line on channel 0. So the
//! gate's kill, the shim's argument pop and the module's fraction all sit between
//! the pin's LSL name and the number below, and this file compares the whole of
//! that with Ferroan's arithmetic rather than one getter with another.
//!
//! **The clock is fixed, and the fix is checked rather than trusted.**
//! `GetDayFractionTime` (`EnvironmentModule.cs` 1013-1018) reads
//! `Util.UnixTimeSinceEpochSecs` inside the method and `Util.cs` 1136-1140 reads
//! `DateTime.UtcNow` directly, so there is no seam; the rig sets `DayLength` at
//! `int.MaxValue` and `DayOffset` at `round(target * DayLength - now)`. **The
//! rounding residual of that integer offset is not the whole of the error**: the
//! offset is solved when the section's environment is built and the harness — a
//! whole scene — is built after it, so the module reads a `now` the rig's read does
//! not. Measured back out of the first recording of this set, `DayOffset + before`
//! was `target * DayLength + 4.6` at `clock-before-noon` and within a second of it
//! at the other six frozen sections; the committed recording, this set's second,
//! measures the same quantity at the six sections that solve an offset to within
//! the offset's own half-unit rounding — 0.5002 s at the widest, at
//! `clock-just-under-a-minute` — and its pump at 0.82 s, so 1.32 s against the
//! `0.5 * ulp * DayLength` the tightest of the four solved targets can spend, 32 s
//! at `clock-before-noon` and `clock-just-under-a-minute` alike. That is a margin
//! of twenty-four and not the four orders of magnitude this note claimed until the
//! recording was measured, and what holds it is the requirement rather than the
//! arithmetic — the rig's own bit-for-bit comparison, run twice, either side of the
//! pump, throws when the achieved `f32` is not the target, so a recording that
//! exists is a recording whose rig held and whose eight `said` lines are the
//! target's answers. The tests below do two more things with the
//! `frozen-target` and `clock t <before> <after> target <value> day-offset <n>`
//! lines. First they recompute the fraction at both recorded instants through
//! Ferroan's own [`EnvironmentModule::get_day_fraction_time`] and require the bits
//! to be the recorded target's: that is the vacuity guard, and a wrong `DayLength`,
//! a wrong `DayOffset`, or a port that clamps NaN the other way answers a different
//! number here and the file is red rather than merely unused. Then they sample the
//! whole window and require every instant in it to answer the same `f32`, which is
//! what makes the eight `said` lines reproducible bytes and not one instant's
//! coincidence.
//!
//! **The offsets ride the masked line and the file keeps them.** `DayOffset` is
//! `round(target * DayLength - now)`, so a plain `region-day-offset` line carries a
//! different number on every re-record, and `verify` — which masks every `clock `
//! line to `clock *` on both sides before it compares and compares every other line
//! byte for byte — would fail a run whose eight readings per section were the same
//! bytes. That is what the first re-record of this set did, and it is why the two
//! offsets are written on the section's `clock ` line, which is what the mask
//! covers. The committed file still holds the real numbers: the mask is a
//! comparison rule and not a redaction, so the guard below still rebuilds each
//! section's environment from the offset the rig recorded and still checks that it
//! answers the target at the instants the rig recorded. The two sections that
//! freeze no clock keep plain offset lines, because their offsets are constants the
//! set chose and not values the clock produced — `no-module` has no environment and
//! answers `none`, and `zero-day-length` rigs `DayLength = 0, DayOffset = 0`.
//!
//! **Three sections carry no arithmetic comparison and each says why.**
//! `no-module` installs nothing, so the pin's `?? -1f` (14116) reaches each body's
//! `f < 0` test and the three no-environment literals are the answers; Ferroan's
//! half is [`NO_ENVIRONMENT_DAY_FRACTION`] behind `None`, and the test requires the
//! literals and not the sentinel's arithmetic — the file carries no `-1`, because
//! the rig reads the sentinel into a C# local and never writes it. `switch-off`
//! turns the master switch off and every body opens with the bare `OsslCheck()`
//! (11747), so the script is killed at the first name: the section carries `before`
//! on channel 0 and the pin's refusal on [`DEBUG_CHANNEL`], which is the engine's
//! shout and not a line the script said, and the test requires both, ties the
//! refusal to the section's own asset and termination text, *and* requires that no
//! case line is there on either channel. `zero-day-length` freezes
//! `DayLength = 0`, which makes `((now + offset) % 0) / 0` NaN for every finite
//! `now` and the clamp answer its maximum, so that section has no `frozen-target`
//! and no `clock` line and cannot be compared at an instant: its fraction is `1.0f`
//! at every instant and the test says so over a spread instead.
//!
//! **`Utils.Clamp` is not readable at the pin and this is its witness.** The clamp
//! at `EnvironmentModule.cs` 1017 is OpenMetaverse's `Utils.Clamp`; no `Utils`
//! class in the pin's `Source` declares a clamp, and the two ranges the tree's own
//! comments cite for it — `Utils.cs` 100-103 in `environment_module.rs` 682-686
//! and `Util.cs` 644-653 in `frame.rs` 22998 — do not hold one. The NaN arm the
//! `zero-day-length` section records is therefore the first thing in the tree that
//! witnesses it. [docs/found/Q547.md](../../../docs/found/Q547.md) carries that
//! reading, the rig's one limit — it cannot reach `m_landChannel`, so the parcel
//! environment is handed over as an explicit object the way Q461 hands one to the
//! six position forms — and the clock-fixing argument.
//!
//! **The module's name is a literal here and not from the file.** The recording's
//! `engine` line is the script engine's name, not the module's, and this set writes
//! no `module-name` line, so the replay builds its module under the name the pin's
//! class carries. `EnvironmentModule`'s stored name reaches no getter: it is kept
//! by the constructor at `crates/ferroan-scene/src/environment_module.rs` 183 and
//! read only in four `tracing` calls, three in `region_loaded` and one in
//! `store_on_region`, none of which is a day-fraction path — `get_day_fraction_time`
//! is at 687 and reads no name at all.
//!
//! Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_scene::{EnvironmentModule, ViewerEnvironment};
use ferroan_scripting::{NO_ENVIRONMENT_DAY_FRACTION, apparent_time_seconds, apparent_time_string};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use uuid::Uuid;

/// The pin the recording is of (`docs/REFERENCES.md`, `OpenSim-Tranquillity`).
const APPARENT_TIME_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The region the module is built for. The recording carries no region id — the
/// pin's `AddRegion` reads it off the scene and no line answers with one — so the
/// replay's own is as good as any, and it carries the item's number the way Q803's
/// and Q461's do.
const REGION: Uuid = Uuid::from_u128(0x0547_0000_0000_0000_0000_0000_0000_0000);

/// The day length every frozen section rigs: `int.MaxValue`, the largest `int`
/// `ViewerEnvironment.DayLength` carries, so one second of wall clock moves the
/// fraction by 4.7e-10. The offset's own half-unit rounding is **not** the whole of
/// the error — the header note measures the gap between the rig's read and the
/// module's own, and the pump between the two frozen readings — but on the
/// committed recording that gap and the pump together are 1.32 s at the widest,
/// 6.1e-10 of the fraction, against the tightest half-ulp among the four solved
/// targets, 1.5e-8.
const FROZEN_DAY_LENGTH: i32 = i32::MAX;

/// The asset prefix every section rez's with. One key per section and not one per
/// set, for the bytecode-cache reason at `ApparentTime.cs`
/// `ApparentTimeAssetPrefix`: the loader's cache is a file keyed on the asset id
/// and every harness of the assembly shares one folder.
const ASSET_PREFIX: &str = "00000000-0000-0000-0000-00000547";

/// The nine sections in the order `RunApparentTime` records them.
const SECTIONS: [&str; 9] = [
    "no-module",
    "switch-off",
    "zero-day-length",
    "parcel-ignored",
    "clock-midnight",
    "clock-before-noon",
    "clock-noon",
    "clock-afternoon",
    "clock-just-under-a-minute",
];

/// The eight readings the script says, in the order it says them: the two float
/// names, then the two string names at the three argument shapes the pin's
/// `format24 != 0` test tells apart. `ApparentTime.cs` `ApparentTimeCases`.
const CASES: [&str; 8] = [
    "t", "rt", "ts24", "ts12", "tsneg", "rts24", "rts12", "rtsneg",
];

/// The line said before the first name, which is why a running section carries
/// nine lines and a killed one carries this one.
const BEFORE: &str = "before";

/// The channel the engine's own shout arrives on: the pin's `DEBUG_CHANNEL`,
/// `2147483647`, declared at `RegionState.cs` 48 in the pin's avatar-chat module
/// and at `WorldCommModule.cs` 93 as `0x7fffffff`. The stop shout is raised there
/// and not on channel 0 — `LSLSystemAPI.cs` 648-663 gives the reason in its own
/// doc comment, that channel 0 is where every avatar in range reads a script's
/// local chat — so a `said` line on this channel is the engine's and not the
/// script's. Every `llSay` in the set's source is `llSay(0, …)` (`ApparentTime.cs`
/// 198-201) and the rig reads a case's answer by filtering on channel 0 (602),
/// which is the same split this file makes.
const DEBUG_CHANNEL: u32 = 2147483647;

/// The six `(case, format24)` pairs of the string names, in `ApparentTimeCases`'
/// order. `tsneg` and `rtsneg` are on the 24-hour side: the pin tests
/// `format24 != 0` and not `format24 > 0` (14129, 14133).
const STRING_CASES: [(&str, bool); 6] = [
    ("ts24", true),
    ("ts12", false),
    ("tsneg", true),
    ("rts24", true),
    ("rts12", false),
    ("rtsneg", true),
];

/// One section of the recording, every line it carries.
#[derive(Default)]
struct Section {
    name: String,
    engine: String,
    ossl: String,
    module: String,
    /// The region's day length, plain on every section: a constant the set chose.
    region_day_length: Option<i32>,
    /// The region's day offset where the set chose one rather than the rig solving
    /// one — `none` for `no-module`, `0` for `zero-day-length`. On the seven frozen
    /// sections it is on [`Clock::day_offset`], which the tool masks.
    region_day_offset: Option<i32>,
    /// The parcel's day length, plain in the one section that rigs a parcel. Its
    /// offset is solved from the clock and so rides [`Clock::parcel_day_offset`].
    parcel_day_length: Option<i32>,
    region_environment_is_the_scene_object: bool,
    midnight_reach: String,
    midnight_margin: Option<i32>,
    frozen_target: Option<f32>,
    script: String,
    asset: String,
    said: Vec<(u32, String)>,
    state: String,
    status: String,
    on_run_queue: String,
    queue: String,
    parcel_fraction: Option<f32>,
    clock: Option<Clock>,
}

/// One `clock t <before> <after> target <value> day-offset <n> [parcel-day-offset
/// <m>]` line: the two instants the pin's own clock read either side of the run,
/// the fraction the section froze it at, and the offset the rig solved to put it
/// there — plus the parcel's, in the one section that rigs a second environment.
/// Every number on this line moves with the wall clock, which is why the tool masks
/// the line and why the offsets are read from here and not from a plain
/// `region-day-offset` line.
#[derive(Clone, Copy)]
struct Clock {
    before: f64,
    after: f64,
    target: f32,
    day_offset: i32,
    parcel_day_offset: Option<i32>,
}

impl Section {
    /// The section's decoded `said` lines on every channel, in the order they were
    /// said. The script's own and the engine's shout are interleaved in this one
    /// list; [`Section::messages_on`] is the split.
    fn messages(&self) -> Vec<String> {
        self.said
            .iter()
            .map(|(_, text)| self.decode(text))
            .collect()
    }

    /// The section's decoded `said` lines on one channel, in the order they were
    /// said. Channel 0 is the script's and [`DEBUG_CHANNEL`] is the engine's.
    fn messages_on(&self, channel: u32) -> Vec<String> {
        self.said
            .iter()
            .filter(|(said_channel, _)| *said_channel == channel)
            .map(|(_, text)| self.decode(text))
            .collect()
    }

    /// One `said` line's payload. A line that is not hex is a defect in the file
    /// and not in the assertion reading it.
    fn decode(&self, text: &str) -> String {
        decode_hex(text).unwrap_or_else(|| {
            panic!(
                "the {} section carries a said line that is not hex",
                self.name
            )
        })
    }

    /// The text one case said, after its name and a space. A case that said nothing
    /// fails here rather than reading a neighbour's line, which is what
    /// `ApparentTimeSaid` does on the tool's side.
    fn said(&self, case: &str) -> String {
        let prefix = format!("{case} ");
        let mut found = self
            .messages()
            .into_iter()
            .filter(|message| message.starts_with(&prefix));
        let first = found
            .next()
            .unwrap_or_else(|| panic!("the {} section never said {case}", self.name));
        assert!(
            found.next().is_none(),
            "the {} section said {case} twice",
            self.name
        );
        first[prefix.len()..].to_owned()
    }

    /// The section the master switch stopped: killed, and carrying no reading.
    fn is_stopped(&self) -> bool {
        self.state == "Killed"
    }

    /// The fraction the pin's module answered in this section.
    ///
    /// The recorded target where the rig froze one; [`None`] where no module is
    /// installed, which stands for the pin's `?? -1f` sentinel and is not a
    /// reading; and Ferroan's own reading of the recorded day length and offset
    /// where neither — the `zero-day-length` section, whose fraction is a property
    /// of the clamp and not of an instant, so a spread of instants is required to
    /// answer the same number before the one is returned.
    fn fraction(&self) -> Option<f32> {
        if self.frozen_target.is_some() {
            return self.frozen_target;
        }
        if self.module == "none" {
            return None;
        }
        let (length, offset) = (
            self.region_day_length
                .expect("a section with a module carries a region day length"),
            self.region_day_offset
                .expect("a section with a module carries a region day offset"),
        );
        let environment = day_environment(length, offset);
        let module = self.module();
        let first = module.get_day_fraction_time(&environment, 1_700_000_000.25);
        for now in SPREAD {
            assert_eq!(
                module.get_day_fraction_time(&environment, now).to_bits(),
                first.to_bits(),
                "the {} section's day length answers two fractions across a spread of instants, \
                 so its recorded readings are one instant's and not the section's",
                self.name
            );
        }
        Some(first)
    }

    /// The module the rig's section describes, under the name the pin's class
    /// carries (see the module note).
    fn module(&self) -> EnvironmentModule {
        assert!(
            !self.engine.is_empty(),
            "the {} section carries no engine name",
            self.name
        );
        let mut module = EnvironmentModule::new(REGION, "EnvironmentModule".to_owned());
        module.initialise(Some("localhost"));
        module
    }
}

/// Eight instants across the range a rig's clock can reach, every one finite and
/// none of them the pin's own: a spread, so a getter that answered a constant, or
/// one that divided by the day length where it should have taken the remainder,
/// reaches a second answer and the test is red. The last is an instant no clock
/// has reached and none will, written as a literal because a float conversion is
/// not a constant function.
const SPREAD: [f64; 8] = [0.0, -1.0, 1.0, 42.0, 1e9, 1_700_000_000.25, 1e12, 9.2e18];

/// One instant triple. The tool masks every `clock ` line on both sides before it
/// compares, so these are the only numbers in the file a re-record may change, and
/// the tests below recompute at them rather than at a point.
fn clock(line: &str) -> Clock {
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
    let before = instant(words.next(), "before the run");
    let after = instant(words.next(), "after the run");
    assert_eq!(
        words.next(),
        Some("target"),
        "a clock line carries no target marker: {line}"
    );
    let target = words
        .next()
        .unwrap_or_else(|| panic!("a clock line carries no target"))
        .parse::<f32>()
        .unwrap_or_else(|error| panic!("the target of a clock line does not parse: {error}"));
    // The two offsets the rig solved, read here and not from plain
    // `region-day-offset` lines: the tool masks every `clock ` line before it
    // compares, and an offset solved from `now` written on a plain line is a
    // different number on every re-record. The committed file keeps them, so the
    // guard below still rebuilds the section's environment from what the rig
    // recorded and not from what the target implies.
    assert_eq!(
        words.next(),
        Some("day-offset"),
        "a clock line carries no day-offset marker: {line}"
    );
    let day_offset = clock_day_word(words.next(), "day-offset", line);
    let parcel_day_offset = match words.next() {
        None => None,
        Some(marker) => {
            assert_eq!(
                marker, "parcel-day-offset",
                "a clock line carries a marker this replay does not know, {marker}: {line}"
            );
            Some(clock_day_word(words.next(), "parcel-day-offset", line))
        }
    };
    assert!(
        words.next().is_none(),
        "a clock line carries more than the shape: {line}"
    );
    assert!(
        after >= before,
        "a clock line's after instant precedes its before one: {line}"
    );
    Clock {
        before,
        after,
        target,
        day_offset,
        parcel_day_offset,
    }
}

/// One `int` on a `clock ` line. The file's other `int`s may be the word `none`,
/// and [`day_word`] reads that; an offset on a clock line never is, because a
/// section that froze a clock carries a region environment and one that rigged a
/// parcel carries its offset, so `none` here would be a recording this replay
/// cannot rebuild and fails rather than reading as zero.
fn clock_day_word(word: Option<&str>, what: &str, line: &str) -> i32 {
    let text = word.unwrap_or_else(|| panic!("a clock line's {what} has no value: {line}"));
    day_word(text).unwrap_or_else(|| {
        panic!("a clock line's {what} is the word none and this replay cannot rebuild the section from it: {line}")
    })
}

/// The whole recording, parsed. The parse fails loudly on any line it does not
/// know, so a recording that grows a fact this replay ignores fails here rather
/// than passing quietly — the rule Q803's and Q461's replays set.
fn recording() -> Vec<Section> {
    let text = include_str!("../../../fixtures/script-oracle/apparent-time.txt");
    let digest = include_str!("../../../fixtures/script-oracle/apparent-time.sha256");
    assert_eq!(
        hex(&Sha256::digest(text.as_bytes())),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<Section> = Vec::new();
    let mut pin_seen = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert!(sections.is_empty(), "a pin line inside a section: {line}");
                assert!(!pin_seen, "the recording carries two pin lines");
                assert_eq!(words.next(), Some(APPARENT_TIME_PIN), "the pin moved");
                assert!(
                    words.next().is_none(),
                    "a pin line carries more than the revision: {line}"
                );
                pin_seen = true;
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section has no name: {line}"))
                    .to_owned();
                assert!(
                    words.next().is_none(),
                    "a section name carries more than a word: {line}"
                );
                assert!(
                    SECTIONS.contains(&name.as_str()),
                    "the recording holds a section this replay does not know: {name}"
                );
                sections.push(Section {
                    name,
                    ..Default::default()
                });
            }
            Some(field) => {
                let last = sections
                    .last_mut()
                    .unwrap_or_else(|| panic!("the line `{field}` is above every section"));
                let rest = line[field.len() + 1..].to_owned();
                match field {
                    "engine" => last.engine = rest,
                    "ossl" => last.ossl = rest,
                    "module" => last.module = rest,
                    "region-day-length" => last.region_day_length = day_word(&rest),
                    "region-day-offset" => last.region_day_offset = day_word(&rest),
                    // There is no `parcel-day-offset` arm: the parcel's solved
                    // offset rides the section's `clock ` line and [`clock`] reads
                    // it. The `region-day-offset` arm above stays for the two
                    // sections whose offset is a constant the set chose, and a
                    // plain offset line this parse does not know fails here, which
                    // is the rule the whole parse is under.
                    "parcel-day-length" => last.parcel_day_length = day_word(&rest),
                    "region-environment-is-the-scene-object" => {
                        assert_eq!(rest, "true", "the rig's region object is not the scene's");
                        last.region_environment_is_the_scene_object = true;
                    }
                    "midnight-reach" => last.midnight_reach = rest,
                    "midnight-before-midnight-seconds" => {
                        last.midnight_margin = Some(rest.parse().expect("the margin is an integer"))
                    }
                    "frozen-target" => {
                        last.frozen_target = Some(rest.parse().expect("the target is a float"))
                    }
                    "script" => last.script = rest,
                    "asset" => last.asset = rest,
                    "state" => last.state = rest,
                    "status" => last.status = rest,
                    "on-run-queue" => last.on_run_queue = rest,
                    "queue" => last.queue = rest,
                    "parcel-fraction" => {
                        last.parcel_fraction = Some(rest.parse().expect("the fraction is a float"))
                    }
                    "said" => {
                        let mut said = rest.split(' ');
                        let channel = said
                            .next()
                            .and_then(|word| word.parse::<u32>().ok())
                            .unwrap_or_else(|| panic!("a said line has no channel: {line}"));
                        let payload = said
                            .next()
                            .unwrap_or_else(|| panic!("a said line has no payload: {line}"));
                        assert!(
                            said.next().is_none(),
                            "a said line carries more than two words: {line}"
                        );
                        last.said.push((channel, payload.to_owned()));
                    }
                    "clock" => last.clock = Some(clock(line)),
                    _ => panic!("the recording holds a line this replay does not know: {line}"),
                }
            }
            None => panic!("an empty line in the recording"),
        }
    }
    assert!(pin_seen, "the recording carries no pin line");
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        SECTIONS,
        "the sections are not the nine the set names, in the order it names them"
    );
    sections
}

/// One `int` day word, or `None` for a section with no environment.
fn day_word(word: &str) -> Option<i32> {
    match word {
        "none" => None,
        other => Some(
            other
                .parse()
                .unwrap_or_else(|error| panic!("a day word does not parse: {error}")),
        ),
    }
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode_hex(text: &str) -> Option<String> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        out.push((high * 16 + low) as u8);
    }
    String::from_utf8(out).ok()
}

/// The LSL side's `ExactText` `F` read backwards: a float as its sign, its 24-bit
/// significand and its power of two, so `"+10485760p-21"` is 5.0, and `"+0"`,
/// `"-0"`, `"nan"`, `"+inf"` and `"-inf"` for the five it does not spell as a pair.
///
/// Decoded here and not rendered in Rust, because the claim is that the bits the
/// pin's script saw are the bits Ferroan's arithmetic answers, and two renderings
/// of one number can agree while the numbers differ. The significand is an integer
/// below 2^24 and the exponent is exact, so the `f64` product is exact and the cast
/// back to `f32` loses nothing.
fn exact_text(text: &str) -> f32 {
    assert!(!text.is_empty(), "an empty exact-text float");
    // The LSL side's `F` answers a NaN with the bare word `nan` and no sign in
    // front of it — `if (f != f) return "nan";` at `Program.cs` 729 — while every
    // other shape carries one, `+0`, `-0`, `+inf` and `-inf`. So that one case is
    // read before the sign and not after it: asking for a sign first made the
    // decoder refuse the very shape it exists to read, and its `"nan"` arm — which
    // sat after the sign was stripped — could never be reached.
    if text == "nan" {
        return f32::NAN;
    }
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0f64, rest),
        None => (
            1.0,
            text.strip_prefix('+')
                .unwrap_or_else(|| panic!("an exact-text float carries no sign: {text}")),
        ),
    };
    match body {
        "0" => return sign as f32 * 0.0,
        "inf" => return sign as f32 * f32::INFINITY,
        _ => {}
    }
    let (mantissa, exponent) = body
        .split_once('p')
        .unwrap_or_else(|| panic!("an exact-text float carries no power marker: {text}"));
    let significand: f64 = mantissa
        .parse()
        .unwrap_or_else(|error| panic!("the significand of {text} does not parse: {error}"));
    let power: i32 = exponent
        .parse()
        .unwrap_or_else(|error| panic!("the exponent of {text} does not parse: {error}"));
    assert!(
        ((1i64 << 23)..(1i64 << 24)).contains(&(significand as i64)),
        "the significand of {text} is not a normalised 24-bit integer"
    );
    (sign * significand * 2f64.powi(power)) as f32
}

/// The LSL side's `F`, written out in Rust so the decoder above can be proved on a
/// value it did not get its shape from. Halving a value at or above 2 and doubling
/// one below 1 loses no bit, and the significand is an integer below 2^24.
fn render_exact(value: f32) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    let mut sign = "+";
    let mut f = value;
    if f < 0.0 {
        sign = "-";
        f = -f;
    } else if f == 0.0 {
        return if f.is_sign_negative() {
            "-0".to_owned()
        } else {
            "+0".to_owned()
        };
    }
    if f.is_infinite() {
        return format!("{sign}inf");
    }
    let mut exponent: i32 = 0;
    while f >= 2.0 {
        f /= 2.0;
        exponent += 1;
    }
    while f < 1.0 {
        f *= 2.0;
        exponent -= 1;
    }
    let significand = (f * 8388608.0) as i64;
    format!("{sign}{significand}p{}", exponent - 23)
}

/// Ferroan's rendering of a string answer, for the two comparisons that need one
/// against the file's text rather than its bytes.
fn text(value: Vec<u8>) -> String {
    String::from_utf8(value).expect("the pin's strings are ASCII")
}

/// The recording is the pin's at the pinned revision, its digest covers it, and its
/// nine sections are the nine the set names with the shapes the set's own `Require`
/// calls guarantee.
#[test]
fn the_recording_is_the_pins_and_its_digest_covers_it() {
    let sections = recording();
    let engines: BTreeSet<&str> = sections.iter().map(|s| s.engine.as_str()).collect();
    assert_eq!(engines.len(), 1, "the nine sections ran under two engines");

    let mut scripts = sections.iter().map(|s| s.script.as_str());
    let first = scripts.next().expect("no sections");
    for script in scripts {
        assert_eq!(
            script, first,
            "the sections did not run one source, so the file is not nine runs of one script"
        );
    }
    assert_eq!(first.len(), 64, "the script line is not a sha256");
    assert!(
        first.chars().all(|c| c.is_ascii_hexdigit()),
        "the script line is not hex"
    );

    for section in &sections {
        assert!(
            matches!(section.module.as_str(), "installed" | "none"),
            "the {} section's module line is {}",
            section.name,
            section.module
        );
        assert!(
            matches!(
                section.ossl.as_str(),
                "(shipped)" | "AllowOSFunctions = false"
            ),
            "the {} section's ossl line is {}",
            section.name,
            section.ossl
        );
        assert_eq!(
            section.frozen_target.is_some(),
            section.clock.is_some(),
            "the {} section froze a clock and recorded one instant and not the other",
            section.name
        );
        assert_eq!(
            section.parcel_fraction.is_some(),
            section.parcel_day_length.is_some(),
            "the {} section's parcel lines do not come as a pair",
            section.name
        );
        assert_eq!(
            section
                .clock
                .is_some_and(|recorded| recorded.parcel_day_offset.is_some()),
            section.parcel_day_length.is_some(),
            "the {} section's parcel offset does not come with its parcel day length",
            section.name
        );
        assert_eq!(
            section.region_day_offset.is_some(),
            section.region_day_length.is_some() && section.clock.is_none(),
            "the {} section's plain region day offset does not follow the rule this file is \
             under: a section that froze a clock carries its solved offset on the masked clock \
             line, and one that froze no clock carries a constant the set chose",
            section.name
        );
        assert!(
            matches!(section.on_run_queue.as_str(), "true" | "false"),
            "the {} section's run-queue line is {}",
            section.name,
            section.on_run_queue
        );
        assert_eq!(
            section.region_environment_is_the_scene_object,
            section.module == "installed",
            "the {} section's scene-object line does not follow its module",
            section.name
        );
        section.queue.parse::<usize>().unwrap_or_else(|error| {
            panic!(
                "the {} section's queue line does not parse: {error}",
                section.name
            )
        });
        assert!(
            !section.is_stopped() || section.status.contains("GeneralEnable=False"),
            "the {} section is killed and its status does not say so",
            section.name
        );
        if section.is_stopped() {
            continue;
        }
        assert_eq!(
            section.state, "Waiting",
            "the {} section's script stopped and the set requires it to run on",
            section.name
        );
        assert_eq!(
            section.said.len(),
            9,
            "the {} section said {} lines and the script says nine",
            section.name,
            section.said.len()
        );
        for (channel, _) in &section.said {
            assert_eq!(
                *channel, 0,
                "the {} section said on another channel",
                section.name
            );
        }
        let messages = section.messages();
        assert_eq!(
            messages[0], BEFORE,
            "the {} section's first line is not `before`",
            section.name
        );
        for case in CASES {
            assert!(
                messages
                    .iter()
                    .any(|message| message.starts_with(&format!("{case} "))),
                "the {} section never said {case}",
                section.name
            );
        }
    }

    // Exactly one section of each kind, and the names say which.
    assert_eq!(
        sections
            .iter()
            .filter(|s| s.module == "none")
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        vec!["no-module"]
    );
    assert_eq!(
        sections
            .iter()
            .filter(|s| s.ossl == "AllowOSFunctions = false")
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        vec!["switch-off"]
    );
    assert_eq!(
        sections.iter().filter(|s| s.is_stopped()).count(),
        1,
        "more than one section was stopped, and the gate evidence is the one that was"
    );
}

/// Every section rez's with its own asset key, the nine distinct, and the key the
/// recording carries is the one its section slot gives.
#[test]
fn every_section_rezzed_with_its_own_asset_key() {
    let sections = recording();
    let mut seen = BTreeSet::new();
    for (index, section) in sections.iter().enumerate() {
        let expected = format!("{ASSET_PREFIX}{:04}", index + 1);
        assert_eq!(
            Uuid::parse_str(&section.asset)
                .expect("the asset is a uuid")
                .to_string(),
            expected,
            "the {} section rez'd with another section's key",
            section.name
        );
        assert!(
            seen.insert(section.asset.clone()),
            "two sections share an asset key, so the loader's cache would serve one to the other"
        );
    }
    assert_eq!(seen.len(), SECTIONS.len(), "the nine keys are not nine");
}

/// `no-module`: the pin's `?? -1f` reaches each body's `f < 0` test, so the three
/// no-environment literals are the answers and the script kept running. Ferroan's
/// half is `None` and not a zero, which is the difference this test is about: a
/// region with no environment module answers the pin's literals, and the sentinel
/// that says so never reaches the file.
#[test]
fn a_missing_module_answers_the_pins_three_literals() {
    let sections = recording();
    let section = sections
        .iter()
        .find(|s| s.name == "no-module")
        .expect("the recording carries no no-module section");
    assert_eq!(section.module, "none", "the section installs a module");
    assert_eq!(
        section.region_day_length, None,
        "a section with no module carries a day length"
    );
    assert_eq!(
        section.region_day_offset, None,
        "a section with no module carries a day offset"
    );
    assert_eq!(
        section.frozen_target, None,
        "a section with no module froze a clock"
    );
    assert!(
        section.clock.is_none(),
        "a section with no module carries a clock line"
    );
    assert!(
        !section.is_stopped(),
        "the gate stopped a section whose switch shipped"
    );
    assert_eq!(section.state, "Waiting");

    // The sentinel is the pin's and it is what `None` stands for: the two answer the
    // same six readings, so the file's literals cannot have come from a Ferroan
    // zero, which the pin renders as a full day rather than as no environment.
    assert_eq!(
        apparent_time_seconds(Some(NO_ENVIRONMENT_DAY_FRACTION)).to_bits(),
        apparent_time_seconds(None).to_bits(),
        "the sentinel and None do not answer the same seconds"
    );
    for (case, format24) in STRING_CASES {
        assert_eq!(
            text(apparent_time_string(
                Some(NO_ENVIRONMENT_DAY_FRACTION),
                format24
            )),
            text(apparent_time_string(None, format24)),
            "the sentinel and None do not answer the same {case}"
        );
    }
    assert_eq!(
        apparent_time_seconds(None),
        0.0,
        "no module is not a reading"
    );

    let fraction = section.fraction();
    assert_eq!(
        fraction, None,
        "the no-module fraction is the pin's sentinel and not a reading"
    );
    for case in ["t", "rt"] {
        assert_eq!(
            exact_text(&section.said(case)).to_bits(),
            apparent_time_seconds(fraction).to_bits(),
            "osGet{case} answered something else over no module"
        );
        assert_eq!(
            exact_text(&section.said(case)),
            0.0,
            "the float name is not the pin's zero"
        );
    }
    for (case, format24) in STRING_CASES {
        assert_eq!(
            section.said(case).as_bytes(),
            apparent_time_string(fraction, format24).as_slice(),
            "the {case} reading is not the pin's for no module"
        );
    }
    // The three literals, spelled out so the file's own bytes are the claim.
    assert_eq!(section.said("ts24"), "00:00:00");
    assert_eq!(section.said("ts12"), "0:00:00 AM");
    assert_eq!(section.said("ts24"), section.said("tsneg"));
    assert_eq!(section.said("rts24"), section.said("rtsneg"));
    assert_eq!(section.said("ts12"), section.said("rts12"));
    assert_ne!(section.said("ts12"), section.said("ts24"));
}

/// The eight readings of every frozen section, over the fraction the pin's own
/// module answered there. This is the row's evidence: the pin's script said these
/// lines and Ferroan's arithmetic answers the same lines.
#[test]
fn every_frozen_section_answers_the_pins_arithmetic_at_its_target() {
    let sections = recording();
    let mut compared = 0;
    for section in &sections {
        if section.clock.is_none() || section.is_stopped() {
            continue;
        }
        let fraction = section.fraction();
        let recorded = section
            .clock
            .expect("a section with no clock was skipped above");
        assert_eq!(
            fraction.map(f32::to_bits),
            Some(recorded.target.to_bits()),
            "the {} section's frozen target is not the fraction its clock line carries",
            section.name
        );
        // The two float names are the pin's one line each (14127 and 14131), and
        // the region pair is that line again.
        for case in ["t", "rt"] {
            assert_eq!(
                exact_text(&section.said(case)).to_bits(),
                apparent_time_seconds(fraction).to_bits(),
                "the {} section's {case} reading is not the pin's arithmetic over its target",
                section.name
            );
        }
        for (case, format24) in STRING_CASES {
            assert_eq!(
                section.said(case).as_bytes(),
                apparent_time_string(fraction, format24).as_slice(),
                "the {} section's {case} reading is not the pin's arithmetic over its target",
                section.name
            );
        }
        // `format24 != 0` and not `> 0`: a negative argument asks for the 24-hour
        // form, so the negative and the one are the same string and the zero is not.
        assert_eq!(
            section.said("ts24"),
            section.said("tsneg"),
            "a negative argument took the 12-hour form"
        );
        assert_eq!(section.said("rts24"), section.said("rtsneg"));
        assert_ne!(
            section.said("ts12"),
            section.said("ts24"),
            "the two forms are one string"
        );
        assert_ne!(section.said("rts12"), section.said("rts24"));
        // The region pair answers the non-region pair, bit for bit and byte for
        // byte: requirement (d), and the pin's own doc comment at 14130.
        assert_eq!(section.said("t"), section.said("rt"));
        assert_eq!(section.said("ts24"), section.said("rts24"));
        assert_eq!(section.said("ts12"), section.said("rts12"));
        compared += 1;
    }
    assert_eq!(
        compared, 6,
        "the recording does not carry six sections with an arithmetic answer"
    );
}

/// The window the rig recorded admits no other answer. Every instant between the
/// pin's own two clock reads answers the same `f32` through Ferroan's module, at
/// the recorded day length and offset, which is what makes the eight `said` lines
/// above reproducible bytes and not one instant's coincidence.
#[test]
fn the_recorded_window_admits_no_other_answer() {
    let sections = recording();
    let mut sampled = 0usize;
    for section in &sections {
        let Some(recorded) = section.clock else {
            continue;
        };
        let length = section
            .region_day_length
            .expect("a frozen section carries a region day length");
        // The offset the rig solved, read off the masked `clock ` line and not
        // derived from the target: a frozen section carries no plain offset line,
        // and deriving one here would have this guard check the target against
        // itself and pass whatever the rig had actually installed.
        let offset = recorded.day_offset;
        assert_eq!(
            length, FROZEN_DAY_LENGTH,
            "the {} section rigged another day length",
            section.name
        );
        let environment = day_environment(length, offset);
        let module = section.module();
        let span = recorded.after - recorded.before;
        assert!(
            span < 60.0,
            "the {} section's window is {span} seconds wide, which is not the milliseconds a \
             rez and a pump cost",
            section.name
        );
        let answer = module.get_day_fraction_time(&environment, recorded.before);
        assert_eq!(
            answer.to_bits(),
            recorded.target.to_bits(),
            "Ferroan's module does not answer the recorded target at the instant before the run"
        );
        for step in 0..=64u32 {
            let now = recorded.before + span * f64::from(step) / 64.0;
            let now_answer = module.get_day_fraction_time(&environment, now);
            assert_eq!(
                now_answer.to_bits(),
                answer.to_bits(),
                "the {} section's window admits another answer at {now}",
                section.name
            );
            sampled += 1;
        }
        assert_eq!(
            module
                .get_day_fraction_time(&environment, recorded.after)
                .to_bits(),
            answer.to_bits(),
            "Ferroan's module does not answer the recorded target at the instant after the run"
        );
        sampled += 1;
    }
    assert!(
        sampled >= 64 * 7,
        "the replay sampled {sampled} instants over seven windows"
    );
}

/// `zero-day-length`: `((now + offset) % 0) / 0` is NaN for every finite `now`,
/// the clamp answers its maximum, and so the four names answer a full day at every
/// instant. The section carries no frozen target and no clock line, and this is the
/// witness for the clamp's NaN arm that no citation in the tree can be.
#[test]
fn a_zero_day_length_is_the_clamped_maximum_at_every_instant() {
    let sections = recording();
    let section = sections
        .iter()
        .find(|s| s.name == "zero-day-length")
        .expect("the recording carries no zero-day-length section");
    assert_eq!(section.region_day_length, Some(0));
    assert_eq!(section.region_day_offset, Some(0));
    assert_eq!(
        section.frozen_target, None,
        "the section froze a clock it cannot hold"
    );
    assert!(
        section.clock.is_none(),
        "a day length of zero carries no instant"
    );
    assert_eq!(
        section.midnight_reach, "",
        "a section that is not midnight discloses midnight"
    );
    assert_eq!(section.parcel_fraction, None);

    // A spread of instants, all finite, all answering the maximum. `0.0 % 0.0` is
    // NaN like every other, and `SPREAD`'s last entry is an instant the rig can
    // never reach; a getter that divided where it should have taken the remainder
    // answers a second number here.
    let environment = day_environment(0, 0);
    let module = section.module();
    let mut answers = BTreeSet::new();
    for now in SPREAD {
        assert!(
            now.is_finite(),
            "a non-finite instant is not the pin's clock"
        );
        answers.insert(module.get_day_fraction_time(&environment, now).to_bits());
    }
    assert_eq!(answers.len(), 1, "a zero day length answers two fractions");
    let fraction = section.fraction();
    assert_eq!(
        fraction.map(f32::to_bits),
        Some(1.0f32.to_bits()),
        "a zero day length is not the clamp's maximum"
    );

    for case in ["t", "rt"] {
        assert_eq!(
            exact_text(&section.said(case)).to_bits(),
            86400.0f32.to_bits(),
            "the {case} reading of a full day is not 86400"
        );
        assert_eq!(
            exact_text(&section.said(case)).to_bits(),
            apparent_time_seconds(fraction).to_bits(),
            "the {case} reading is not Ferroan's arithmetic over the maximum"
        );
    }
    for (case, format24) in STRING_CASES {
        assert_eq!(
            section.said(case).as_bytes(),
            apparent_time_string(fraction, format24).as_slice(),
            "the {case} reading is not the pin's over a full day"
        );
    }
    assert_eq!(
        section.said("ts24"),
        "24:00:00",
        "a full day is hour 24 in the file, and the pin's `00` hour field does not wrap it to 00"
    );
    assert_eq!(section.said("rts24"), "24:00:00");
    assert_eq!(
        section.said("ts12"),
        "12:00:00 PM",
        "hour 24 is the 12-hour form's noon, and 12:00:00 AM is midnight"
    );
    assert_eq!(section.said("ts12"), section.said("rts12"));
    assert_eq!(section.said("ts24"), section.said("tsneg"));
}

/// `parcel-ignored`, requirement (d) at the pin: a second environment frozen at a
/// quarter day beside the region's noon, and all four names answer the region's.
/// The parcel's own fraction is recorded so the split is in the file and not only
/// in the rig, and the section requires the two to differ — a recording where they
/// did not would prove nothing.
#[test]
fn the_region_answers_when_a_parcel_environment_sits_beside_it() {
    let sections = recording();
    let section = sections
        .iter()
        .find(|s| s.name == "parcel-ignored")
        .expect("the recording carries no parcel-ignored section");
    let parcel_fraction = section
        .parcel_fraction
        .expect("the section records no parcel fraction, so its split is not in the file");
    assert_eq!(
        parcel_fraction.to_bits(),
        0.25f32.to_bits(),
        "the parcel is not frozen at a quarter day"
    );
    assert_eq!(section.parcel_day_length, Some(FROZEN_DAY_LENGTH));
    let region = section
        .frozen_target
        .expect("the section froze no region clock");
    assert_eq!(section.region_day_length, Some(FROZEN_DAY_LENGTH));
    assert_ne!(
        parcel_fraction.to_bits(),
        region.to_bits(),
        "the parcel and the region answer one fraction, so the section shows no split"
    );

    // The four names answer the region's, and Ferroan's arithmetic over the
    // region's target gives the same eight lines the script said.
    let fraction = Some(region);
    for case in ["t", "rt"] {
        assert_eq!(
            exact_text(&section.said(case)).to_bits(),
            apparent_time_seconds(fraction).to_bits(),
            "a name read the parcel's day and not the region's"
        );
    }
    assert_eq!(
        section.said("ts24"),
        "12:00:00",
        "the region string is not the region's noon"
    );
    for (case, format24) in STRING_CASES {
        assert_eq!(
            section.said(case).as_bytes(),
            apparent_time_string(fraction, format24).as_slice(),
            "the {case} reading took the parcel's day"
        );
    }
    // The two strings a name that read the calling part's parcel would answer, both
    // written out rather than taken from the region's fraction: the quarter day is
    // six in the morning, and the 12-hour form does not pad the hour above twelve
    // (`ossl_time_to_string` formats `{h}` and not `{h:02}`), so it is `6:00:00 AM`
    // and not `06:00:00 AM`. Neither is what the file carries.
    let parcel_24 = text(apparent_time_string(Some(parcel_fraction), true));
    let parcel_12 = text(apparent_time_string(Some(parcel_fraction), false));
    assert_eq!(
        parcel_24, "06:00:00",
        "the quarter day is not six in the morning"
    );
    assert_eq!(
        parcel_12, "6:00:00 AM",
        "the quarter day's 12-hour form is padded"
    );
    assert_ne!(section.said("ts24"), parcel_24);
    assert_ne!(section.said("ts12"), parcel_12);
    assert_ne!(section.said("ts12"), "06:00:00 AM");
    assert_eq!(
        section.said("ts12"),
        "12:00:00 PM",
        "the 12-hour reading is not the region's noon, which is the one hour the pin \
         spells with a leading twelve and the word PM"
    );
}

/// The five fixed clocks the rig freezes, each at the target the section recorded:
/// midnight through the clamp's lower arm, the two exact halves through hours the
/// 12-hour form spells asymmetrically, and the one just under a full minute through
/// the truncation that separates it from a rounding implementation. The row asks
/// for three fixed clocks with the pin's environment module and names none of them
/// — `TASKS.md`'s P4.G23.2 row and the stage-2 plan's section of that name both
/// say "each at three fixed clocks" — so five is the rig's own choice and a
/// superset of the three, not a reading of a list the row gives.
#[test]
fn the_five_fixed_clocks_answer_what_the_row_asks_of_them() {
    let sections = recording();
    let by_name = |name: &str| {
        sections
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("the recording carries no {name} section"))
    };

    let midnight = by_name("clock-midnight");
    assert_eq!(
        midnight.frozen_target.map(f32::to_bits),
        Some(0.0f32.to_bits())
    );
    assert_eq!(
        midnight.midnight_reach, "negative-remainder-clamped-to-zero",
        "the midnight section does not name the mechanism it reached zero through"
    );
    assert_eq!(midnight.midnight_margin, Some(300));
    assert_eq!(midnight.said("ts24"), "00:00:00");
    assert_eq!(
        midnight.said("ts12"),
        "0:00:00 AM",
        "hour 0 is midnight, and the 12-hour form does not carry it to 12"
    );
    assert_eq!(exact_text(&midnight.said("t")), 0.0);

    let before_noon = by_name("clock-before-noon");
    assert_eq!(
        before_noon.frozen_target.map(f32::to_bits),
        Some(0.479f32.to_bits())
    );
    assert_eq!(before_noon.midnight_reach, "");
    assert_eq!(before_noon.midnight_margin, None);
    // 0.479 of a day is 11.496 hours, so the hour field is 11 in both forms and
    // the minutes and seconds are whatever the truncation leaves: the claim here is
    // the hour, and the two fields below it are the other test's.
    assert!(before_noon.said("ts24").starts_with("11:"));
    assert!(before_noon.said("ts12").starts_with("11:"));
    assert_eq!(exact_text(&before_noon.said("t")), 86400.0f32 * 0.479f32);

    let noon = by_name("clock-noon");
    assert_eq!(noon.frozen_target.map(f32::to_bits), Some(0.5f32.to_bits()));
    assert_eq!(exact_text(&noon.said("t")), 43200.0f32);
    assert_eq!(noon.said("ts24"), "12:00:00");
    assert_eq!(noon.said("ts12"), "12:00:00 PM");

    let afternoon = by_name("clock-afternoon");
    assert_eq!(
        afternoon.frozen_target.map(f32::to_bits),
        Some(0.75f32.to_bits())
    );
    assert_eq!(exact_text(&afternoon.said("t")), 64800.0f32);
    assert_eq!(afternoon.said("ts24"), "18:00:00");
    // The 12-hour form is unpadded above the hour, so 18 answers `6`, not `06`.
    assert_eq!(afternoon.said("ts12"), "6:00:00 PM");

    // The row's requirement (a): a time close to a full minute shows the difference
    // between truncating and rounding. `24f * 0.49999997f` is 11.999999046, whose
    // minutes field is 59.999943 and whose seconds field is 59.996567, so all three
    // truncate and the answer is `11:59:59`; a rounding implementation carries the
    // minutes to 60 and reaches `12:00:00`. The minutes field is fifteen `f32` ulps
    // below 60, so no order of operations turns it over.
    let under = by_name("clock-just-under-a-minute");
    assert_eq!(
        under.frozen_target.map(f32::to_bits),
        Some(0.49999997f32.to_bits())
    );
    // The rendering's own input, `24f * f`: 11.999999046, whose minutes field is
    // 59.999943 and whose seconds field is 59.996567. The seconds name is the same
    // fraction over `86400f` and not over 24, so the two are separate assertions.
    let hours = 24.0f32 * 0.49999997f32;
    assert!(hours < 12.0, "the hours field is not below twelve");
    assert_eq!(
        12.0f32 - hours,
        2.0f32.powi(-20),
        "the product is not exactly one `f32` ulp below twelve, which is what makes the \
         truncation a fact of the type and not a near-miss of the order"
    );
    assert_eq!(
        under.said("ts24"),
        "11:59:59",
        "a rounding implementation answered 12:00:00"
    );
    assert_eq!(under.said("ts12"), "11:59:59 AM");
    assert_ne!(under.said("ts24"), "12:00:00");
    assert_eq!(
        exact_text(&under.said("t")).to_bits(),
        (86400.0f32 * 0.49999997f32).to_bits()
    );

    for section in [&midnight, &before_noon, &noon, &afternoon, &under] {
        assert_eq!(section.said("ts24"), section.said("tsneg"));
        assert_eq!(section.said("rts24"), section.said("rtsneg"));
        assert_eq!(section.said("ts12"), section.said("rts12"));
        assert_eq!(section.said("ts24"), section.said("rts24"));
    }
}

/// `switch-off`: the master switch alone, the bare `OsslCheck()` (11747) and no
/// threat level, so the first name stops the script and the section carries the
/// pin's refusal and no reading. Ferroan's side of the gate is the binding
/// marker's own — the four carry no `gate=` key, which is Q530's shape for a bare
/// check — and `src/frame/tests/apparent_time_replay.rs` drives the handlers; what
/// this file owes is that the recording holds a refusal and not a number, so the
/// replay cannot be read as evidence of an arithmetic answer it never recorded.
#[test]
fn the_switch_off_section_is_a_refusal_and_carries_no_reading() {
    let sections = recording();
    let section = sections
        .iter()
        .find(|s| s.name == "switch-off")
        .expect("the recording carries no switch-off section");
    assert_eq!(
        section.ossl, "AllowOSFunctions = false",
        "the section did not turn the switch off"
    );
    assert_eq!(
        section.module, "installed",
        "the gate is only evidence where a module exists"
    );
    assert!(section.is_stopped(), "the gate did not stop the script");
    assert!(
        section.status.contains("RunState=Killed"),
        "the stopped script's status is {}",
        section.status
    );
    assert!(
        section.status.contains("GeneralEnable=False"),
        "the stopped script's status is {}",
        section.status
    );
    // The script's own lines and the engine's shout are two records of one run and
    // the split between them is the pin's: `llSay(0, …)` is the script
    // (`ApparentTime.cs` 198-201) and `ShoutError` is the engine's, on
    // `DEBUG_CHANNEL` (`LSLSystemAPI.cs` 658-663). This test read every `said` line
    // in the section as `before` until the recording existed, and that was wrong in
    // the direction that matters — it took the engine's refusal for a line the
    // script said, and so could not tell a kill at a name from a kill before the
    // script ran at all.
    let script = section.messages_on(0);
    let engine = section.messages_on(DEBUG_CHANNEL);
    assert_eq!(
        section.said.len(),
        script.len() + engine.len(),
        "the killed section carries a said line on a channel that is neither the script's nor the engine's debug channel"
    );
    assert_eq!(
        script.len(),
        1,
        "the killed section said {} lines on channel 0 and `before` is one of them, so the gate stopped the script at a name and not before it ran at all",
        script.len()
    );
    assert_eq!(
        script[0], BEFORE,
        "the killed section's line on channel 0 is not `before`"
    );
    assert_eq!(
        engine.len(),
        1,
        "the killed section carries {} engine shout{} on the debug channel and the gate raises one stop: a `said` line is compared byte for byte, so a second one is a second recording and not a second copy of the first",
        engine.len(),
        if engine.len() == 1 { "" } else { "s" }
    );
    // The shout is the pin's own text and it names this section's item. `ShoutError`
    // (`LSLSystemAPI.cs` 658-663) prefixes "Script error: " and caps the bytes;
    // `PhloxExecutionScheduler.cs` 3475 fills the rest from the script's own asset
    // id and the exception's message. Rebuilding it from the section's own `asset`
    // line and the `terminated=` field of its own `status` line is what makes those
    // two records evidence of one run and not of two: a shout about another
    // section's item, or a termination the status does not carry, fails here.
    let terminated = section
        .status
        .split_once("terminated=")
        .unwrap_or_else(|| {
            panic!(
                "the {} section's status carries no terminated field",
                section.name
            )
        })
        .1;
    assert_eq!(
        engine[0],
        format!(
            "Script error: Script {} encountered a problem and was stopped: {terminated}",
            section.asset
        ),
        "the debug-channel line is not the pin's stop shout for this section's own item"
    );
    // No case reading on either channel. The engine's shout cannot carry one and
    // saying so over both is the stronger of the two claims.
    let messages = section.messages();
    for case in CASES {
        assert!(
            !messages
                .iter()
                .any(|message| message.starts_with(&format!("{case} "))),
            "the killed section carries a {case} reading, so the gate did not stop the first name"
        );
    }
    // The rig's frozen region is still recorded, because the section froze one and
    // the gate sits in front of the read: the clock never came to it.
    assert_eq!(section.frozen_target, Some(0.5f32));
    assert_eq!(section.region_day_length, Some(FROZEN_DAY_LENGTH));
    assert!(
        section.clock.is_some(),
        "the section froze a clock and recorded no instant"
    );
    assert_eq!(section.parcel_fraction, None);
}

/// The exact-text decoder on the five shapes the LSL side's `F` writes, including
/// the two zeros and the three it does not spell as a significand and a power, and
/// on every value the recording carries round-tripped through the renderer above.
#[test]
fn the_exact_text_decoder_reads_the_five_shapes_the_lsl_side_writes() {
    assert_eq!(exact_text("+10485760p-21").to_bits(), 5.0f32.to_bits());
    assert_eq!(exact_text("+0").to_bits(), 0.0f32.to_bits());
    assert_eq!(exact_text("-0").to_bits(), (-0.0f32).to_bits());
    assert!(exact_text("nan").is_nan());
    assert_eq!(exact_text("+inf"), f32::INFINITY);
    assert_eq!(exact_text("-inf"), f32::NEG_INFINITY);
    // The two zeros differ in sign and the decoder keeps the difference, which is
    // why the replay compares bits and not values.
    assert_ne!(exact_text("+0").to_bits(), exact_text("-0").to_bits());

    for value in [
        0.0f32,
        0.479,
        0.5,
        0.75,
        0.49999997,
        1.0,
        86400.0,
        43200.0,
        64800.0,
        -0.25,
        f32::MIN_POSITIVE,
        11.999999,
    ] {
        let rendered = render_exact(value);
        assert_eq!(
            exact_text(&rendered).to_bits(),
            value.to_bits(),
            "{value} did not survive its own rendering as {rendered}"
        );
    }
    assert_eq!(
        render_exact(5.0),
        "+10485760p-21",
        "the decoder and the encoder disagree"
    );
    assert_eq!(render_exact(0.0), "+0");
    assert_eq!(render_exact(-0.0), "-0");
    assert_eq!(render_exact(f32::NAN), "nan");
}
