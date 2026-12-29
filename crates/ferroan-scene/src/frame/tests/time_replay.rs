// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q510's Time row recording against the pin: `fixtures/script-oracle/time.txt`,
//! written by `tools/script-oracle` from a real Phlox engine on the
//! Tranquillity pin, replayed here on the Ferroan frame through the
//! region-start path — the entry the production region start runs and the
//! entry the bridge serves (D39: the frame owns the answers, and the script
//! thread blocks for each one while this frame thread answers).
//!
//! The recording holds seven sections: the frozen-clock script-time run (the
//! pin's `TotalRuntime` arithmetic, bit for bit, cross-checked against the
//! engine's own state at every step), the five wall-clock zone sections — the
//! Phlox key across both 2026 daylight changes, the YEngine key alone, both
//! keys with the Phlox one winning, UTC, and the unknown id's UTC fallback —
//! at the pin's `WallclockUtcNow` seam instants, and the four seam-less
//! getters, whose recording holds the tool's asserted verdicts.
//! The replay drives the same one script: the script-time steps on the
//! shared clock's frozen cell — the cell `ScriptThread::set_region_clock`
//! writes, which the frame's answers read — the wall cases on the frame's
//! two zone keys and the verification cell, and the getters on the injected
//! instant 2026-03-08T10:00:00.250Z against the probe's exact answers — the
//! probe is committed: `tools/time-oracle`, its recording
//! `fixtures/time-row/measurements.txt`.
//!
//! Every said line is compared byte for byte: an answer one ulp off, a zone
//! read in the wrong offset, a truncation taken where the pin keeps the
//! fraction or kept where the pin truncates, a reset that answers the span
//! after it, all fail the compare by name. The script-time section also
//! compares the shared run-time state against the recording's engine-read
//! lines — Ferroan's marks against the pin's `RuntimeState` at every step.
//! The live getter values the pin's run said are the clock's and not
//! recorded; the replay's are the injected instant's and are the probe's
//! literals, the Q567 local-time precedent's other half.

