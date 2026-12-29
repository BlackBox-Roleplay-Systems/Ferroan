// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q892's judgement of a temporary object's end, on a C# region and on a
//! Ferroan one.
//!
//! Two witnesses, each used for what only it can see. The bot's recording,
//! written beside the region's own log by `tools/bot/src/scenario/temp_objects.rs`,
//! is the only place that says *which circuit* was told a box had gone: a
//! capture record carries no address and no session, so a `KillObject` datagram
//! in it cannot be attributed to a viewer. The capture is the only place with
//! one clock across both directions, so it is what witnesses the *order* - the
//! viewer's `ObjectFlagUpdate` before the region's kill - and what gives a
//! second, independent reading of the same window.
//!
//! The published document carries neither an elapsed figure nor a local id nor
//! a uuid. A window is a window, not a timestamp, and that is what lets one
//! leg's file be compared with the other's at all.
//!
//! The window is the pin's own. `ResetExpire` adds exactly 60 s to
//! `DateTime.UtcNow` (`SceneObjectPart.cs` 2153-2156 at Pin10
//! `7dbaf74dd6`), and the sweep that tests the deadline runs on
//! `Frame % m_update_temp_cleaning == 0` (`Scene.cs` 1857) with the shipped
//! default 180 (`Scene.cs` 391, `RegionServerDefaults.ini` 258) at the shipped
//! `FrameTime` 0.0909 (`RegionServerDefaults.ini` 204), which is 16.362 s. A
//! kill inside [60 000, 76 362] ms is the pin's behaviour; one outside it is
//! reported outside it rather than excused.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use ferroan_bot::FLAG_TEMPORARY;
use ferroan_capture::{Kind, Record};
use ferroan_protocol::msgs::{KillObject, ObjectFlagUpdate};
use ferroan_protocol::{Msg, parse_packet};
use serde::Serialize;

use super::login_capture::{bounded, records};

/// The extension the bot swaps onto the home region's log for its recording,
/// so the file is `home/region.temp-objects.txt`. The scenario writes it with
/// `region_log.with_extension(RECORDING)` (`tools/bot/src/scenario/temp_objects.rs`);
/// this arm reads it back the same way from `home_log`, and the two halves have
/// to name the same string.
const RECORDING: &str = "temp-objects.txt";
const RECORDING_BYTES: u64 = 64 * 1024;
/// The published document. The C# arm writes it into the run directory and the
/// Ferroan arm reads it back from `fixtures/temp-objects-live/`.
const FILE: &str = "judgement.json";
const DOCUMENT_BYTES: u64 = 64 * 1024;
/// The recording's shape: eight columns per row, each a short token — a
/// viewer name, an object key, a number, a dash. These two bounds are
/// properties of the format the bot writes and this comparator reads, not
/// resource limits with diagnostic ids: the allocation a recording can force
/// is already bounded by `RECORDING_BYTES`, which reports through its own
/// limit id, and a row breaking the shape is refused as malformed input with
/// its line number and width, the way the rest of this parser refuses
/// malformed input. A uuid is 36 characters, so no column can hold one: the
/// recording stays identity-free by shape, and
/// `a_uuid_cannot_fit_a_field_of_the_recording` is the test that says so.
const FIELDS: usize = 8;
const FIELD_BYTES: usize = 32;
/// `ResetExpire`'s span, `SceneObjectPart.cs` 2153-2156.
const LIFETIME_MS: u64 = 60_000;
/// 180 frames at `FrameTime` 0.0909.
const SWEEP_MS: u64 = 16_362;
const WINDOW_MS: u64 = LIFETIME_MS + SWEEP_MS;
const ROUTE: &str = "live.temp-objects";

const LIFETIME_CITATION: &str =
    "SceneObjectPart.cs:2153-2156 ResetExpire adds exactly 60 s to DateTime.UtcNow";
const SWEEP_CITATION: &str = "Scene.cs:391 and 1857 Frame % m_update_temp_cleaning == 0 with the shipped default 180; RegionServerDefaults.ini:204 FrameTime 0.0909 and :258 UpdateTempCleaningEveryNSeconds 180";

/// The two viewers and the two objects, in the order the document reads them.
/// Naming them here rather than taking them from the file is what makes the
/// judgement independent of the order the rows were written in, and it is also
/// the whole of the recording's row bound: `parse_recording` refuses a viewer
/// or an object outside these two arrays and refuses a repeated pair, so a
/// recording holds at most `VIEWERS.len() * KEYS.len()` rows and a fifth cannot
/// arrive at all. No separate row count is therefore catalogued. A bound of
/// eight placed there could never fire on four pairs either, and would not
/// have misfired at a third viewer, which is six: the check it would have been,
/// `rows.len() == 8`, refuses the *ninth* distinct pair, so the day it would
/// have refused a legitimate recording is a fifth viewer or three viewers over
/// three keys.
const VIEWERS: [&str; 2] = ["owner", "chat"];
const KEYS: [&str; 2] = ["a", "b"];

/// One viewer's row about one object, as the bot wrote it.
#[derive(Clone, Copy, Debug)]
struct Row {
    local: u32,
    after_set: Option<u32>,
    after_clear: Option<u32>,
    kill_ms: Option<u64>,
    kills: u32,
    answered: Option<bool>,
}

/// What the capture says about one object, with no help from the recording.
#[derive(Clone, Copy, Default)]
struct Witness {
    /// The viewer's `ObjectFlagUpdate` that set this object temporary.
    flag_at: Option<u64>,
    /// The first `KillObject` naming this object.
    kill_at: Option<u64>,
    /// Every `KillObject` datagram naming this object, on every circuit.
    kill_datagrams: u32,
}

pub(super) fn extract(root: &Path, home_log: &Path, ferroan: bool) -> Result<String, String> {
    extract_at(root, home_log, ferroan, &fixture_dir().join(FILE))
}

fn extract_at(
    root: &Path,
    home_log: &Path,
    ferroan: bool,
    fixture: &Path,
) -> Result<String, String> {
    let recording = read_recording(&home_log.with_extension(RECORDING))?;
    let rows = parse_recording(&recording)?;
    let udp = records(&root.join("capture-udp.cap"))?;
    let document = judge(&rows, &udp)?;
    let text = render(&document)?;
    if ferroan {
        compare(fixture, &text, root)?;
        // Fixture equality is not acceptance. A reference regenerated from a
        // failed observation agrees with that observation, so the comparison
        // passes and equality alone reached the success message below while the
        // measured verdict said `first_died_on_every_viewer: false`. The row's
        // conditions are checked on this run's own document as well, and the
        // run's document is left beside the recording and capture when they
        // refuse, as a comparison difference leaves one.
        if let Err(error) = acceptance(&document) {
            let mine = root.join("temp-objects-ferroan.json");
            if std::fs::write(&mine, &text).is_ok() {
                return Err(format!("{error}; this run's is {}", mine.display()));
            }
            return Err(error);
        }
        return Ok(
            "temp-objects: the first box died inside the pin's window on both viewers, the second survived with its flag taken off, and the judgement matches the C# fixture"
                .into(),
        );
    }
    let dir = root.join("temp-objects");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(FILE);
    std::fs::write(&path, &text).map_err(|error| error.to_string())?;
    // The measured reference stays on disk even when the verdict does not meet
    // the row's conditions: a run that fails here still leaves its document to
    // read, and what is withheld is the pass line, not the evidence.
    acceptance(&document)?;
    Ok(pass_line(udp.len(), &document.objects[0].killed, &path))
}

/// The row's acceptance conditions, checked on this run's measured document.
/// Each name below is a clause of what `TASKS.md`'s row states the run proved:
/// both boxes marked, the first killed inside the window on both viewers and in
/// the capture, the second survived with its flag taken off and still answering,
/// the order flag-before-kill, and the two clocks agreeing. A document that
/// meets none of them is refused with the unmet conditions named, so a success
/// line can never again be shorter than the measurement behind it.
fn acceptance(document: &Document) -> Result<(), String> {
    let Some(first) = document.objects.first() else {
        return Err("the judgement holds no objects".to_string());
    };
    let verdict = &document.verdict;
    let mut unmet: Vec<String> = Vec::new();
    if !verdict.first_flagged_temporary {
        unmet.push("first_flagged_temporary".to_string());
    }
    if !verdict.second_flagged_temporary {
        unmet.push("second_flagged_temporary".to_string());
    }
    if !verdict.second_flag_cleared {
        unmet.push("second_flag_cleared".to_string());
    }
    if !verdict.first_died_on_every_viewer {
        unmet.push("first_died_on_every_viewer".to_string());
    }
    if !verdict.second_survived_on_every_viewer {
        unmet.push("second_survived_on_every_viewer".to_string());
    }
    if verdict.second_answered_after_the_first_kill != Some(true) {
        unmet.push("second_answered_after_the_first_kill".to_string());
    }
    if verdict.order != "flag-before-kill" {
        unmet.push(format!("order is {:?}", verdict.order));
    }
    if !verdict.time_agrees {
        unmet.push("time_agrees".to_string());
    }
    for killed in &first.killed {
        if killed.time != "in-window" {
            unmet.push(format!(
                "the {} viewer's kill time is {}",
                killed.viewer, killed.time
            ));
        }
    }
    if first.capture.time != "in-window" {
        unmet.push(format!("the capture's time is {}", first.capture.time));
    }
    if unmet.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "temp-objects: the measured verdict does not meet the row's acceptance conditions: {}",
            unmet.join(", ")
        ))
    }
}

/// The C# arm's pass line. It names one figure per viewer, because the two
/// circuits are counted separately and `first_died_on_every_viewer` only asks
/// that each of them is over zero: quoting one circuit's count and saying "on
/// each viewer" would print the owner's figure as the second viewer's whenever
/// the two disagree. Two committed documents quote this line — `docs/LIVE.md`
/// as the format and `fixtures/temp-objects-live/README.md` as the run's own
/// output — so changing it changes both.
fn pass_line(udp: usize, killed: &[Killed], judgement: &Path) -> String {
    let counts = killed
        .iter()
        .map(|killed| format!("{} kill datagram(s) on {}", killed.packets, killed.viewer))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "temp-objects: {udp} datagram(s) in the capture, the first box took {counts}; judgement in {}",
        judgement.display()
    )
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/temp-objects-live")
}

/// The recording the bot wrote, bounded before it allocates and reported
/// through `ferroan_diag` when it is over the bound. The read stops at the
/// bound plus one byte, so an oversized file costs that one byte and a refusal
/// rather than an allocation of the whole file.
fn read_recording(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|error| format!("could not open {}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(RECORDING_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > RECORDING_BYTES {
        ferroan_diag::refuse(
            ferroan_diag::LIVE_TEMP_OBJECT_RECORDING_BYTES,
            ferroan_diag::Kind::Hard,
            RECORDING_BYTES,
            bytes.len() as u64,
            ROUTE,
        );
        return Err(format!(
            "{} exceeds {} ({} bytes)",
            path.display(),
            ferroan_diag::LIVE_TEMP_OBJECT_RECORDING_BYTES,
            RECORDING_BYTES
        ));
    }
    String::from_utf8(bytes).map_err(|error| format!("{} is not text: {error}", path.display()))
}