use super::*;
use ferroan_scripting::{RegionNote, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const TIME_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a sink note or a frame answer.
const TIME_WAIT: Duration = Duration::from_secs(30);

/// The recorded part and item of the replay.
const TIME_ROOT_UUID: u128 = 0x510_0001;
const TIME_ITEM: u128 = 0x510_0011;

/// The frozen clock's base, nonzero as the timer replay's is: the run-time
/// mark goes in at it before the start, so the fresh script's first read is
/// exactly 0 and every step is an offset from the base.
const TIME_BASE_MS: u64 = 5_000;

/// The two local ids the rez-entry test rezzes under, in this row's numbering.
/// A rez's id is the part's local id the pin's `TriggerRezScript` posts, and
/// the second run is what shows the map not accumulating: the first id is
/// still gone after the second run returns.
const TIME_REZ_FIRST: u64 = 510_002;
const TIME_REZ_SECOND: u64 = 510_003;

/// The drive's channel, name and key, as the timer replay's are.
const TIME_CHANNEL: i32 = 7;
const TIME_DRIVER: &[u8] = b"tester";
const TIME_DRIVER_KEY: [u8; 16] = [0x74; 16];

/// The script every section runs — the recording's own, by hash.
const TIME_SCRIPT: &[u8] = include_bytes!("../../../../../fixtures/script-oracle/time.lsl");

/// The script-time steps, mirroring the recording's runner: the clock's
/// move in milliseconds, the drive line, and the said line's prefix. The
/// deltas are the pin's run's: 2500 to the first read, the get-and-reset at
/// the same reading, the reset, then 750, the 90061 ms span from it, the
/// 16779717 ms and 17779717 ms spans the probe measured.
const TIME_STEPS: [(u64, &[u8], &str); 10] = [
    (2500, b"r", "read "),
    (0, b"g", "gar "),
    (0, b"r", "read "),
    (0, b"x", "reset"),
    (0, b"r", "read "),
    (750, b"r", "read "),
    (89311, b"r", "read "),
    (16689656, b"r", "read "),
    (1000000, b"g", "gar "),
    (0, b"r", "read "),
];

/// The wall cases in drive order: the name the drive carries and the seam's
/// instant in Unix nanos — the recording's own instants, as `Time.cs` sets
/// them on the pin's `WallclockUtcNow` and the probe measured. The values
/// each zone answers are the recording's said lines: the replay compares
/// those byte for byte and never re-derives them.
const WALL_CASES: [(&str, i64); 10] = [
    ("w1", 1_772_963_999_000_000_000),  // 2026-03-08T09:59:59Z
    ("w2", 1_772_964_000_000_000_000),  // 2026-03-08T10:00:00Z, the jump
    ("w3", 1_793_523_599_000_000_000),  // 2026-11-01T08:59:59Z
    ("w4", 1_793_523_600_000_000_000),  // 2026-11-01T09:00:00Z, the fall-back
    ("w5", 1_793_527_199_000_000_000),  // 2026-11-01T09:59:59Z
    ("w6", 1_768_505_445_500_000_000),  // 2026-01-15T19:30:45.5Z, the fraction
    ("w7", 1_784_143_845_000_000_000),  // 2026-07-15T19:30:45Z
    ("w8", 1_784_098_800_000_000_000),  // 2026-07-15T07:00:00Z, midnight
    ("w9", 1_784_098_799_999_000_000),  // 2026-07-15T06:59:59.999Z, the day's last ms
    ("w10", 1_772_963_999_750_000_000), // 2026-03-08T09:59:59.750Z
];

/// The getters section's injected instant: 2026-03-08T10:00:00.250Z, the
/// probe's, in Unix nanos.
const GETTERS_NANOS: i64 = 1_772_964_000_250_000_000;

/// The getters section's answers at that instant. The recording holds no
/// values for these four — its section carries the tool's five `true` verdicts
/// and nothing else, because the pin has no seam to record them through:
/// `WallclockUtcNow` (`LSLSystemAPI.cs` 1886) feeds `llGetWallclock` alone and
/// the other four read `DateTime.UtcNow` themselves (1883, 1884, 1913, 1914),
/// so any text the tool wrote would be one host's clock at one instant. Each
/// literal below is therefore derived from the pin's own line at the injected
/// instant, and the line is named beside it so the derivation can be checked
/// against the pin's line alone; the committed recording's `wall` section
/// measures all four at the same instant on its `getters` line beside the
/// derivation:
///
/// - `GETTERS_TS` — `llGetTimestamp()` is `DateTime.UtcNow.ToString(
///   "yyyy-MM-ddTHH:mm:ss.ffffffZ")` (1884): the instant's date and time, `T`,
///   `hh:mm:ss`, six fractional digits and the literal `Z`. The injected
///   instant's fraction is 250000000 ns, so `.250000` — six digits, and the
///   truncation is what `wallclock.rs`'s
///   `the_six_fractional_digits_truncate_not_round` holds rather than rounds.
/// - `GETTERS_DATE` — `llGetDate()` is `…ToString("yyyy-MM-dd")` (1883): the
///   same instant's first ten characters.
/// - `GETTERS_GMT` — `llGetGMTclock()` is `(float)DateTime.UtcNow.TimeOfDay
///   .TotalSeconds` (1913): 10 h is 36000 s, plus the quarter second, so
///   36000.25 with **no** truncate — the fraction the wall clock drops. The
///   script says it through its own `F()` (`fixtures/script-oracle/time.lsl`),
///   which normalises the value into [1, 2) and prints its mantissa over
///   `p(e-23)`: 36000.25 sits at e = 15 and spells 9216064 × 2^-8, so the
///   literal `+9216064p-8` is that value and not a rounding of it.
/// - `GETTERS_UNIX` — `llGetUnixTime()` is `(int)DateTimeOffset.UtcNow
///   .ToUnixTimeSeconds()` (1914): the instant's own whole seconds,
///   1772964000, the nanos above without their quarter.
/// - `GETTERS_ENTRY` — not a getter: the frozen start's fresh run time, which
///   is exactly 0 because the pin builds a state with the clock's reading
///   (`RuntimeState.cs` 403).
///
/// The probe measured the two things those lines do not spell — that the
/// sixth fractional digit truncates rather than rounds, and the GMT fraction's
/// bits — and it is committed (`tools/time-oracle`): the recording's
/// `truncate` section carries the truncation and its `getters` line the GMT
/// fraction at this instant (36000.25 at bits `470ca040`), and
/// `docs/found/Q510.md` records the round; the recording's
/// verdict lines are what the tool asserted at the pin, and the replay
/// re-checks the shape and the order they name below.
const GETTERS_TS: &str = "live-ts 2026-03-08T10:00:00.250000Z";
const GETTERS_DATE: &str = "live-date 2026-03-08";
const GETTERS_GMT: &str = "live-gmt +9216064p-8";
const GETTERS_UNIX: &str = "live-unix 1772964000";
const GETTERS_ENTRY: &str = "entry +0";

/// One recorded section: its name, its said bytes in order, the engine-read
/// floats the script-time section carries, the verdicts the getters section
/// carries, its two zone lines and its queue.
struct TimeSection {
    name: String,
    says: Vec<Vec<u8>>,
    engine_reads: Vec<f32>,
    verdicts: Vec<(String, String)>,
    zone: Option<String>,
    zone_yengine: Option<String>,
    queue: Option<usize>,
}

/// The recording and its ties: the digest, the pin, the engine, the script
/// hash every section carries, the section order, and the shapes the tool's
/// run asserted before it recorded.
struct TimeRecording {
    sections: Vec<TimeSection>,
}

impl TimeRecording {
    fn section(&self, name: &str) -> &TimeSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn time_recording() -> TimeRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/time.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/time.sha256");
    assert_eq!(
        time_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script_hash = time_sha256(TIME_SCRIPT);

    let mut sections: Vec<TimeSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(TIME_PIN),
                    "time.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(TimeSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    engine_reads: Vec::new(),
                    verdicts: Vec::new(),
                    zone: None,
                    zone_yengine: None,
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "time.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "a time.txt section is not the recording of time.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("zone") => {
                let zone = words
                    .next()
                    .unwrap_or_else(|| panic!("a zone line has no id"));
                assert!(words.next().is_none(), "a zone line has extra words");
                current_time_section(&mut sections).zone = Some(zone.to_owned());
            }
            Some("zone-yengine") => {
                let zone = words
                    .next()
                    .unwrap_or_else(|| panic!("a zone-yengine line has no id"));
                assert!(
                    words.next().is_none(),
                    "a zone-yengine line has extra words"
                );
                current_time_section(&mut sections).zone_yengine = Some(zone.to_owned());
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = time_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_time_section(&mut sections).says.push(bytes);
            }
            Some("engine-read") => {
                let value = words.next().expect("an engine-read line has no value");
                assert!(
                    words.next().is_none(),
                    "an engine-read line has extra words"
                );
                // The value parses as the float the engine held: the R
                // spelling round-trips, so the bits settle here too.
                let parsed: f32 = value.parse().unwrap_or_else(|error| {
                    panic!("the engine-read {value} is not a float: {error}")
                });
                current_time_section(&mut sections)
                    .engine_reads
                    .push(parsed);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_time_section(&mut sections).queue = Some(count);
            }
            Some(other) if other.starts_with("live-") => {
                // The getters section's verdict lines: the tool asserted
                // them before it recorded, so every one holds `true`.
                let verdict = words
                    .next()
                    .unwrap_or_else(|| panic!("a verdict line has no value"));
                assert!(words.next().is_none(), "a verdict line has extra words");
                assert_eq!(verdict, "true", "the recorded verdict {other} is not true");
                current_time_section(&mut sections)
                    .verdicts
                    .push((other.to_owned(), verdict.to_owned()));
            }
            _ => panic!("unknown line in time.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "script-time",
            "wallclock-pacific",
            "wallclock-yengine",
            "wallclock-both",
            "wallclock-utc",
            "wallclock-unknown",
            "wall-getters",
        ],
        "the recording's sections are not the seven the row records"
    );
    for section in &sections {
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        assert!(
            !section.says.is_empty() || section.name == "wall-getters",
            "the {} section recorded nothing",
            section.name
        );
    }
    assert_eq!(
        sections[0].engine_reads.len(),
        11,
        "the script-time section carries {} engine reads, not the entry's and ten steps'",
        sections[0].engine_reads.len()
    );
    // Both keys each section configured, in the pin's read order: [InWorldz.Phlox]'s
    // first, [YEngine]'s second, the text `none` where the run set no key and no
    // line at all where the section is not a zone section. The five wall sections
    // are the five shapes the pin resolves between: the Phlox key, the YEngine key
    // alone, both keys with the Phlox one winning, no key, and an unknown id.
    let zones: Vec<(Option<&str>, Option<&str>)> = sections
        .iter()
        .map(|s| (s.zone.as_deref(), s.zone_yengine.as_deref()))
        .collect();
    assert_eq!(
        zones,
        [
            (None, None),
            (Some("America/Los_Angeles"), Some("none")),
            (Some("none"), Some("America/Los_Angeles")),
            (Some("America/Los_Angeles"), Some("Asia/Tokyo")),
            (Some("none"), Some("none")),
            (Some("Not/AZone-Q510"), Some("none")),
            (None, None),
        ],
        "the zone lines are not the five shapes the run configured"
    );
    let getters = sections
        .iter()
        .find(|section| section.name == "wall-getters")
        .expect("the section order above holds a getters section");
    assert_eq!(
        getters.verdicts.len(),
        5,
        "the getters section carries {} verdicts, not five",
        getters.verdicts.len()
    );
    TimeRecording { sections }
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_time_section(sections: &mut [TimeSection]) -> &mut TimeSection {
    sections
        .last_mut()
        .expect("a time.txt line before any section")
}

fn time_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn time_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// One stored part for the replay: a blank part with the replay's uuid,
/// holding one running LSL item — the start's own re-read requires it.
fn time_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(TIME_ROOT_UUID);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(TIME_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The region ini the frame opens on: the startup keys the probes' frames
/// carry, and — when the section names them — the zones the pin's
/// `WallclockTimeZone` reads (`GetWallclockTimeZone` from `[InWorldz.Phlox]`,
/// else the same key from `[YEngine]`, LSLSystemAPI.cs 1895-1910).
fn zone_config(zone: Option<&str>, yengine_zone: Option<&str>) -> Config {
    let mut text = String::from(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n",
    );
    // One `[InWorldz.Phlox]` section, written once and before the key below: a
    // repeated section removes the earlier one
    // (`crates/ferroan-config/src/parse.rs` 83-95), so a second section
    // carrying `GetWallclockTimeZone` would drop `ChatThrottle` with it and
    // this replay would run the pin's default rather than the workspace's
    // shared test set-up (`crate::frame::default_jolt_config`).
    text.push_str("\n[InWorldz.Phlox]\nChatThrottle = false\n");
    if let Some(zone) = zone {
        text.push_str("GetWallclockTimeZone = ");
        text.push_str(zone);
        text.push('\n');
    }
    // The pin's second key, in its own section (`LSLSystemAPI.cs` 1900-1905):
    // [InWorldz.Phlox]'s when it holds the key, else [YEngine]'s, else UTC. A
    // section carrying only this key is inert otherwise, as the pin's own
    // `YEngineSettingAloneIsFollowed` relies on.
    if let Some(zone) = yengine_zone {
        text.push_str("\n[YEngine]\nGetWallclockTimeZone = ");
        text.push_str(zone);
        text.push('\n');
    }
    Config::parse(&text).unwrap()
}

/// A frame holding the replay's one part, on the given zone config.
fn time_frame(zone: Option<&str>, yengine_zone: Option<&str>) -> TerrainFrame {
    let groups = Arc::new(vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![time_part()],
    }]);
    TerrainFrame::with_object_settings(
        None,
        None,
        groups,
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        zone_config(zone, yengine_zone),
    )
    .unwrap()
}

/// The script thread's handle, as the replay drives it: the frozen-clock
/// seam and the posted listen events run on the thread, as the pin's
/// harness runs them.
fn time_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The region start of the replay item through the frame, frozen at the
/// base before it runs: the run-time mark goes in at the frozen reading, so
/// the fresh script's first read is exactly 0, as the pin's fresh
/// `RuntimeState` is (RuntimeState.cs 403). Returns the start's says and
/// the sink's channel.
fn start_time_script(frame: &TerrainFrame) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(TIME_ITEM),
        part_id: Uuid::from_u128(TIME_ROOT_UUID),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, TIME_SCRIPT, true, sink, shipped_layout())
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
    (says, rx)
}