/// The recording as a map keyed by viewer and object, which is what makes the
/// verdict independent of the order the rows arrived in.
fn parse_recording(text: &str) -> Result<BTreeMap<(&'static str, &'static str), Row>, String> {
    let mut rows = BTreeMap::new();
    for (number, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(' ').collect();
        if fields.len() != FIELDS {
            return Err(format!(
                "recording line {} holds {} fields, not {FIELDS}",
                number + 1,
                fields.len()
            ));
        }
        for field in &fields {
            if field.len() > FIELD_BYTES {
                return Err(format!(
                    "recording line {} holds a field of {} bytes, past {FIELD_BYTES}",
                    number + 1,
                    field.len()
                ));
            }
        }
        let viewer = named(VIEWERS, fields[0], "viewer", number + 1)?;
        let key = named(KEYS, fields[1], "object", number + 1)?;
        let row = Row {
            local: count(fields[2], "local_id", number + 1)?,
            after_set: flag(fields[3], number + 1)?,
            after_clear: flag(fields[4], number + 1)?,
            kill_ms: figure(fields[5], number + 1)?,
            kills: count(fields[6], "kills", number + 1)?,
            answered: answered(fields[7], number + 1)?,
        };
        if rows.insert((viewer, key), row).is_some() {
            return Err(format!(
                "recording line {} repeats the {viewer} row for object {key}",
                number + 1
            ));
        }
    }
    for viewer in VIEWERS {
        for key in KEYS {
            if !rows.contains_key(&(viewer, key)) {
                return Err(format!(
                    "the recording holds no {viewer} row for object {key}"
                ));
            }
        }
    }
    Ok(rows)
}

fn named<'a>(known: [&'a str; 2], text: &str, what: &str, line: usize) -> Result<&'a str, String> {
    known
        .into_iter()
        .find(|name| *name == text)
        .ok_or_else(|| format!("recording line {line} names an unknown {what} {text:?}"))
}

/// A figure the recording may leave as a dash. A dash and a zero say different
/// things about a kill that did and did not arrive, so neither stands in for
/// the other.
fn figure(text: &str, line: usize) -> Result<Option<u64>, String> {
    if text == "-" {
        return Ok(None);
    }
    text.parse::<u64>().map(Some).map_err(|error| {
        format!("recording line {line} holds {text:?}, which is not a figure: {error}")
    })
}

fn count(text: &str, what: &str, line: usize) -> Result<u32, String> {
    match figure(text, line)? {
        Some(value) if value <= u32::MAX as u64 => Ok(value as u32),
        Some(value) => Err(format!(
            "recording line {line} holds {value} for {what}, past u32"
        )),
        None => Err(format!("recording line {line} holds a dash for {what}")),
    }
}

fn flag(text: &str, line: usize) -> Result<Option<u32>, String> {
    match figure(text, line)? {
        Some(value) if value <= u32::MAX as u64 => Ok(Some(value as u32)),
        Some(value) => Err(format!(
            "recording line {line} holds a flag word of {value}, past u32"
        )),
        None => Ok(None),
    }
}

fn answered(text: &str, line: usize) -> Result<Option<bool>, String> {
    match text {
        "-" => Ok(None),
        "yes" => Ok(Some(true)),
        "no" => Ok(Some(false)),
        other => Err(format!(
            "recording line {line} holds {other:?} for answered, which is not yes, no or a dash"
        )),
    }
}

/// What the capture says about one object. The recording supplies the local ids
/// because a capture record carries no address and no session, so a `KillObject`
/// datagram in it cannot be attributed to a viewer any other way. The ids are
/// kept per viewer rather than collapsed to one because the pin's allocator is
/// scene-wide (`SceneBase.AllocateLocalId`, `SceneBase.cs` 286-293) and a run
/// shows the same number on both rows, but a match against what each circuit was
/// actually told is a recorded fact and a match against one assumed number is
/// not.
fn witness(udp: &[Record], locals: &[u32]) -> Witness {
    let mut found = Witness::default();
    for record in udp {
        if record.kind != Kind::UdpIn && record.kind != Kind::UdpOut {
            continue;
        }
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.resent() {
            continue;
        }
        if record.kind == Kind::UdpIn && packet.id == ObjectFlagUpdate::ID {
            let Ok(message) = packet.decode::<ObjectFlagUpdate>() else {
                continue;
            };
            if message.agent_data.is_temporary
                && locals.contains(&message.agent_data.object_local_id)
                && found.flag_at.is_none()
            {
                found.flag_at = Some(record.time_ms);
            }
        } else if record.kind == Kind::UdpOut && packet.id == KillObject::ID {
            let Ok(message) = packet.decode::<KillObject>() else {
                continue;
            };
            if message
                .object_data
                .iter()
                .any(|block| locals.contains(&block.id))
            {
                found.kill_datagrams += 1;
                found.kill_at.get_or_insert(record.time_ms);
            }
        }
    }
    found
}

fn window(elapsed: Option<u64>) -> &'static str {
    match elapsed {
        None => "unjudged",
        Some(ms) if (LIFETIME_MS..=WINDOW_MS).contains(&ms) => "in-window",
        Some(_) => "outside-window",
    }
}

fn order(flag_at: Option<u64>, kill_at: Option<u64>) -> &'static str {
    match (flag_at, kill_at) {
        (Some(flag), Some(kill)) if flag <= kill => "flag-before-kill",
        (Some(_), Some(_)) => "kill-before-flag",
        _ => "unjudged",
    }
}

#[derive(Serialize)]
struct Document {
    window: Window,
    objects: Vec<Object>,
    verdict: Verdict,
}

#[derive(Serialize)]
struct Window {
    /// The pin's lifetime and one sweep interval, published separately because
    /// the brief judges the time as the two together and each carries its own
    /// C# line.
    lifetime_ms: u64,
    sweep_ms: u64,
    lower_ms: u64,
    upper_ms: u64,
    lifetime: &'static str,
    sweep: &'static str,
}

#[derive(Serialize)]
struct Object {
    key: &'static str,
    /// The word the flag edit came back in, and the bit it carried.
    flag_set: &'static str,
    flag_cleared: Option<&'static str>,
    /// Whether the owner's properties request for this object, sent after the
    /// first one's kill, was answered. Only the second object is asked for.
    answered_after_kill: Option<&'static str>,
    killed: Vec<Killed>,
    capture: Capture,
}

#[derive(Serialize)]
struct Killed {
    viewer: &'static str,
    packets: u32,
    time: &'static str,
}

#[derive(Serialize)]
struct Capture {
    order: &'static str,
    time: &'static str,
    kill_datagrams: u32,
}

#[derive(Serialize)]
struct Verdict {
    first_flagged_temporary: bool,
    second_flagged_temporary: bool,
    second_flag_cleared: bool,
    first_died_on_every_viewer: bool,
    second_survived_on_every_viewer: bool,
    second_answered_after_the_first_kill: Option<bool>,
    /// The first object's order. Only the first object is flagged and then
    /// killed, so it is the only one whose capture carries both ends of an
    /// ordering; the second's is `unjudged` for want of a kill, which is the
    /// answer the brief asks for rather than a gap.
    order: &'static str,
    /// Every reading that could be made agrees on the window: the two viewers'
    /// own elapsed figures and the capture's. One reading is not an agreement,
    /// so an empty set and an object holding a single reading are both false
    /// rather than true. An object whose kill time was judged needs the
    /// capture's interval beside the viewers' figures: two viewer rows are one
    /// clock read twice, and the agreement the row requires is between the
    /// bot's clock and the capture's.
    time_agrees: bool,
    /// What the two witnesses could not decide, named by object, viewer and
    /// what was missing.
    unjudged: Vec<String>,
}

fn judge(
    rows: &BTreeMap<(&'static str, &'static str), Row>,
    udp: &[Record],
) -> Result<Document, String> {
    let mut objects = Vec::new();
    let mut unjudged = Vec::new();
    // The readings that could be made, kept per object so `time_agrees` can ask
    // how many readings each object has and not only how many in all, which is
    // the difference between an agreement and a figure compared with an
    // absence.
    let mut decided: Vec<Vec<&'static str>> = vec![Vec::new(); KEYS.len()];
    // Which objects the capture read an interval for. `time_agrees` asks this
    // beside the reading count: the agreement the row requires is between the
    // bot's clock and the capture's, and two viewer rows are the bot's clock
    // hearing itself twice.
    let mut capture_read = vec![false; KEYS.len()];
    let mut first_order = "unjudged";
    for (index, key) in KEYS.into_iter().enumerate() {
        let locals: Vec<u32> = VIEWERS
            .iter()
            .copied()
            .map(|viewer| rows[&(viewer, key)].local)
            .collect();
        let seen = witness(udp, &locals);
        let died = VIEWERS
            .iter()
            .copied()
            .any(|viewer| rows[&(viewer, key)].kills > 0);
        let mut killed = Vec::new();
        for viewer in VIEWERS.iter().copied() {
            let row = rows[&(viewer, key)];
            let time = window(row.kill_ms);
            match row.kill_ms {
                Some(_) => decided[index].push(time),
                None => unjudged.push(format!("{key}.{viewer}.time")),
            }
            killed.push(Killed {
                viewer,
                packets: row.kills,
                time,
            });
        }
        let capture_ms = match (seen.flag_at, seen.kill_at) {
            (Some(flag), Some(kill)) => Some(kill.saturating_sub(flag)),
            _ => None,
        };
        let capture_time = window(capture_ms);
        if capture_ms.is_some() {
            decided[index].push(capture_time);
            capture_read[index] = true;
        } else if died {
            unjudged.push(format!("{key}.capture.time"));
        }
        if seen.flag_at.is_none() && died {
            unjudged.push(format!("{key}.capture.flag"));
        }
        if seen.kill_at.is_none() && died {
            unjudged.push(format!("{key}.capture.kill"));
        }
        let capture_order = order(seen.flag_at, seen.kill_at);
        if index == 0 {
            first_order = capture_order;
        }
        let owner = rows[&("owner", key)];
        objects.push(Object {
            key,
            flag_set: flag_set(owner.after_set),
            flag_cleared: owner.after_clear.map(bit),
            answered_after_kill: owner.answered.map(|yes| if yes { "yes" } else { "no" }),
            killed,
            capture: Capture {
                order: capture_order,
                time: capture_time,
                kill_datagrams: seen.kill_datagrams,
            },
        });
    }
    let (first, second) = match (objects.first(), objects.get(1)) {
        (Some(first), Some(second)) => (first, second),
        _ => return Err("the judgement holds fewer than two objects".to_string()),
    };
    // An agreement is between readings, and a reading cannot agree with
    // nothing: `windows(2)` over one element yields no pair and `all` over no
    // pair is true, which is how a run whose second circuit took no kill and
    // whose capture saw no kill came to publish `time_agrees: true` beside
    // `order: "unjudged"` — the capture reporting that it could not read the
    // time while the one witness that did agreed with nothing. The readings are
    // therefore counted per object as well as together, so that one object's
    // single reading cannot borrow a second object's to look like a pair, and
    // an object the sweep never offered contributes none either way. An empty
    // document is false rather than true.
    let two_or_more = decided
        .iter()
        .all(|group| group.len() > 1 || group.is_empty());
    // The capture's interval beside every object whose kill time was judged.
    // Both viewer rows carry the bot's clock, so with the capture missing an
    // interval beside them the readings above are one clock compared with
    // itself — which is how a run with both viewers intact and an empty capture
    // came to publish `time_agrees: true` beside `capture.time: "unjudged"`.
    let capture_beside_every_judgement = decided
        .iter()
        .zip(&capture_read)
        .all(|(group, has)| group.is_empty() || *has);
    let readings: Vec<&'static str> = decided.concat();
    let verdict = Verdict {
        first_flagged_temporary: first.flag_set == "temporary-on",
        second_flagged_temporary: second.flag_set == "temporary-on",
        second_flag_cleared: second.flag_cleared == Some("temporary-off"),
        first_died_on_every_viewer: first.killed.iter().all(|killed| killed.packets > 0),
        second_survived_on_every_viewer: second.killed.iter().all(|killed| killed.packets == 0)
            && second.capture.kill_datagrams == 0,
        second_answered_after_the_first_kill: second
            .answered_after_kill
            .map(|answer| answer == "yes"),
        order: first_order,
        time_agrees: !readings.is_empty()
            && two_or_more
            && capture_beside_every_judgement
            && readings.windows(2).all(|pair| pair[0] == pair[1]),
        unjudged,
    };
    Ok(Document {
        window: Window {
            lifetime_ms: LIFETIME_MS,
            sweep_ms: SWEEP_MS,
            lower_ms: LIFETIME_MS,
            upper_ms: WINDOW_MS,
            lifetime: LIFETIME_CITATION,
            sweep: SWEEP_CITATION,
        },
        objects,
        verdict,
    })
}