/// The start's says split the way every recorder splits them: the four
/// live getter lines (the clock's — not the recording's) and the rest, which
/// is the entry line alone. The live lines' shape is asserted: the four
/// prefixes in order.
fn split_start_says(says: &[HostSay]) -> Vec<Vec<u8>> {
    let mut live = 0;
    let mut rest = Vec::new();
    for say in says {
        assert_eq!(say.channel, 0, "the start said on channel {}", say.channel);
        let text = String::from_utf8_lossy(&say.message);
        if text.starts_with("live-ts ") {
            assert_eq!(live, 0, "the live lines are out of order");
            live += 1;
        } else if text.starts_with("live-date ") {
            assert_eq!(live, 1, "the live lines are out of order");
            live += 1;
        } else if text.starts_with("live-gmt ") {
            assert_eq!(live, 2, "the live lines are out of order");
            live += 1;
        } else if text.starts_with("live-unix ") {
            assert_eq!(live, 3, "the live lines are out of order");
            live += 1;
        } else {
            assert_eq!(live, 4, "the entry line came before the live lines");
            rest.push(say.message.clone());
        }
    }
    assert_eq!(live, 4, "the start said {} live lines, not four", live);
    rest
}

/// One sink note's say: the channel-0 line the drive said, and nothing else
/// — a fault, a kill or a second say fails the replay by name. The event
/// trace rides the same sink and is not a say, so a `Ran` note is passed over
/// and the wait continues; a `Fault` or a `Killed` is the death this replay
/// does not expect outside the refusal test and fails here.
fn recv_say(rx: &mpsc::Receiver<RegionNote>, what: &str) -> HostSay {
    loop {
        match rx.recv_timeout(TIME_WAIT) {
            Ok(RegionNote::Says(says)) => {
                assert_eq!(says.len(), 1, "the {what} drive said {} lines", says.len());
                let say = &says[0];
                assert_eq!(
                    say.channel, 0,
                    "the {what} drive said on channel {}",
                    say.channel
                );
                return say.clone();
            }
            Ok(RegionNote::Ran(_)) => continue,
            Ok(other) => panic!("the {what} note is not a say: {other:?}"),
            Err(error) => panic!("no {what} say arrived: {error}"),
        }
    }
}

/// The start's note, drained. A region start is one drive, so its five says —
/// the four live getter lines and the entry — arrive as the one batch the sink
/// hands over, not as five notes: this checks the batch against the outcome's
/// own says, which is what the recording's lines are compared with. Every
/// later drive says one line and goes through [`recv_say`].
fn recv_start_note(rx: &mpsc::Receiver<RegionNote>, says: &[HostSay], what: &str) {
    match rx.recv_timeout(TIME_WAIT) {
        Ok(RegionNote::Says(noted)) => {
            assert_eq!(
                noted.len(),
                says.len(),
                "the {what} start's note carried {} says, not the outcome's {}",
                noted.len(),
                says.len()
            );
            for (a, b) in noted.iter().zip(says) {
                assert_eq!(a.channel, b.channel, "the {what} start's channels disagree");
                assert_eq!(
                    a.message,
                    b.message,
                    "the {what} start's note and the outcome disagree: {:?} vs {:?}",
                    String::from_utf8_lossy(&a.message),
                    String::from_utf8_lossy(&b.message)
                );
            }
        }
        Ok(other) => panic!("the {what} start's note is not a batch of says: {other:?}"),
        Err(error) => panic!("no {what} start note arrived: {error}"),
    }
}

/// The pump: freeze at the reading and drain, as the timer replay's does. A
/// capped drain would leave the comparison resting on a half-run session.
fn pump(thread: &ScriptThread, item: Uuid, now: u64) {
    let report = thread.set_region_clock(Some(now)).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread.session_state(item).unwrap().is_some(),
        "the session is not held at {now}"
    );
}

/// The shared run-time state at the session's mark, against the recording's
/// engine-read float: Ferroan's marks and the pin's `RuntimeState` are the
/// same bits at every step.
fn assert_runtime(thread: &ScriptThread, item: Uuid, want: f32, what: &str) {
    let got = thread
        .shared_runtime()
        .runtime_s(SessionId::Item(item))
        .unwrap_or_else(|| panic!("the {what} read found no run-time mark"));
    assert_eq!(
        got.to_bits(),
        want.to_bits(),
        "the {what} read: Ferroan holds {got:?}, the pin's engine held {want:?}"
    );
}

/// The script-time section: the frozen steps, the script's exact text and
/// the engine's state, step by step, against the recording.
#[test]
fn the_script_time_section_matches_the_phlox_recording() {
    let recording = time_recording();
    let section = recording.section("script-time");
    let frame = time_frame(None, None);
    let thread = time_thread(&frame);
    let item = Uuid::from_u128(TIME_ITEM);
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let (says, rx) = start_time_script(&frame);

    // The start's says: the four live lines and the entry, the recording's
    // first said line and first engine read.
    let start = split_start_says(&says);
    assert_eq!(
        start.len(),
        1,
        "the start said {} lines beyond the live four, not the entry",
        start.len()
    );
    assert_eq!(
        start[0],
        section.says[0],
        "the entry line: Ferroan says {:?}, the pin recorded {:?}",
        String::from_utf8_lossy(&start[0]),
        String::from_utf8_lossy(&section.says[0])
    );
    assert_runtime(&thread, item, section.engine_reads[0], "entry");
    recv_start_note(&rx, &says, "start");

    // The steps, in the pin's own order — move the clock, drive, pump. The
    // freeze has to come first here: the thread's loop runs due work before it
    // takes the next command (`thread.rs` 3210-3227), so a listen posted while
    // the cell still holds the previous reading runs at *that* reading, and the
    // pump that follows would find nothing left to run. The pin's harness has
    // no such window — its scheduler runs only when pumped — so the same three
    // statements read the same clock on both sides.
    let mut base = TIME_BASE_MS;
    for (step, &(delta, drive, prefix)) in TIME_STEPS.iter().enumerate() {
        base += delta;
        thread.set_region_clock(Some(base)).unwrap();
        thread
            .post_listen(item, TIME_CHANNEL, TIME_DRIVER, TIME_DRIVER_KEY, drive)
            .unwrap();
        pump(&thread, item, base);
        let said = recv_say(
            &rx,
            &format!("step {step} ({})", String::from_utf8_lossy(drive)),
        );
        assert!(
            String::from_utf8_lossy(&said.message).starts_with(prefix),
            "step {step} said {:?}, not a {prefix:?} line",
            String::from_utf8_lossy(&said.message)
        );
        let want = section.says.get(step + 1).unwrap_or_else(|| {
            panic!(
                "the recording holds {} says, not the entry's and ten steps'",
                section.says.len()
            )
        });
        assert_eq!(
            said.message,
            *want,
            "step {step}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&said.message),
            String::from_utf8_lossy(want)
        );
        assert_runtime(
            &thread,
            item,
            section.engine_reads[step + 1],
            &format!("step {step}"),
        );
    }
    // Nothing but the drives' own event traces arrives after the last step.
    // A drive hands its says before its ran events (`thread.rs` 1438-1439), so
    // every step leaves one `Ran` note queued behind the say this loop took;
    // the region's own delivery passes those over (frame.rs 12713), and the
    // recording carries no completion list to compare them against. The bound
    // is one per drive, so a thread that kept handing notes cannot spin here.
    let mut traces = 0;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(RegionNote::Ran(_)) => {
                traces += 1;
                assert!(
                    traces <= TIME_STEPS.len(),
                    "more than one event-trace note per drive arrived after the last step"
                );
            }
            Ok(other) => panic!("a {other:?} note arrived after the last step"),
            Err(_) => break,
        }
    }
}