/// The temporary bit of an echoed word, read from the same constant the bot
/// sends with, so the two ends of the comparison cannot drift apart.
fn bit(word: u32) -> &'static str {
    if word & FLAG_TEMPORARY != 0 {
        "temporary-on"
    } else {
        "temporary-off"
    }
}

/// The same, for a word the recording left as a dash: an edit that never came
/// back is not an edit that came back with the bit off.
fn flag_set(word: Option<u32>) -> &'static str {
    word.map_or("missing", bit)
}

fn render(document: &Document) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(document).map_err(|error| error.to_string())?;
    text.push('\n');
    Ok(text)
}

fn compare(fixture: &Path, text: &str, root: &Path) -> Result<(), String> {
    let want = String::from_utf8(bounded(fixture, DOCUMENT_BYTES)?)
        .map_err(|error| format!("{} is not text: {error}", fixture.display()))?;
    if want == text {
        return Ok(());
    }
    let mine = root.join("temp-objects-ferroan.json");
    std::fs::write(&mine, text).map_err(|error| error.to_string())?;
    let difference = match first_difference(want.as_str(), text) {
        Some(line) => line,
        None => "one file has a line the other does not".to_string(),
    };
    Err(format!(
        "temp-objects: the Ferroan judgement differs from the C# fixture at {}; this run's is {}, and the two first differ at {difference}",
        fixture.display(),
        mine.display()
    ))
}