/// The five wall-clock sections: each on its own frame and zone config — the
/// Phlox key, the YEngine key alone, both keys, no key and an unknown id —
/// the seam's instant injected per case, every said line the recording's.
/// The unknown section's lines are the UTC section's, the fallback's proof,
/// and the two second-key sections' are the Pacific section's, which is what
/// the pin's own `YEngineSettingAloneIsFollowed` and
/// `PhloxSettingWinsOverYEngine` assert (`WallclockTimeZoneTests.cs` 49-60).
/// Those two ties are properties of the recording, not the proof: the proof
/// is the byte compares in the loop, because a frame that read the second key
/// last, or not at all, answers Tokyo's or UTC's numbers where the recording
/// holds the Pacific ones and fails by name.
#[test]
fn the_wallclock_sections_match_the_phlox_recording() {
    let recording = time_recording();
    // (section, the [InWorldz.Phlox] key, the [YEngine] key)
    let zones = [
        (
            "wallclock-pacific",
            Some("America/Los_Angeles"),
            None::<&str>,
        ),
        ("wallclock-yengine", None, Some("America/Los_Angeles")),
        (
            "wallclock-both",
            Some("America/Los_Angeles"),
            Some("Asia/Tokyo"),
        ),
        ("wallclock-utc", None, None),
        ("wallclock-unknown", Some("Not/AZone-Q510"), None),
    ];
    let mut pacific_says: Option<Vec<Vec<u8>>> = None;
    let mut utc_says: Option<Vec<Vec<u8>>> = None;
    for (name, zone, yengine_zone) in zones {
        let section = recording.section(name);
        let frame = time_frame(zone, yengine_zone);
        let thread = time_thread(&frame);
        let item = Uuid::from_u128(TIME_ITEM);
        thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
        let (says, rx) = start_time_script(&frame);
        // The frozen start's entry line, as above.
        let start = split_start_says(&says);
        assert_eq!(start.len(), 1, "the {name} start said more than the entry");
        assert_eq!(
            start[0],
            b"entry +0".to_vec(),
            "the {name} section's entry is not the frozen start's 0"
        );
        // The start's five says arrive as one batch; drain it before the
        // first case, or the first case's receive meets it.
        recv_start_note(&rx, &says, &format!("{name} start"));
        let mut base = TIME_BASE_MS;
        for (case, &(case_name, nanos)) in WALL_CASES.iter().enumerate() {
            // The pin's seam: the fixed instant llGetWallclock reads. The
            // clock moves and the freeze lands before the drive, as in the
            // script-time section above; the wall answers read the seam, not
            // the frozen reading, so the order is unobservable here and kept
            // the same for one shape in the file.
            frame.set_wallclock_override(Some(nanos));
            base += 1000;
            thread.set_region_clock(Some(base)).unwrap();
            thread
                .post_listen(
                    item,
                    TIME_CHANNEL,
                    TIME_DRIVER,
                    TIME_DRIVER_KEY,
                    case_name.as_bytes(),
                )
                .unwrap();
            pump(&thread, item, base);
            let said = recv_say(&rx, &format!("{name} {case_name}"));
            let want = section.says.get(case).unwrap_or_else(|| {
                panic!(
                    "the {name} section holds {} says, not ten",
                    section.says.len()
                )
            });
            assert_eq!(
                said.message,
                *want,
                "{name} case {case_name}: Ferroan says {:?}, the pin recorded {:?}",
                String::from_utf8_lossy(&said.message),
                String::from_utf8_lossy(want)
            );
        }
        match name {
            "wallclock-pacific" => pacific_says = Some(section.says.clone()),
            "wallclock-utc" => utc_says = Some(section.says.clone()),
            _ => {}
        }
    }
    // The unknown id answers the UTC case, and the Pacific zone moves at
    // least one case the UTC run does not — the sections are not the same
    // run under five names.
    assert_eq!(
        utc_says,
        Some(recording.section("wallclock-unknown").says.clone()),
        "the unknown section's recording is not the UTC section's"
    );
    assert_ne!(
        pacific_says, utc_says,
        "the Pacific and UTC sections recorded the same lines"
    );
    // Both second-key shapes answer the Pacific zone: the pin follows
    // [YEngine]'s key when [InWorldz.Phlox]'s is absent, and [InWorldz.Phlox]'s
    // when both are set, so all three sections hold one run's lines.
    assert_eq!(
        pacific_says,
        Some(recording.section("wallclock-yengine").says.clone()),
        "the YEngine-only section is not the Pacific section's"
    );
    assert_eq!(
        pacific_says,
        Some(recording.section("wallclock-both").says.clone()),
        "the both-keys section is not the Pacific section's"
    );
}