fn first_difference(want: &str, got: &str) -> Option<String> {
    for (number, (a, b)) in want.lines().zip(got.lines()).enumerate() {
        if a != b {
            return Some(format!(
                "line {}: the fixture holds {a:?} and this run {b:?}",
                number + 1
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use ferroan_protocol::Msg;
    use ferroan_protocol::msgs::kill_object;

    use super::*;

    /// The four rows the bot writes, in the order it writes them, in the shape
    /// `recording_text` emits and the shape the live run's file actually held.
    /// The local ids are large and distinct on purpose: they are the figures a
    /// reader would most easily find leaked into a published document, and they
    /// are also the figures the capture is matched on.
    const ROWS: [&str; 4] = [
        // The owner's first box: marked temporary, never cleared, killed twice
        // on its own circuit inside the pin's window.
        "owner a 4111 536870913 - 68421 2 -",
        // The owner's second box: marked temporary, mark taken off again, never
        // killed, and still answering an object request after the first died.
        "owner b 4113 536870913 1 - 0 yes",
        // The second viewer's own kill of the first box. It edits nothing, so
        // both its flag columns are dashes: the producer writes
        // `("-".to_string(), "-".to_string())` for this viewer and
        // `the_second_viewers_rows_carry_no_word_of_its_own` in the bot crate
        // asserts exactly that, and both live runs' files read this way.
        "chat a 4112 - - 68437 2 -",
        // The second viewer's second box, which never died either.
        "chat b 4114 - - - 0 -",
    ];

    fn recording(order: &[&str]) -> String {
        let mut text = String::from("# Q892 temporary objects\n# a header the comparator skips\n");
        for row in order {
            text.push_str(row);
            text.push('\n');
        }
        text
    }

    fn datagram<M: Msg>(kind: Kind, time_ms: u64, message: &M) -> Record {
        let mut bytes = Vec::new();
        ferroan_protocol::build_packet(message, 1, true, false, &[], &mut bytes).unwrap();
        Record {
            kind,
            time_ms,
            bytes,
        }
    }

    /// A viewer marking a box temporary. The clearing edit sends the same packet
    /// with `is_temporary` false, which the witness must not read as a flag.
    fn flag(time_ms: u64, local: u32, temporary: bool) -> Record {
        let mut message = ObjectFlagUpdate::default();
        message.agent_data.object_local_id = local;
        message.agent_data.is_temporary = temporary;
        datagram(Kind::UdpIn, time_ms, &message)
    }

    fn kill(time_ms: u64, local: u32) -> Record {
        let mut message = KillObject::default();
        message
            .object_data
            .push(kill_object::ObjectData { id: local });
        datagram(Kind::UdpOut, time_ms, &message)
    }

    /// A capture that agrees with `ROWS`: the flag datagrams 1 s and 1.2 s in,
    /// the kill of the first box on the owner's local id 68.421 s after the
    /// first flag, and a second kill datagram on the second viewer's local id.
    fn capture() -> Vec<Record> {
        vec![
            flag(1000, 4111, true),
            flag(1200, 4113, true),
            flag(1400, 4113, false),
            kill(69421, 4111),
            kill(69423, 4112),
        ]
    }

    fn document(order: &[&str], udp: &[Record]) -> Document {
        let rows = parse_recording(&recording(order)).expect("the recording parses");
        judge(&rows, udp).expect("the recording judges")
    }

    /// The brief's requirement, stated as a test: the verdict is the same
    /// whichever order the two viewers' rows were written in, and the document
    /// still reads its objects and its viewers in the order the constants name.
    /// Without the second assertion this would pass even if the judgement walked
    /// the map rather than the constants, because a sorted map hands out one
    /// order however the file was written.
    #[test]
    fn the_verdict_does_not_depend_on_the_order_of_the_two_recordings() {
        let reversed = [ROWS[3], ROWS[2], ROWS[1], ROWS[0]];
        let interleaved = [ROWS[2], ROWS[0], ROWS[3], ROWS[1]];
        let first = document(&ROWS, &capture());
        for order in [&ROWS, &reversed, &interleaved] {
            let other = document(order, &capture());
            let want = render(&first).expect("the first renders");
            let got = render(&other).expect("the other renders");
            assert_eq!(want, got, "the judgement moved with the row order");
            assert_eq!(
                other
                    .objects
                    .iter()
                    .map(|object| object.key)
                    .collect::<Vec<_>>(),
                KEYS.to_vec(),
                "the document does not read its objects in the const order"
            );
            for object in &other.objects {
                assert_eq!(
                    object
                        .killed
                        .iter()
                        .map(|killed| killed.viewer)
                        .collect::<Vec<_>>(),
                    VIEWERS.to_vec(),
                    "the document does not read its viewers in the const order"
                );
            }
        }
    }

    /// The published document carries no elapsed figure, no local id and no
    /// uuid, which is what lets one leg's file be compared with the other's at
    /// all. Every number it may hold is a window bound or a packet count, and
    /// none of the strings below is one of those.
    #[test]
    fn the_published_document_carries_no_identity() {
        let text = render(&document(&ROWS, &capture())).expect("the document renders");
        for forbidden in [
            "4111",
            "4112",
            "4113",
            "4114", // the four local ids
            "68421",
            "68437", // the two elapsed figures the bot measured
            "1000",
            "1200",
            "1400",
            "69421",
            "69423",     // the capture's own clock
            "536870913", // the echoed flag word
            "local_id",
            "elapsed",
            "kill_ms",
            "session",
            "agent_id",
            "uuid",
            "address",
        ] {
            assert!(
                !text.contains(forbidden),
                "the published document carries {forbidden:?}:\n{text}"
            );
        }
        // The numbers it does hold, so the assertion above is not passing on a
        // document that turned out to be empty.
        for required in [
            "in-window",
            "flag-before-kill",
            "temporary-on",
            "60000",
            "76362",
        ] {
            assert!(
                text.contains(required),
                "the published document is missing {required:?}:\n{text}"
            );
        }
    }

    /// A uuid is 36 characters and a field is bounded at 32, so no column of the
    /// recording can hold one however the bot writes it. The redaction is a
    /// property of the shape and not of a scrubbing step that could be missed.
    #[test]
    fn a_uuid_cannot_fit_a_field_of_the_recording() {
        let uuid = "00000000-0000-0000-0000-000000000000";
        assert_eq!(uuid.len(), 36);
        assert!(uuid.len() > FIELD_BYTES);
        let error = parse_recording(&format!("owner a {uuid} 536870913 - - 0 -"))
            .expect_err("a 36-byte field must be refused");
        assert!(error.contains("past"), "{error}");
    }

    /// The bot's clock and the capture's clock measure the same kill from two
    /// ends. When they disagree the verdict says they disagree; it does not
    /// average them, and it does not report the one that happens to be kinder.
    #[test]
    fn two_readings_that_disagree_are_reported_rather_than_averaged() {
        let rows = recording(&[
            ROWS[0],
            ROWS[1],
            // 5 s before the pin's lifetime: the second viewer's clock says the
            // kill came early while the capture's says it came inside.
            "chat a 4112 - - 55000 2 -",
            ROWS[3],
        ]);
        let judged = judge(
            &parse_recording(&rows).expect("the recording parses"),
            &capture(),
        )
        .expect("the recording judges");
        assert!(
            !judged.verdict.time_agrees,
            "two readings that disagree were reported as agreeing"
        );
        assert_eq!(judged.objects[0].killed[0].time, "in-window");
        assert_eq!(judged.objects[0].killed[1].time, "outside-window");
    }

    /// One reading is not an agreement, and the guard that says so has to be
    /// driven from both sides: a single reading must not pass, and readings that
    /// do agree must still. `windows(2)` over one element yields no pair and
    /// `all` over no pair is true, so the first version of this field refused
    /// the empty set and accepted the single reading.
    #[test]
    fn a_single_reading_is_not_reported_as_an_agreement() {
        let rows = recording(&[
            ROWS[0],
            ROWS[1],
            // The second viewer's circuit took no kill, so its elapsed figure
            // was never made and only the owner's was.
            "chat a 4112 - - - 0 -",
            ROWS[3],
        ]);
        let judged = judge(
            &parse_recording(&rows).expect("the recording parses"),
            // No kill datagram at all, so the capture read no time either and
            // the one reading above is the only witness left.
            &[],
        )
        .expect("the recording judges");
        assert!(
            !judged.verdict.time_agrees,
            "one reading was reported as an agreement with nothing"
        );
        assert_eq!(
            judged.verdict.order, "unjudged",
            "the capture decided the order after all, so this is not the recording"
        );
        assert!(
            judged
                .verdict
                .unjudged
                .iter()
                .any(|what| what.as_str() == "a.capture.time"),
            "the capture was not named as unable to read the time: {:?}",
            judged.verdict.unjudged
        );

        // The other side of the same guard. A field that only ever answered
        // false would satisfy the three assertions above and prove nothing about
        // a run that has readings to agree on, so the committed shape's three
        // readings — the two viewers' and the capture's — must still agree.
        let three = document(&ROWS, &capture());
        assert!(
            three.verdict.time_agrees,
            "three readings naming the same window were reported as disagreeing"
        );
    }

    /// Two viewer readings are the bot's clock reading itself twice, and the
    /// agreement the row requires is between the bot's clock and the capture's.
    /// With both viewer rows intact and a capture that reads no interval, the
    /// verdict must not publish `time_agrees: true` beside
    /// `capture.time: "unjudged"` — the reproduction the review made.
    #[test]
    fn two_viewer_readings_with_no_capture_are_not_an_agreement() {
        let judged = judge(
            &parse_recording(&recording(&ROWS)).expect("the recording parses"),
            // No datagram at all, so the capture read no interval for either
            // object while both of the first object's viewer rows carry one.
            &[],
        )
        .expect("the recording judges");
        assert!(
            !judged.verdict.time_agrees,
            "two viewer readings agreed with a capture that read nothing"
        );
        assert_eq!(judged.objects[0].capture.time, "unjudged");
        assert!(
            judged
                .verdict
                .unjudged
                .iter()
                .any(|what| what.as_str() == "a.capture.time"),
            "the capture was not named as unable to read the time: {:?}",
            judged.verdict.unjudged
        );

        // The other side of the guard: the same rows with a capture that reads
        // the window must still agree, so this is not a field that only ever
        // answers false.
        let three = document(&ROWS, &capture());
        assert!(
            three.verdict.time_agrees,
            "three readings naming the same window were reported as disagreeing"
        );
    }

    /// The committed shape meets every acceptance condition, so the gate below
    /// is not a field that only ever answers false.
    #[test]
    fn the_committed_shape_meets_the_rows_acceptance_conditions() {
        let judged = document(&ROWS, &capture());
        acceptance(&judged)
            .unwrap_or_else(|error| panic!("the committed shape was refused: {error}"));
    }

    /// The tampering the review made: the second viewer's kill removed from an
    /// otherwise complete observation. The measured verdict says so, and the
    /// acceptance gate names the condition it breaks.
    #[test]
    fn acceptance_names_the_condition_the_tampered_observation_misses() {
        let judged = document(
            &[ROWS[0], ROWS[1], "chat a 4112 - - - 0 -", ROWS[3]],
            &capture(),
        );
        let error = acceptance(&judged).expect_err("the tampered verdict must be refused");
        assert!(error.contains("first_died_on_every_viewer"), "{error}");
    }

    /// The review's attack, end to end: a failed observation whose reference
    /// was regenerated from the same observation. The two documents agree, so
    /// fixture equality passes — and the Ferroan arm still refuses, because the
    /// success message is a claim about the run's own measurement and the
    /// measurement does not support it. This run's document is left in the run
    /// directory, as a comparison difference leaves one.
    #[test]
    fn the_ferroan_arm_refuses_a_success_the_measured_verdict_does_not_support() {
        let dir = ferroan_testkit::TempDir::new("ferroan-fix5-ferroan");
        let root = dir.path();
        let home_log = write_tampered_observation(root);
        let judged = document(
            &[ROWS[0], ROWS[1], "chat a 4112 - - - 0 -", ROWS[3]],
            &capture(),
        );
        let fixture = root.join("tampered-fixture.json");
        std::fs::write(&fixture, render(&judged).expect("the reference renders"))
            .expect("the tampered reference is written");
        let error = extract_at(root, &home_log, true, &fixture)
            .expect_err("a verdict the row refuses must not report success");
        assert!(
            error.contains("acceptance conditions") && error.contains("first_died_on_every_viewer"),
            "{error}"
        );
        assert!(
            root.join("temp-objects-ferroan.json").exists(),
            "the refusal left no measured document to compare"
        );
    }

    /// The same tampered observation through the C# arm: the pass line is
    /// withheld from a verdict the row refuses, and the measured judgement
    /// stays on disk — what is refused is the success claim, not the evidence.
    #[test]
    fn the_csharp_arm_withholds_its_pass_line_from_a_verdict_the_row_refuses() {
        let dir = ferroan_testkit::TempDir::new("ferroan-fix5-csharp");
        let root = dir.path();
        let home_log = write_tampered_observation(root);
        let error = extract_at(root, &home_log, false, &root.join("unused.json"))
            .expect_err("a verdict the row refuses must not report a pass");
        assert!(error.contains("first_died_on_every_viewer"), "{error}");
        assert!(
            root.join("temp-objects/judgement.json").exists(),
            "the refusal took the measured reference with it"
        );
    }

    /// The tampered observation both arms are driven with: complete capture,
    /// recording with the second viewer's kill removed.
    fn write_tampered_observation(root: &Path) -> PathBuf {
        std::fs::create_dir_all(root.join("home")).expect("home dir");
        std::fs::write(
            root.join("home/region.temp-objects.txt"),
            recording(&[ROWS[0], ROWS[1], "chat a 4112 - - - 0 -", ROWS[3]]),
        )
        .expect("the recording is written");
        std::fs::write(
            root.join("capture-udp.cap"),
            ferroan_capture::write_capture(&capture()).expect("the capture writes"),
        )
        .expect("the capture is written");
        root.join("home/region.log")
    }

    /// Survival is claimed only when both witnesses say it. The recording is the
    /// quieter of the two: a kill datagram the bot never saw still refutes it.
    #[test]
    fn survival_is_claimed_only_when_both_witnesses_agree() {
        let quiet = document(&ROWS, &capture());
        assert!(quiet.verdict.second_survived_on_every_viewer);
        assert!(quiet.verdict.first_died_on_every_viewer);

        let mut louder = capture();
        louder.push(kill(70000, 4114));
        let judged = judge(
            &parse_recording(&recording(&ROWS)).expect("the recording parses"),
            &louder,
        )
        .expect("the recording judges");
        assert!(
            !judged.verdict.second_survived_on_every_viewer,
            "a kill the capture saw was reported as no kill"
        );
    }

    /// Three of the four pairs is a recording this comparator was not written
    /// for, and guessing which viewer or which object was missing would put a
    /// figure in the verdict that no run produced.
    #[test]
    fn a_recording_missing_one_of_the_four_pairs_is_refused() {
        let error = parse_recording(&recording(&[ROWS[0], ROWS[1], ROWS[2]]))
            .expect_err("a three-row recording must be refused");
        assert!(error.contains("no chat row for object b"), "{error}");
    }

    /// The second viewer edits nothing, so its rows carry a dash in both flag
    /// columns — the shape `recording_text` emits, the shape both live runs'
    /// files held, and the shape `docs/LIVE.md` describes. This pins that shape
    /// in the fixture *and* the fact that the comparator reads only the owner's:
    /// a chat row carrying a flag word judges the same as one carrying a dash,
    /// so no verdict can rest on a figure the producer never writes.
    #[test]
    fn the_second_viewers_flag_columns_are_not_read() {
        for row in [ROWS[2], ROWS[3]] {
            let fields: Vec<&str> = row.split(' ').collect();
            assert_eq!(fields[3], "-", "the fixture's chat row carries a set");
            assert_eq!(fields[4], "-", "the fixture's chat row carries a clear");
        }
        let edited = [
            ROWS[0],
            ROWS[1],
            "chat a 4112 536870913 - 68437 2 -",
            ROWS[3],
        ];
        assert_eq!(
            render(&document(&ROWS, &capture())).expect("the dashes render"),
            render(&document(&edited, &capture())).expect("the word renders"),
            "a chat row's flag column changed the judgement"
        );
    }

    /// What closes the row count, now that no row bound is catalogued: the key
    /// set. A fifth row cannot name a viewer or an object outside `VIEWERS` and
    /// `KEYS`, and a repeat of one of the four pairs is refused where it
    /// arrives, so the map never grows past four entries. A count bound placed
    /// above that could never fire here, and the eight that had been catalogued
    /// would not have misfired at a third viewer's six pairs: `rows.len() == 8`
    /// refuses the ninth distinct pair, a fifth viewer or three viewers over
    /// three keys.
    #[test]
    fn the_row_count_is_closed_by_the_key_set() {
        let repeated = parse_recording(&recording(&[
            ROWS[0],
            ROWS[1],
            ROWS[2],
            ROWS[3],
            "owner a 4115 - - 0 0 -",
        ]))
        .expect_err("a repeated pair must be refused");
        assert!(
            repeated.contains("repeats the owner row for object a"),
            "{repeated}"
        );
        let stranger = parse_recording(&recording(&[
            ROWS[0],
            ROWS[1],
            ROWS[2],
            ROWS[3],
            "third a 4115 - - 0 0 -",
        ]))
        .expect_err("an unknown viewer must be refused");
        assert!(stranger.contains("an unknown viewer"), "{stranger}");
    }

    /// The byte bound is the one bound on this file that can fire, and it fires
    /// before the read allocates the whole file: the handle is asked for the
    /// bound plus one byte, so the refusal costs that one byte.
    #[test]
    fn a_recording_past_its_byte_bound_is_refused() {
        let dir = ferroan_testkit::TempDir::new("ferroan-temp-object-bytes");
        let path = dir.path().join("region.temp-objects.txt");
        std::fs::write(&path, vec![b'#'; RECORDING_BYTES as usize + 1]).unwrap();
        let error = read_recording(&path).unwrap_err();
        assert!(
            error.contains(ferroan_diag::LIVE_TEMP_OBJECT_RECORDING_BYTES),
            "{error}"
        );
    }

    /// The two circuits are counted separately, so the pass line names both. A
    /// run whose owner took two kill datagrams and whose second viewer took five
    /// still passes `first_died_on_every_viewer`, and the line must not answer
    /// that with the owner's figure under words claiming every viewer.
    #[test]
    fn the_pass_line_names_both_circuits_when_their_counts_differ() {
        let killed = [
            Killed {
                viewer: "owner",
                packets: 2,
                time: "in-window",
            },
            Killed {
                viewer: "chat",
                packets: 5,
                time: "in-window",
            },
        ];
        let line = pass_line(530, &killed, Path::new("/run/temp-objects/judgement.json"));
        assert!(line.contains("2 kill datagram(s) on owner"), "{line}");
        assert!(line.contains("5 kill datagram(s) on chat"), "{line}");
        assert!(
            !line.contains("each viewer"),
            "the line claims a figure for viewers it did not count: {line}"
        );
    }
}