/// The pin's key order at the edge none of the five recorded shapes reaches:
/// `GetWallclockTimeZone` present but **empty** in `[InWorldz.Phlox]`, beside
/// a real id in `[YEngine]`. The pin tests `own.Contains(key)` and then takes
/// *that* section's value (`LSLSystemAPI.cs` 1895-1910), so the id it resolves
/// is `""`, `WallclockZone.Resolve` answers null for a blank id without a
/// warning (`WallclockZone.cs` 27-30) and the wall clock reads UTC — the second
/// section is never consulted. Ferroan's chain rests on the same edge:
/// `ferroan-config`'s `get` answers `Some("")` for a present-empty value
/// (`crates/ferroan-config/src/parse.rs` 175-183), so the `or_else` at
/// `frame.rs` 2571-2576 does not fall through and `lookup_zone` takes the
/// `Empty` arm. A resolver that skipped an empty first key would answer the
/// Pacific table here.
///
/// The expected table is the recording's own UTC section rather than a literal:
/// the shape is Ferroan's extension of the pin's order, and the values it has
/// to land on are the ones the pin recorded for no zone at all. The first
/// assert is what keeps that table from passing on any zone — the two differ.
#[test]
fn an_empty_phlox_key_does_not_fall_through_to_yengine() {
    let recording = time_recording();
    let utc = recording.section("wallclock-utc");
    let pacific = recording.section("wallclock-pacific");
    assert_ne!(
        utc.says, pacific.says,
        "the UTC and Pacific tables are alike, so this test cannot tell a fall-through"
    );

    let frame = time_frame(Some(""), Some("America/Los_Angeles"));
    let thread = time_thread(&frame);
    let item = Uuid::from_u128(TIME_ITEM);
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let (says, rx) = start_time_script(&frame);
    let start = split_start_says(&says);
    assert_eq!(start.len(), 1, "the start said more than the entry");
    assert_eq!(
        start[0],
        b"entry +0".to_vec(),
        "the empty-key start's entry is not the frozen start's 0"
    );
    recv_start_note(&rx, &says, "the empty-key start");

    let mut base = TIME_BASE_MS;
    for (case, &(case_name, nanos)) in WALL_CASES.iter().enumerate() {
        frame.set_wallclock_override(Some(nanos));
        base += 1000;
        thread.set_region_clock(Some(base)).unwrap();
        thread
            .post_listen(
                item,
                TIME_CHANNEL,
                TIME_DRIVER,
                TIME_DRIVER_KEY,
                case_name.as_bytes(),
            )
            .unwrap();
        pump(&thread, item, base);
        let said = recv_say(&rx, &format!("empty-key {case_name}"));
        let want = utc.says.get(case).unwrap_or_else(|| {
            panic!(
                "the wallclock-utc section holds {} says, not ten",
                utc.says.len()
            )
        });
        assert_eq!(
            said.message,
            *want,
            "case {case_name}: Ferroan says {:?}, the pin's UTC recording holds {:?}",
            String::from_utf8_lossy(&said.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The getters section: the four seam-less getters at the injected instant
/// against the probe's exact answers, and the recording's five verdicts —
/// the tool asserted them at the pin, and the replay's own readings carry
/// the same shape the verdicts name.
#[test]
fn the_wall_getters_section_replays_at_the_injected_instant() {
    let recording = time_recording();
    let section = recording.section("wall-getters");
    let frame = time_frame(None, None);
    // The verification cell: the pin's WallclockUtcNow seam's shape for the
    // getters — the fixed instant every reading derives from (the pin's own
    // four reads straddle a tick; the injected instant makes them one).
    frame.set_wallclock_override(Some(GETTERS_NANOS));
    let thread = time_thread(&frame);
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let (says, _rx) = start_time_script(&frame);

    let lines: Vec<String> = says
        .iter()
        .map(|say| {
            assert_eq!(say.channel, 0);
            String::from_utf8_lossy(&say.message).into_owned()
        })
        .collect();
    assert_eq!(
        lines.len(),
        5,
        "the start said {} lines, not five",
        lines.len()
    );
    assert_eq!(lines[0], GETTERS_TS, "the timestamp is not the probe's");
    assert_eq!(lines[1], GETTERS_DATE, "the date is not the probe's");
    assert_eq!(lines[2], GETTERS_GMT, "the GMT clock is not the probe's");
    assert_eq!(
        lines[3], GETTERS_UNIX,
        "the Unix seconds are not the probe's"
    );
    assert_eq!(
        lines[4], GETTERS_ENTRY,
        "the entry is not the frozen start's 0"
    );

    // The timestamp's shape, the verdict the recording's first line names:
    // 27 characters, the literals at their positions, digits elsewhere.
    let ts = &lines[0]["live-ts ".len()..];
    assert_eq!(ts.len(), 27, "the timestamp is {ts:?}, not 27 characters");
    assert_eq!(&ts[4..5], "-");
    assert_eq!(&ts[7..8], "-");
    assert_eq!(&ts[10..11], "T");
    assert_eq!(&ts[13..14], ":");
    assert_eq!(&ts[16..17], ":");
    assert_eq!(&ts[19..20], ".");
    assert_eq!(&ts[26..27], "Z");
    for (i, c) in ts.chars().enumerate() {
        if matches!(i, 4 | 7 | 10 | 13 | 16 | 19 | 26) {
            continue;
        }
        assert!(
            c.is_ascii_digit(),
            "the timestamp holds {c:?} at {i}: {ts:?}"
        );
    }
    // The date agrees with the timestamp's own date part — the verdict the
    // recording's third line names.
    assert_eq!(
        &ts[..10],
        &GETTERS_DATE["live-date ".len()..],
        "the date does not agree with the timestamp"
    );

    // The recording's five verdicts, every one the tool asserted true.
    let verdicts: Vec<&str> = section
        .verdicts
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        verdicts,
        [
            "live-ts-shape",
            "live-ts-window",
            "live-date-agrees",
            "live-gmt-window",
            "live-unix-window",
        ],
        "the getters section's verdicts are not the five the tool asserted"
    );
    for (_, value) in &section.verdicts {
        assert_eq!(value, "true", "a recorded verdict is not true");
    }
}

/// A session the frame holds no run-time mark for is refused, not answered
/// from a guess. The mark is what the thread publishes at admission, and
/// what Q802's restore republishes fresh for a restored session, so the
/// session left without one is a faulted one, whose mark is retired with it;
/// the three script-time handlers answer `Failed` for it rather than a zero
/// the pin would not have given — `LSLSystemAPI.cs` 1932's `?? 0f` is a
/// script with no state at all, and a Ferroan session always has one. This
/// is the test that carries
/// that mutation: a handler answering `0.0` where it refuses says a channel-0
/// read line and lives on, and the run below fails on the line.
#[test]
fn a_session_with_no_run_time_mark_is_refused() {
    let recording = time_recording();
    let section = recording.section("script-time");
    let frame = time_frame(None, None);
    let thread = time_thread(&frame);
    let item = Uuid::from_u128(TIME_ITEM);
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let (says, rx) = start_time_script(&frame);

    // The frozen start: the entry line and the mark it was measured on, so
    // the refusal below is the only thing that changed.
    let start = split_start_says(&says);
    assert_eq!(
        start.len(),
        1,
        "the start said {} lines beyond the live four, not the entry",
        start.len()
    );
    assert_eq!(
        start[0],
        section.says[0],
        "the entry line: Ferroan says {:?}, the pin recorded {:?}",
        String::from_utf8_lossy(&start[0]),
        String::from_utf8_lossy(&section.says[0])
    );
    assert_runtime(&thread, item, section.engine_reads[0], "entry");
    // The start's batch, drained: what arrives next is the refused drive's.
    recv_start_note(&rx, &says, "refusal start");

    // Retire the mark the way a fault leaves the session — Q802's restore
    // republishes a fresh one, so it is not a route to this state: the
    // session stays held and drivable, and the runtime the frame answers
    // from holds nothing for it.
    thread.shared_runtime().forget(SessionId::Item(item));
    assert!(
        thread
            .shared_runtime()
            .runtime_s(SessionId::Item(item))
            .is_none(),
        "the mark is still held before the drive"
    );

    thread
        .post_listen(item, TIME_CHANNEL, TIME_DRIVER, TIME_DRIVER_KEY, b"r")
        .unwrap();
    let report = thread.set_region_clock(Some(TIME_BASE_MS + 2500)).unwrap();
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );

    // The read the script asked for is refused: the run stops at the call
    // instead of saying a line, so what arrives is a stop, an event trace or
    // the kill shout on DEBUG_CHANNEL — never a channel-0 read line. The
    // wording is the engine's own stop text, as `tests/scene_refusal.rs`
    // records for a bare refusal, so this asserts the shape and not the text.
    match rx.recv_timeout(TIME_WAIT) {
        Ok(RegionNote::Says(says)) => {
            for say in &says {
                assert_ne!(
                    say.channel,
                    0,
                    "the markless session said {:?} on channel 0 instead of being refused",
                    String::from_utf8_lossy(&say.message)
                );
            }
        }
        Ok(_) => {}
        Err(error) => panic!("the refused drive produced no note: {error}"),
    }
    // The refusal did not close the session. An ended script keeps its
    // interpreter, as the pin's `TerminateWithError` leaves it in
    // `m_AllScripts` (`PhloxExecutionScheduler.cs` 3452-3478), so the
    // session is still held with its owner's flag off and the pin's
    // `IsTerminated` (942-946) answering the engine's message. This test
    // held the old answer, that a kill retires the session; Q799's first
    // settled decision changed it, and the reason is recorded at
    // `RegionHeld::terminated` in the scripting crate and in that crate's
    // lifecycle entry.
    assert!(
        thread.session_state(item).unwrap().is_some(),
        "the refused session was retired instead of kept"
    );
    let lifecycle = thread
        .region_lifecycle(item)
        .unwrap()
        .expect("the kept session answers no lifecycle");
    assert!(
        lifecycle.terminated,
        "the refusal did not end the script the way a kill does"
    );
    assert!(
        !lifecycle.general_enable,
        "the refused script's owner's flag is still on"
    );
}

/// The rez entry's mark, which the region-start path above never reaches. A
/// rezzed script's `state_entry` runs under `SessionId::Rez`, and the pin's
/// rezzed script gets a fresh `RuntimeState` before that run
/// (`RuntimeState.cs` 403), so its first `llGetTime` is exactly 0, its
/// get-and-reset answers 0 and leaves 0, and a reset after it leaves 0 again.
///
/// Both halves of the thread's pair are asserted, because each is new
/// production wiring and neither is reachable from any other test in the row:
/// the run below is *answered* rather than refused, which is what the `mark`
/// at `thread.rs` 3815 buys, and the map holds nothing for either id once the
/// runs return, which is what the `forget` at 3824 buys. The second is also
/// the reason the derez retires nothing — a rezzed script is out of the map
/// before it could ever be derezzed — and the second run under the next id is
/// what shows the map not accumulating one entry per rez.
#[test]
fn a_rezzed_script_reads_the_pins_fresh_run_time() {
    let frame = time_frame(None, None);
    let thread = time_thread(&frame);
    // The frozen clock, as every other section runs: the mark goes in at the
    // frozen reading, so the span the handlers measure is exactly zero and
    // the answer is the pin's fresh-script 0 rather than a small float.
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let part = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(TIME_ROOT_UUID))
        .expect("the frame holds the replay's part");
    let routing = RezRouting {
        object: u64::from(part),
        flags: 0,
        layout: shipped_layout(),
    };
    // One say and nothing before it: the rez path keeps the run's first chat
    // as its answer (`ChatSink::FirstSay`, and the scale row's rez test
    // carries the same rule), so a line said before the three calls would put
    // the run-time figures past the compare. The values are cast to integers,
    // exact for zeros, so the line carries no float text of the engine's own.
    let source = b"default\n\
        {\n\
            state_entry()\n\
            {\n\
                float read = llGetTime();\n\
                float took = llGetAndResetTime();\n\
                llResetTime();\n\
                float again = llGetTime();\n\
                llSay(0, \"rez \" + (string)((integer)(read * 1000.0)) + \" \" + (string)((integer)(took * 1000.0)) + \" \" + (string)((integer)(again * 1000.0)));\n\
            }\n\
        }\n";

    for (id, want) in [
        (TIME_REZ_FIRST, b"rez 0 0 0".to_vec()),
        (TIME_REZ_SECOND, b"rez 0 0 0".to_vec()),
    ] {
        let say = match frame
            .rez_script(id, source, true, routing.clone())
            .unwrap()
            .blocking_wait()
            .unwrap()
        {
            Ok(say) => say,
            Err(error) => panic!("the rezzed script's run-time calls were refused: {error:?}"),
        };
        assert_eq!(say.channel, 0, "the rezzed script did not say on channel 0");
        assert_eq!(
            &say.message, &want,
            "the rezzed script's run time is not the pin's fresh 0"
        );
        // Retired with the run, whatever the run returned: nothing is left for
        // a derez to retire, and the next rez starts from an empty map.
        assert!(
            thread
                .shared_runtime()
                .runtime_s(SessionId::Rez(id))
                .is_none(),
            "the rezzed script's mark outlived its run"
        );
    }
    // Neither id is held, and the first is still gone after the second run —
    // the map holds one entry per *live* session, not one per rez.
    assert!(
        thread
            .shared_runtime()
            .runtime_s(SessionId::Rez(TIME_REZ_FIRST))
            .is_none(),
        "the first rez's mark came back"
    );
}

/// The four getters literals are the measurement oracle's `getters` line,
/// read from the committed fixture beside the derivation above: the pin's
/// recording carries verdicts for these four and no values, so the
/// literal side of the tie is `fixtures/time-row/measurements.txt`
/// (`tools/time-oracle`, at the pin its header names) — the pin's lines are
/// the authority the derivation above names, and the measurement is what
/// the .NET runtime answers at the same instant. The GMT literal is the
/// script's own `F()` spelling of the measured value: the mantissa over
/// two to the exponent, exact, and equal to the measurement's bits.
/// (`GETTERS_ENTRY` is not in the tie: it is the frozen start's fresh run
/// time, derived from `RuntimeState.cs` 403, and the oracle measures no
/// run time of its own.) The measurement's other sections are tied in
/// `the_time_row_measurements_match_every_literal`, in `ferroan-scripting`.
#[test]
fn the_getters_literals_match_the_committed_measurement() {
    let text = include_str!("../../../../../fixtures/time-row/measurements.txt");
    let line = text
        .lines()
        .find(|line| line.starts_with("getters "))
        .expect("the measurement holds no getters line");
    let field = |key: &str| -> &str {
        for word in line.split(' ') {
            if let Some(rest) = word.strip_prefix(key)
                && let Some(found) = rest.strip_prefix('=')
            {
                return found;
            }
        }
        panic!("the getters line holds no {key}=: {line}");
    };
    assert_eq!(GETTERS_TS, format!("live-ts {}", field("ts")));
    assert_eq!(GETTERS_DATE, format!("live-date {}", field("date")));
    assert_eq!(GETTERS_UNIX, format!("live-unix {}", field("unix")));
    let gmtbits = u32::from_str_radix(field("gmtbits"), 16).expect("the GMT bits");
    let measured: f32 = field("gmt").parse().expect("the GMT value");
    assert_eq!(
        measured.to_bits(),
        gmtbits,
        "the measurement's GMT value and bits disagree"
    );
    let spelled = GETTERS_GMT.strip_prefix("live-gmt ").expect("the F() line");
    let (significand, exponent) = spelled.split_once('p').expect("the p");
    let significand: u64 = significand
        .strip_prefix('+')
        .expect("the sign")
        .parse()
        .expect("the mantissa");
    let exponent: i32 = exponent.parse().expect("the exponent");
    let factor = 2f32.powi(exponent.abs());
    let spelled_value = if exponent >= 0 {
        significand as f32 * factor
    } else {
        significand as f32 / factor
    };
    assert_eq!(
        spelled_value.to_bits(),
        gmtbits,
        "the script's F() spelling is not the measured GMT clock"
    );
}

/// Q245's review FIX 1, end to end through the answer path this file owns:
/// the script reads `llGetTime` **itself**, in the fresh `state_entry` a reset
/// and a state change put it in, and the frame answers each read from the mark
/// the script thread's `apply_reset` restarts. The recording above cannot carry
/// this — `time.lsl` never resets — and `tests/reset_run.rs` reads the shared
/// mark rather than the answer, so the two halves meet here.
///
/// The pin's lines: `RuntimeState.Reset` ends in `ResetRuntime`
/// (`RuntimeState.cs` 446, 565-569 — `OtherRuntime` to 0 and
/// `StartTimeOnSimulator` to the clock's reading now), `Interpreter.Reset`
/// runs that before `OnScriptReset`'s `ThrottleScriptResets`
/// (`Interpreter.cs` 122-127, `LSLSystemAPI.cs` 691-697, 867-890), and
/// `StateChangePrep` never calls `ResetRuntime` (`RuntimeState.cs` 520-537).
/// So a reset's run time starts again at the reset moment and a state change
/// leaves the mark where the start put it; the three literals below are the
/// millisecond spans those two rules give on this frozen clock, and a seam
/// that left the mark at the region start answers 2000 and 3500 instead of 0
/// and 1500.
const RESET_TIME_SCRIPT: &str = r#"
default
{
    state_entry()
    {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "entry t=" + (string)((integer)(llGetTime() * 1000.0)));
    }
    listen(integer channel, string name, key id, string message)
    {
        if (message == "d:reset") llResetScript();
        else if (message == "d:change") state other;
    }
}
state other
{
    state_entry()
    {
        llListen(7, "", NULL_KEY, "");
        llSay(0, "other t=" + (string)((integer)(llGetTime() * 1000.0)));
    }
}
"#;

#[test]
fn a_reset_restarts_the_run_time_the_script_reads() {
    let frame = time_frame(None, None);
    let thread = time_thread(&frame);
    let item = Uuid::from_u128(TIME_ITEM);
    thread.set_region_clock(Some(TIME_BASE_MS)).unwrap();
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: item,
                part_id: Uuid::from_u128(TIME_ROOT_UUID),
                asset_id: Uuid::nil(),
            },
            RESET_TIME_SCRIPT.as_bytes(),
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
        other => panic!("the reset run did not start: {other:?}"),
    };
    // The frozen start reads exactly 0, as the pin's fresh `RuntimeState` does
    // (`RuntimeState.cs` 403), and the start's own batch is the one line.
    assert_eq!(
        says.len(),
        1,
        "the start said {} lines, not one",
        says.len()
    );
    let start = recv_say(&rx, "start");
    // The lines are compared as text, not bytes: the script casts every
    // reading to an integer first, so each is ASCII and the compare is exact
    // while a failure reads as the two spellings.
    assert_eq!(
        String::from_utf8_lossy(&start.message),
        "entry t=0",
        "the fresh script's own llGetTime is not 0"
    );

    // Two engine-clock seconds, then the reset. The freeze comes first, as
    // the script-time section's loop does: the thread runs due work before it
    // takes the next command.
    let after_reset = TIME_BASE_MS + 2_000;
    thread.set_region_clock(Some(after_reset)).unwrap();
    thread
        .post_listen(item, TIME_CHANNEL, TIME_DRIVER, TIME_DRIVER_KEY, b"d:reset")
        .unwrap();
    pump(&thread, item, after_reset);
    let said = recv_say(&rx, "reset");
    assert_eq!(
        String::from_utf8_lossy(&said.message),
        "entry t=0",
        "the fresh state_entry of a reset reads the run time from the region \
         start, not from the reset"
    );

    // The span then measures from the reset: 1500 ms of engine clock at the
    // next reading, where a mark left at the region start would read 3500.
    let after_change = TIME_BASE_MS + 3_500;
    thread.set_region_clock(Some(after_change)).unwrap();
    thread
        .post_listen(
            item,
            TIME_CHANNEL,
            TIME_DRIVER,
            TIME_DRIVER_KEY,
            b"d:change",
        )
        .unwrap();
    pump(&thread, item, after_change);
    let said = recv_say(&rx, "state change");
    assert_eq!(
        String::from_utf8_lossy(&said.message),
        "other t=1500",
        "the new state's own llGetTime does not measure from the reset, or the \
         state change moved the mark it measures from"
    );
    assert_runtime(&thread, item, 1.5, "the state change's read");
}
