// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q491's parcel media and music recording against the pin:
//! `fixtures/script-oracle/parcel-media-music.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame.
//!
//! The four bindings are `llSetParcelMusicURL`, `llGetParcelMusicURL`,
//! `llParcelMediaCommandList` and `llParcelMediaQuery` (ids 49100 to 49103),
//! and the reference is `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`
//! 10886-11098 at Pin10 — Phlox, not YEngine (D124).
//!
//! ## Why the calls are driven on the frame's channel and not through an engine
//!
//! Every writing body ends in `ScriptSleep(2000)`, and Ferroan's engine serves
//! that sleep for real (`executor.cpp` 3201-3206 sets the script's sleep from
//! the answer's `sleep_ms`). A region start of a whole battery would therefore
//! park at its first case and never reach the second, so this
//! replay drives the four calls the way the bridge's shim does —
//! `Request::ScriptScene` on the frame thread, which is the request the shim
//! posts and the frame answers (D39) — one case at a time, off the recording's
//! own `call` lines. The state those calls read and write is installed from the
//! recording beside them, and every answer, shout, stored field and packet the
//! pin's run produced is compared.
//!
//! Two sections are replayed through the production region start as well, and
//! between them they read the sleep from both sides. `owned-music` admits its
//! gate and its second case writes, so the drive parks on the pin's
//! `ScriptSleep(2000)` (10893) and the test asserts the hold is two seconds;
//! `other-owner` refuses its gate on every case and a refusal runs no sleep
//! (10890, 10909, 11067), so that battery runs to its last case and the test
//! asserts `finished`, a zero hold and all fifteen of its says. Both go through
//! the entry the production region start runs — the binding, the shim, the
//! frame and the stored parcel — and that is the end-to-end wiring check.
//!
//! A third and fourth drive covers the one call those two cannot reach: every
//! case of the command script ends in the walk's own `ScriptSleep(2000)`
//! (11059), so `llParcelMediaCommandList`'s `args=l` trampoline is otherwise
//! never run by an engine. `the_command_walks_list_reaches_the_body_through_the_region_start`
//! runs two of the recording's own cases — `cmd-stop`, the smallest list that
//! sends, and `cmd-walk`, the thirteen-element one that sends both packets — cut
//! out of the recorded script's bytes and tied to the pin by each `case` line's
//! hash, one region start each, and compares the packets every seated viewer
//! received against the recording's `sent` lines.
//!
//! The recording carries no parcel-less section, so the four bodies' nil-land
//! branches are read off the C# instead: `PhloxEngine.ParcelAllowsScripts`
//! (`PhloxEngine.cs` 1487-1494) answers false for no parcel, the engine never
//! starts a script on a parcel-less position, and
//! `no_parcel_under_the_part_refuses_and_reads_empty` drives the four calls on
//! a frame that carries no parcel map — the shape `region_identity_replay.rs`'s
//! gone-part test takes for a rule a recording cannot carry.
//!
//! ## What each case compares
//!
//! A case says exactly one line on channel 0, `"name " + answer`, where the
//! answer is rendered the way the case's own LSL expression renders it: `raw`
//! is the answer's text or nothing for a void, `dump:<sep>` is
//! `llDumpList2String` over a list answer, and `list` is LSL's `(string)` cast
//! of one, which concatenates the elements with no separator. The last call of
//! a case is the one its say renders; the calls before it are the writes whose
//! effect the say reads back. Shouts ride the pin's DEBUG_CHANNEL and are
//! compared as their own sequence, in order.
//!
//! The `sent` lines carry the two packets the pin's body sends to the parcel's
//! viewers (`LLClientView.SendParcelMediaUpdate` 13081-13097 and
//! `SendParcelMediaCommand` 13071-13079), which is the row's live clause made
//! readable: a walk that reached nobody and one that reached the wrong agent
//! both say nothing at all on channel 0. The `stored` lines carry the nine
//! fields the land holds after the section, read off the same land objects the
//! calls wrote. Seven are read back through the two interfaces this row binds —
//! `llGetParcelMusicURL` for the music url and the query's five codes for six
//! media fields — and the two the query has no code for, `media-auto-scale` and
//! `media-loop`, through `Request::ParcelProperties`, the one frame-thread read
//! that answers the live map a write replaces (`pmm_live_media`).
//!
//! `parcel-music.lsl`, `parcel-commands.lsl` and `parcel-query.lsl` are the
//! three scripts the recording is of, each with its `-cases.txt` name and
//! expression list; the recording's own `script` line ties each section to one
//! of the three, and `parcel-media-music.sha256` covers the recording.

use super::*;
use ferroan_scripting::{ListValue, RegionNote, SceneArgs, SessionId};
use std::sync::atomic::{AtomicBool, Ordering};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PMM_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for one answer or the region start's says.
const PMM_WAIT: Duration = Duration::from_secs(60);

/// The replay's part and the item its script runs in, distinct from every
/// other replay's ids.
const PMM_PART: u128 = 0x4910_0001;
const PMM_ITEM: u128 = 0x4910_0011;

/// The DEBUG_CHANNEL the pin's `ShoutError` speaks on (`LSL_Constants.cs` 670,
/// `0x7FFFFFFF`), the channel the recording's shout lines carry.
const PMM_DEBUG_CHANNEL: i32 = 0x7FFFFFFF;

/// The nine stored fields, in the order the recording writes them.
const PMM_STORED_FIELDS: [&str; 9] = [
    "music-url",
    "media-url",
    "media-id",
    "media-auto-scale",
    "media-type",
    "media-desc",
    "media-width",
    "media-height",
    "media-loop",
];

/// The thirteen `ParcelMediaCommandEnum` names (`ParcelMediaCommandEnum.cs`
/// 30-45), which the pin's `Enum.Parse(...).ToString()` rendered into the
/// `NotImplemented` shout and the recorded `sent command` line both carry.
const PMM_COMMAND_NAMES: [&str; 13] = [
    "Stop",
    "Pause",
    "Play",
    "Loop",
    "Texture",
    "Url",
    "Time",
    "Agent",
    "Unload",
    "AutoAlign",
    "Type",
    "Size",
    "Desc",
];

// ── The recording ────────────────────────────────────────────────────────────

/// One `call` line: the name the script called, how its answer is rendered into
/// the case's say, and its argument.
#[derive(Debug)]
struct PmmCall {
    func: String,
    render: String,
    arg: String,
}

/// One recorded case: its name, the hash of its statements and the calls it
/// makes in order.
#[derive(Debug)]
struct PmmCase {
    name: String,
    hash: String,
    calls: Vec<PmmCall>,
}

/// One `parcel` line: a band of integer metres and the land data the pin's
/// bodies read and wrote on it.
#[derive(Debug, Clone)]
struct PmmBand {
    min_x: i32,
    max_x: i32,
    id: Uuid,
    owner: Uuid,
    group: Uuid,
    group_owned: bool,
    flags: u32,
    music_url: Vec<u8>,
    media_url: Vec<u8>,
    media_id: Uuid,
    media_auto_scale: u8,
    media_type: Vec<u8>,
    media_description: Vec<u8>,
    media_width: i32,
    media_height: i32,
    media_loop: bool,
}

/// One recorded section: its head, its cases, its says and shouts in order,
/// its sends, the nine stored fields of every band and the state the engine
/// left the script in.
#[derive(Debug)]
struct PmmSection {
    name: String,
    engine: String,
    script: String,
    cases: Vec<PmmCase>,
    bands: Vec<PmmBand>,
    part_owner: Option<Uuid>,
    part_position: Option<[f32; 3]>,
    agents: Vec<(Uuid, Uuid)>,
    says: Vec<Vec<u8>>,
    shouts: Vec<Vec<u8>>,
    sent: Vec<String>,
    stored: Vec<Vec<(String, String)>>,
    wake: Option<String>,
    state: Option<String>,
    queue: Option<usize>,
}

impl PmmSection {
    fn new(name: String) -> Self {
        Self {
            name,
            engine: String::new(),
            script: String::new(),
            cases: Vec::new(),
            bands: Vec::new(),
            part_owner: None,
            part_position: None,
            agents: Vec::new(),
            says: Vec::new(),
            shouts: Vec::new(),
            sent: Vec::new(),
            stored: Vec::new(),
            wake: None,
            state: None,
            queue: None,
        }
    }
}

/// The whole recording: its sections and the three scripts it is of.
struct PmmRecording {
    sections: Vec<PmmSection>,
    scripts: Vec<(&'static str, &'static str)>,
}

impl PmmRecording {
    fn section(&self, name: &str) -> &PmmSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    /// The script source one section ran, tied by its own hash line.
    fn source(&self, section: &PmmSection) -> &'static str {
        self.scripts
            .iter()
            .find(|(source, _)| pmm_sha256(source.as_bytes()) == section.script)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section ran a script the recording does not hold",
                    section.name
                )
            })
            .0
    }
}

/// A recorded uuid, or a panic naming the malformed one.
fn parse_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("a recording uuid is malformed: {error}"))
}

/// A recorded hex field's bytes.
fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[2 * index..2 * index + 2], 16)
                .unwrap_or_else(|error| panic!("a recording hex field is malformed: {error}"))
        })
        .collect()
}

/// One script's statements split back into its cases, in the order the script
/// runs them. `CaseScript` writes the shell around the cases' own statements
/// and nothing between them, so a case ends at the `llSay` line that names it
/// and the lines above it are the writes it ran first.
fn pmm_case_sources(source: &str, names: &[String]) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    assert!(
        lines.len() >= 6,
        "a recording script is shorter than its shell"
    );
    assert_eq!(lines[0], "default", "the script does not open a state");
    assert_eq!(lines[1], "{");
    assert_eq!(lines[2], "    state_entry()");
    assert_eq!(lines[3], "    {");
    assert_eq!(lines[lines.len() - 2], "    }");
    assert_eq!(lines[lines.len() - 1], "}");
    let mut groups: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in &lines[4..lines.len() - 2] {
        current.push(line);
        if groups.len() == names.len() {
            continue;
        }
        let marker = format!("llSay(0, \"{} \"", names[groups.len()]);
        if line.contains(&marker) {
            groups.push(current.join("\n"));
            current.clear();
        }
    }
    assert!(
        current.is_empty(),
        "the script's last case carries no say line naming it"
    );
    assert_eq!(
        groups.len(),
        names.len(),
        "the script holds {} cases, the recording names {}",
        groups.len(),
        names.len()
    );
    groups
}

fn pmm_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The section a line belongs to: every line but `pin` belongs to the section
/// above it, and a line before any section fails the test.
fn pmm_current(sections: &mut [PmmSection]) -> &mut PmmSection {
    sections
        .last_mut()
        .expect("a parcel-media-music.txt line before any section")
}

/// Split a recording line's words, the first of which is the line's name.
fn pmm_words<'a>(line: &'a str) -> (String, std::str::Split<'a, char>) {
    let mut words = line.split(' ');
    let name = words.next().unwrap_or_default().to_owned();
    (name, words)
}

/// The remaining words as a vector, asserting there are exactly `count` of
/// them and naming the line when there are not.
fn pmm_fields<'a>(mut words: std::str::Split<'a, char>, count: usize, line: &str) -> Vec<&'a str> {
    let fields: Vec<&str> = words.by_ref().collect();
    assert_eq!(
        fields.len(),
        count,
        "a {line} carries {} fields, not {count}",
        fields.len()
    );
    assert!(words.next().is_none(), "a {line} has extra words");
    fields
}

/// One field of a line, or a panic naming the line.
fn pmm_field<'a>(words: &mut std::str::Split<'a, char>, what: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} field is missing"))
}

fn pmm_bool(text: &str, what: &str) -> bool {
    match text {
        "true" => true,
        "false" => false,
        other => panic!("a {what} field holds {other}"),
    }
}

fn pmm_number<T: std::str::FromStr>(text: &str, what: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    text.parse()
        .unwrap_or_else(|error| panic!("a {what} field is not a number: {error:?}"))
}

/// A hex field, asserted to hold only hex digits so a stray separator in the
/// recording fails here rather than as a wrong compare.
fn pmm_hex(text: &str, what: &str) -> Vec<u8> {
    assert!(
        text.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "a {what} field is not hex: {text}"
    );
    hex_decode(text)
}

/// The recording, its digest and its six input files, every tie checked: the
/// digest over the recording, the pin, the engine, the script hash per section
/// against the three sources, the shape of every line, and the facts the row
/// names — one channel-0 say per case, nine stored fields per band, an empty
/// queue and a `Waiting` script at the end of every section.
fn pmm_recording() -> PmmRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/parcel-media-music.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/parcel-media-music.sha256");
    assert_eq!(
        pmm_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let scripts: Vec<(&'static str, &'static str)> = vec![
        (
            include_str!("../../../../../fixtures/script-oracle/parcel-music.lsl"),
            "parcel-music.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/parcel-commands.lsl"),
            "parcel-commands.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/parcel-query.lsl"),
            "parcel-query.lsl",
        ),
    ];

    let mut sections: Vec<PmmSection> = Vec::new();
    let mut cases: Vec<PmmCase> = Vec::new();
    let mut stored: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let (name, mut words) = pmm_words(line);
        match name.as_str() {
            "pin" => {
                assert!(sections.is_empty(), "a pin line follows a section");
                assert_eq!(
                    pmm_field(&mut words, "pin"),
                    PMM_PIN,
                    "parcel-media-music.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "section" => {
                // The cases collected above belong to the section above this
                // line, and so do the stored fields' bands.
                if let Some(previous) = sections.last_mut() {
                    previous.cases = std::mem::take(&mut cases);
                    assert!(stored.is_empty(), "stored fields outlive their section");
                }
                sections.push(PmmSection::new(pmm_field(&mut words, "section").to_owned()));
                assert!(words.next().is_none(), "a section line has extra words");
            }
            "engine" => {
                let section = pmm_current(&mut sections);
                section.engine = pmm_field(&mut words, "engine").to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            "script" => {
                let section = pmm_current(&mut sections);
                section.script = pmm_field(&mut words, "script").to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
            }
            "case" => {
                let case_name = pmm_field(&mut words, "case").to_owned();
                let hash = pmm_field(&mut words, "case").to_owned();
                assert!(words.next().is_none(), "a case line has extra words");
                cases.push(PmmCase {
                    name: case_name,
                    hash,
                    calls: Vec::new(),
                });
            }
            "call" => {
                let func = pmm_field(&mut words, "call").to_owned();
                let render = pmm_field(&mut words, "call").to_owned();
                let arg = pmm_field(&mut words, "call").to_owned();
                assert!(words.next().is_none(), "a call line has extra words");
                assert!(
                    matches!(
                        func.as_str(),
                        "llGetParcelMusicURL"
                            | "llSetParcelMusicURL"
                            | "llParcelMediaCommandList"
                            | "llParcelMediaQuery"
                    ),
                    "a call line names {func}"
                );
                cases
                    .last_mut()
                    .expect("a call line before any case")
                    .calls
                    .push(PmmCall { func, render, arg });
            }
            "parcel" => {
                let section = pmm_current(&mut sections);
                let fields = pmm_fields(words, 16, "parcel");
                let number =
                    |text: &str, what: &str| -> i64 { pmm_number(text, &format!("parcel {what}")) };
                let min_x = number(fields[0], "minX");
                let max_x = number(fields[1], "maxX");
                assert!(
                    min_x >= 0 && max_x > min_x && max_x <= 256,
                    "a parcel band [{min_x}, {max_x}) is outside the region"
                );
                section.bands.push(PmmBand {
                    min_x: i32::try_from(min_x).expect("the band bound is inside the region"),
                    max_x: i32::try_from(max_x).expect("the band bound is inside the region"),
                    id: parse_uuid(fields[2]),
                    owner: parse_uuid(fields[3]),
                    group: parse_uuid(fields[4]),
                    group_owned: pmm_bool(fields[5], "parcel isGroupOwned"),
                    flags: u32::try_from(number(fields[6], "flags"))
                        .expect("the flags are not negative"),
                    music_url: pmm_hex(fields[7], "parcel musicURL"),
                    media_url: pmm_hex(fields[8], "parcel mediaURL"),
                    media_id: parse_uuid(fields[9]),
                    media_auto_scale: u8::try_from(number(fields[10], "mediaAutoScale"))
                        .expect("the auto-scale byte is not outside its range"),
                    media_type: pmm_hex(fields[11], "parcel mediaType"),
                    media_description: pmm_hex(fields[12], "parcel mediaDescription"),
                    media_width: i32::try_from(number(fields[13], "mediaWidth"))
                        .expect("the width is outside an i32"),
                    media_height: i32::try_from(number(fields[14], "mediaHeight"))
                        .expect("the height is outside an i32"),
                    media_loop: pmm_bool(fields[15], "parcel mediaLoop"),
                });
            }
            "part-owner" => {
                let section = pmm_current(&mut sections);
                section.part_owner = Some(parse_uuid(pmm_field(&mut words, "part-owner")));
                assert!(words.next().is_none(), "a part-owner line has extra words");
            }
            "part-position" => {
                let section = pmm_current(&mut sections);
                let fields = pmm_fields(words, 3, "part-position");
                let float = |text: &str, what: &str| -> f32 {
                    pmm_number(text, &format!("part-position {what}"))
                };
                section.part_position = Some([
                    float(fields[0], "X"),
                    float(fields[1], "Y"),
                    float(fields[2], "Z"),
                ]);
            }
            "agent" => {
                let section = pmm_current(&mut sections);
                let fields = pmm_fields(words, 2, "agent");
                section
                    .agents
                    .push((parse_uuid(fields[0]), parse_uuid(fields[1])));
            }
            "said" => {
                let section = pmm_current(&mut sections);
                let channel: i32 = pmm_field(&mut words, "said channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = pmm_hex(pmm_field(&mut words, "said hex"), "said");
                assert!(words.next().is_none(), "a said line has extra words");
                if channel == 0 {
                    section.says.push(bytes);
                } else {
                    assert_eq!(
                        channel, PMM_DEBUG_CHANNEL,
                        "the recording holds a say on channel {channel}"
                    );
                    section.shouts.push(bytes);
                }
            }
            "sent" => {
                let section = pmm_current(&mut sections);
                // `sent update` carries the eight fields of
                // `LLClientView.SendParcelMediaUpdate` (13081-13097) beside the
                // agent and the word; `sent command` carries
                // `SendParcelMediaCommand`'s three (13071-13079) beside the
                // agent, the word, the enum's name and its number.
                let kind = pmm_field(&mut words, "sent kind").to_owned();
                match kind.as_str() {
                    "update" => {
                        let fields = pmm_fields(words, 9, "sent update");
                        assert!(
                            parse_uuid(fields[0]).to_string() == fields[0],
                            "a sent update's agent is not a uuid"
                        );
                        pmm_hex(fields[1], "sent update mediaURL");
                        parse_uuid(fields[2]);
                        pmm_number::<u8>(fields[3], "sent update mediaAutoScale");
                        pmm_hex(fields[4], "sent update mediaType");
                        pmm_hex(fields[5], "sent update mediaDesc");
                        pmm_number::<i32>(fields[6], "sent update mediaWidth");
                        pmm_number::<i32>(fields[7], "sent update mediaHeight");
                        pmm_number::<u8>(fields[8], "sent update mediaLoop");
                    }
                    "command" => {
                        let fields = pmm_fields(words, 5, "sent command");
                        parse_uuid(fields[0]);
                        pmm_number::<u32>(fields[1], "sent command flags");
                        assert!(
                            PMM_COMMAND_NAMES.contains(&fields[2]),
                            "a sent command names {}",
                            fields[2]
                        );
                        let code = pmm_number::<i32>(fields[3], "sent command");
                        assert_eq!(
                            PMM_COMMAND_NAMES.get(usize::try_from(code).unwrap_or(usize::MAX)),
                            Some(&fields[2]),
                            "a sent command's name and number disagree"
                        );
                        pmm_number::<f32>(fields[4], "sent command time");
                    }
                    other => panic!("a sent line is neither an update nor a command: {other}"),
                }
                // The line as the recorder wrote it, which is what the frame's
                // own packets are rendered back into and compared against.
                section.sent.push(line.to_owned());
            }
            "stored" => {
                let field = pmm_field(&mut words, "stored field").to_owned();
                let value = pmm_field(&mut words, "stored value").to_owned();
                assert!(words.next().is_none(), "a stored line has extra words");
                stored.push((field, value));
            }
            "wake" => {
                let section = pmm_current(&mut sections);
                section.wake = Some(pmm_field(&mut words, "wake").to_owned());
                assert!(words.next().is_none(), "a wake line has extra words");
            }
            "state" => {
                let section = pmm_current(&mut sections);
                section.state = Some(pmm_field(&mut words, "state").to_owned());
                assert!(words.next().is_none(), "a state line has extra words");
            }
            "queue" => {
                let section = pmm_current(&mut sections);
                section.queue = Some(
                    pmm_field(&mut words, "queue")
                        .parse::<usize>()
                        .expect("the queue count is a number"),
                );
                assert!(words.next().is_none(), "a queue line has extra words");
            }
            other => panic!("parcel-media-music.txt holds an unknown line: {other:?}"),
        }
        // The nine stored fields of one band end where the next band's begin,
        // so the recording's per-band groups are cut here rather than trusted
        // to arrive in one run.
        if stored.len() == PMM_STORED_FIELDS.len()
            && stored
                .iter()
                .enumerate()
                .all(|(index, (field, _))| *field == PMM_STORED_FIELDS[index])
        {
            let section = pmm_current(&mut sections);
            section.stored.push(std::mem::take(&mut stored));
        }
    }

    if let Some(last) = sections.last_mut() {
        last.cases = std::mem::take(&mut cases);
    }

    // The shape the oracle's own run produced.
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "owned-music",
            "owned-commands",
            "owned-query",
            "other-owner",
            "group-owned",
            "group-id",
            "no-agent",
        ],
        "the recording is not the shape the oracle runs"
    );
    for section in &sections {
        assert_eq!(section.engine, "InWorldz.Phlox", "{}", section.name);
        let source = scripts
            .iter()
            .find(|(source, _)| pmm_sha256(source.as_bytes()) == section.script)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section ran a script the recording does not hold",
                    section.name
                )
            })
            .0;
        // The case hashes tie the recording to the script's own statements: a
        // case whose statements moved, were reordered or were edited without
        // the recording being regenerated fails here by name.
        let names: Vec<String> = section.cases.iter().map(|case| case.name.clone()).collect();
        for (case, statements) in section.cases.iter().zip(pmm_case_sources(source, &names)) {
            assert_eq!(
                pmm_sha256(statements.as_bytes()),
                case.hash,
                "the {} section's {} case does not match its statements in the script",
                section.name,
                case.name
            );
        }
        assert!(!section.cases.is_empty(), "{}", section.name);
        for case in &section.cases {
            assert!(
                !case.calls.is_empty(),
                "the {} section's {} case calls nothing",
                section.name,
                case.name
            );
            let last = case.calls.last().expect("a case with a last call");
            assert!(
                matches!(
                    last.func.as_str(),
                    "llGetParcelMusicURL" | "llParcelMediaQuery"
                ),
                "the {} section's {} case says the answer of {}",
                section.name,
                case.name,
                last.func
            );
        }
        assert_eq!(
            section.says.len(),
            section.cases.len(),
            "the {} section said {} lines, its script holds {} cases",
            section.name,
            section.says.len(),
            section.cases.len()
        );
        assert_eq!(
            section.stored.len(),
            section.bands.len(),
            "the {} section stores {} band groups over {} bands",
            section.name,
            section.stored.len(),
            section.bands.len()
        );
        // The three lines under the section are the oracle engine's own end
        // state, read to prove the battery ran to its last case rather than
        // parking on one: `queue` empty, the script `Waiting`, and nothing
        // left on the wake queue. They are the recording's shape and not the
        // port's answer — the replay drives the frame's scene-call channel and
        // never runs LSL — which is what `state` and `queue` already were, so
        // `wake` joins them rather than standing alone as a parsed field.
        assert_eq!(section.queue, Some(0), "{}", section.name);
        assert_eq!(
            section.wake.as_deref(),
            Some("none"),
            "the {} section left a wake behind",
            section.name
        );
        assert_eq!(
            section.state.as_deref(),
            Some("Waiting"),
            "the {} section left the script {}",
            section.name,
            section.state.as_deref().unwrap_or("nowhere")
        );
        assert!(
            section.part_owner.is_some() && section.part_position.is_some(),
            "{}",
            section.name
        );
        for (agent, parcel) in &section.agents {
            assert!(
                section.bands.iter().any(|band| &band.id == parcel),
                "the {} section seats {agent} on a parcel it does not carry",
                section.name
            );
        }
    }
    // The three scripts, each ran by at least one section, and the two the
    // query battery reads back are the ones the command battery wrote.
    for (source, name) in &scripts {
        assert!(
            sections
                .iter()
                .any(|section| pmm_sha256(source.as_bytes()) == section.script),
            "{name} ran in no section"
        );
    }

    PmmRecording { sections, scripts }
}
// ── The frame ────────────────────────────────────────────────────────────────

/// One seated viewer and the feed its packets land on.
struct PmmViewer {
    agent: Uuid,
    feed: Arc<ViewerFeed>,
}

/// The band a recorded agent is stamped on.
fn pmm_band(section: &PmmSection, id: Uuid) -> &PmmBand {
    section
        .bands
        .iter()
        .find(|band| band.id == id)
        .unwrap_or_else(|| {
            panic!(
                "the {} section seats an agent on an unknown parcel",
                section.name
            )
        })
}

/// A frame holding exactly the state one recorded section names, installed the
/// way the production region start installs it: the parcels, the stored part
/// the calls are made for, and one attached, logged-in viewer per recorded
/// agent, standing inside the band the recording stamps it on.
fn pmm_frame(section: &PmmSection) -> (TerrainFrame, Vec<PmmViewer>) {
    let bands: Vec<crate::parcels::ParcelMediaBand> = section
        .bands
        .iter()
        .map(|band| crate::parcels::ParcelMediaBand {
            min_x: band.min_x,
            max_x: band.max_x,
            id: band.id,
            owner: band.owner,
            group: band.group,
            group_owned: band.group_owned,
            flags: band.flags,
            media_url: String::from_utf8_lossy(&band.media_url).into_owned(),
            media_id: band.media_id,
            media_auto_scale: band.media_auto_scale,
            media_type: String::from_utf8_lossy(&band.media_type).into_owned(),
            media_description: String::from_utf8_lossy(&band.media_description).into_owned(),
            media_width: band.media_width,
            media_height: band.media_height,
            media_loop: band.media_loop,
            music_url: String::from_utf8_lossy(&band.music_url).into_owned(),
        })
        .collect();
    let parcels = if bands.is_empty() {
        None
    } else {
        Some(crate::parcels::test_parcel_media_bands(&bands))
    };

    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PMM_PART);
    part.owner_id = section
        .part_owner
        .expect("every section records its part's owner");
    part.group_position = section
        .part_position
        .expect("every section records its part's position");
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(PMM_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);

    let frame = TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .expect("the frame builds");

    let mut viewers = Vec::new();
    for (agent, parcel) in &section.agents {
        let band = pmm_band(section, *parcel);
        let position = [
            (f64::from(band.min_x) + f64::from(band.max_x)) as f32 / 2.0,
            128.0,
            25.0,
        ];
        let feed = frame.new_feed();
        let seeds = Arc::new(AtomicBool::new(false));
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::clone(&seeds),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look_of(&agent.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: crate::GodController::default(),
        };
        frame
            .attach(*agent, link)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the attach answered");
        seeds.store(true, Ordering::Release);
        frame
            .handshake_reply(*agent, 0x7)
            .expect("the handshake answered");
        login(&frame, *agent, pose_at(position));
        reuse(&frame, *agent);
        wait_frames(&frame, 2);
        // The stamp itself is not readable from here — `Presence` carries the
        // pose and not the parcel — so the compare proves it: a frame whose
        // arrival did not stamp the presence onto the band it stands in would
        // send every packet to nobody, and the `sent` lines the sections that
        // do send record would not match. `the_owned_group_matches_the_pin`
        // requires those lines to be there at all, so the vacuous pass is
        // named rather than left to chance.
        viewers.push(PmmViewer {
            agent: *agent,
            feed,
        });
    }
    (frame, viewers)
}

// ── The calls ────────────────────────────────────────────────────────────────

/// The `PARCEL_MEDIA_COMMAND_*` constants the engine declares
/// (`LSL_Constants.cs` 585-597), whose values are
/// `ParcelMediaCommandEnum` (`ParcelMediaCommandEnum.cs` 30-45). The recording
/// names them rather than carrying their numbers, so a script that typed a
/// number and one that typed the name are the same call and both are read.
fn pmm_command_code(name: &str) -> i32 {
    let suffix = name
        .strip_prefix("PARCEL_MEDIA_COMMAND_")
        .unwrap_or_else(|| panic!("a call line names {name}, which is not a command constant"));

    match suffix {
        "STOP" => 0,
        "PAUSE" => 1,
        "PLAY" => 2,
        "LOOP" => 3,
        "TEXTURE" => 4,
        "URL" => 5,
        "TIME" => 6,
        "AGENT" => 7,
        "UNLOAD" => 8,
        "AUTO_ALIGN" => 9,
        "TYPE" => 10,
        "SIZE" => 11,
        "DESC" => 12,
        // The engine declares `PARCEL_MEDIA_COMMAND_LOOP_SET` (598) and the
        // enum does not name it, which is the pin's own gap: the walk's
        // `default` arm answers it.
        "LOOP_SET" => 13,
        other => panic!("{other} is not a PARCEL_MEDIA_COMMAND_ constant"),
    }
}

/// One recorded list element: `n:` a command constant's name, `v:` a numeric
/// literal as LSL types it and `s:` a string's bytes.
fn pmm_list_item(text: &str) -> ListValue {
    let (kind, value) = text
        .split_once(':')
        .unwrap_or_else(|| panic!("a list element has no kind: {text}"));
    match kind {
        "n" => ListValue::Int(pmm_command_code(value)),
        "v" => {
            if value.contains('.') {
                ListValue::Float(pmm_number(value, "a float list element"))
            } else {
                ListValue::Int(pmm_number(value, "an integer list element"))
            }
        }
        "s" => ListValue::Text(pmm_hex(value, "a string list element")),
        other => panic!("a list element is neither a name, a number nor a string: {other}"),
    }
}

/// The `SceneCall` the bridge's shim posts for one recorded call, with the
/// frame's own part as the owner and the recording's item as the session.
fn pmm_call(call: &PmmCall) -> SceneCall {
    let func = match call.func.as_str() {
        "llSetParcelMusicURL" => SCENE_SET_PARCEL_MUSIC_URL,
        "llGetParcelMusicURL" => SCENE_GET_PARCEL_MUSIC_URL,
        "llParcelMediaCommandList" => SCENE_PARCEL_MEDIA_COMMAND_LIST,
        "llParcelMediaQuery" => SCENE_PARCEL_MEDIA_QUERY,
        other => panic!("a call line names {other}, which this row does not bind"),
    };
    let args = match (call.arg.as_str(), call.func.as_str()) {
        ("-", _) => SceneArgs::default(),
        (arg, "llSetParcelMusicURL") => {
            let hex = arg
                .strip_prefix("s:")
                .unwrap_or_else(|| panic!("a music url argument is not text: {arg}"));
            SceneArgs {
                texts: vec![pmm_hex(hex, "a music url")],
                ..SceneArgs::default()
            }
        }
        (arg, _) => {
            let items = arg
                .strip_prefix("list:")
                .unwrap_or_else(|| panic!("a list argument is not a list: {arg}"));
            let parsed: Vec<ListValue> = if items.is_empty() {
                Vec::new()
            } else {
                items.split(';').map(pmm_list_item).collect()
            };
            SceneArgs {
                lists: vec![parsed],
                ..SceneArgs::default()
            }
        }
    };
    SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
        session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
        item: Some(Uuid::from_u128(PMM_ITEM)),
        args,
    }
}

/// One call answered on the frame's request channel: the request the shim
/// posts and the frame thread answers (D39).
fn pmm_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(PMM_WAIT).expect("the frame did not answer")
}

/// The live map's two media bytes under a part, read through
/// `Request::ParcelProperties` — the one frame-thread read that answers the map
/// a scene write replaces. `TerrainFrame::parcels()` answers the load-time copy
/// and cannot, and `llParcelMediaQuery` has no code for either field, so this
/// is the only interface that reaches them.
///
/// The box is two metres wide on the part's own position, so
/// `ParcelMap::properties_with` takes its single-parcel path — `at_metres` on
/// the box's west and south corner — and no scan or reply cap stands between
/// the request and the one element. The sink is installed and then cleared, so
/// the record holds this request's element alone and not an arrival's.
fn pmm_live_media(frame: &TerrainFrame, agent: Uuid, position: [f32; 3]) -> (String, String) {
    let sent = Arc::new(std::sync::Mutex::new(Vec::new()));
    let record = Arc::clone(&sent);
    frame
        .set_parcel_sender(Arc::new(move |_agent, bytes| {
            record.lock().unwrap().push(bytes.to_vec());
        }))
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame stopped before installing the parcel sink");
    sent.lock().unwrap().clear();
    frame
        .parcel_request(
            agent,
            crate::parcels::PropertiesRequest {
                west: position[0] - 1.0,
                south: position[1] - 1.0,
                east: position[0] + 1.0,
                north: position[1] + 1.0,
                sequence_id: 0,
                snap_selection: false,
            },
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame stopped before the parcel answer");
    let elements = sent.lock().unwrap().clone();
    assert_eq!(
        elements.len(),
        1,
        "the parcel request answered {} elements, not one",
        elements.len()
    );
    let text = String::from_utf8_lossy(&elements[0]).into_owned();
    let auto_scale = pmm_xml_boolean(&text, "MediaAutoScale");
    // `encode` writes both fields as a digit, while the recording carries the
    // auto-scale as a digit and the loop as a word.
    let media_loop = match pmm_xml_boolean(&text, "MediaLoop").as_str() {
        "1" => "true",
        "0" => "false",
        other => panic!("the parcel element's MediaLoop is {other}, not a boolean"),
    };
    (auto_scale, media_loop.to_owned())
}

/// One `<key>Name</key><boolean>N</boolean>` element's value, exactly as
/// `Xml::boolean` writes it: `1` or `0`.
fn pmm_xml_boolean(text: &str, name: &str) -> String {
    let open = format!("<key>{name}</key><boolean>");
    let start = text
        .find(&open)
        .unwrap_or_else(|| panic!("the parcel element holds no {name}"));
    let rest = &text[start + open.len()..];
    let end = rest
        .find('<')
        .unwrap_or_else(|| panic!("the parcel element's {name} does not close"));
    rest[..end].to_owned()
}

/// LSL's string form of one answer element, which is what both the dump and
/// the `(string)` cast render.
fn pmm_lsl_string(item: &ListValue) -> String {
    match item {
        ListValue::Null => String::new(),
        ListValue::Int(value) => value.to_string(),
        ListValue::Text(bytes) | ListValue::Key(bytes) => {
            String::from_utf8_lossy(bytes).into_owned()
        }
        other => {
            panic!("the pin's query arms answer integers, texts and keys, and this is {other:?}")
        }
    }
}

/// The bytes a case's `llSay` produced from one answer, under the rendering its
/// own `call` line names. A spoken answer's lines are the shim's to speak before
/// the call returns and are not part of what this renders, as the delayed
/// answer's sleep is not; the two `Spoken` variants exist for the prim-params
/// setter (Q504) and no parcel-media query answers one.
fn pmm_render(answer: &SceneAnswer, call: &PmmCall, case: &str) -> Vec<u8> {
    let value = match answer {
        SceneAnswer::Value(value) => value,
        SceneAnswer::ValueDelayed { value, .. } | SceneAnswer::ValueSpoken { value, .. } => value,
        SceneAnswer::Failed(reason)
        | SceneAnswer::FailedShouted {
            message: reason, ..
        }
        | SceneAnswer::FailedSpoken {
            message: reason, ..
        } => {
            panic!("the case {case} was refused, which the pin does not do: {reason}")
        }
    };
    let (mode, separator) = match call.render.split_once(':') {
        Some((mode, separator)) => (mode, Some(separator.to_owned())),
        None => (call.render.as_str(), None),
    };
    match mode {
        "raw" => match value {
            SceneValue::Text(bytes) => bytes.clone(),
            SceneValue::Void => Vec::new(),
            other => panic!("the case {case} answered {other:?}, which raw renders"),
        },
        "dump" | "list" => {
            let separator = match mode {
                "dump" => separator.unwrap_or_else(|| panic!("a dump line names no separator")),
                "list" => String::new(),
                _ => unreachable!("the modes above are the only two"),
            };
            let SceneValue::List(items) = value else {
                panic!("the case {case} answered {value:?}, which a list renders")
            };
            let joined: Vec<String> = items.iter().map(pmm_lsl_string).collect();
            if mode == "list" {
                joined.concat().into_bytes()
            } else {
                joined.join(&separator).into_bytes()
            }
        }
        other => panic!("a call line renders {other}"),
    }
}

/// The packets one viewer's feed holds, rendered into the lines the recording
/// carries, in the order the frame sent them.
fn pmm_sent_lines(agent: Uuid, feed: &ViewerFeed) -> Vec<String> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ParcelMediaUpdate(update) => Some(format!(
                "sent update {agent} {} {} {} {} {} {} {} {}",
                pmm_hex_text(&pmm_wire_text(&update.data_block.media_url)),
                update.data_block.media_id,
                update.data_block.media_auto_scale,
                pmm_hex_text(&pmm_wire_text(&update.data_block_extended.media_type)),
                pmm_hex_text(&pmm_wire_text(&update.data_block_extended.media_desc)),
                update.data_block_extended.media_width,
                update.data_block_extended.media_height,
                update.data_block_extended.media_loop,
            )),
            AvatarPacket::ParcelMediaCommandMessage(command) => Some(format!(
                "sent command {agent} {} {} {} {}",
                command.command_block.flags,
                PMM_COMMAND_NAMES
                    .get(usize::try_from(command.command_block.command).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or("unknown"),
                command.command_block.command,
                // `F(float)` is `ToString("R", InvariantCulture)` (`Program.cs`
                // 254), which is .NET's general format and not Rust's `Display`:
                // both write the shortest round-trippable digits, but .NET
                // switches to exponent form from exponent 9 and at -5 — `1E+20`,
                // `1E-07` — where `Display` writes the expanded decimal
                // `100000000000000000000`. So the time goes through the crate's
                // one verified renderer, `crate::wind_volumes::dotnet_general_text`,
                // which is `ferroan_format`'s port of
                // .NET 10's number formatting that `tools/format-oracle` records
                // and `dotnet_general_text_matches_the_strings_measured_on_net_10`
                // pins against the measured capture (docs/found/Q570.md). The
                // two agree on the plain decimals this row's other cases carry
                // and not on an exponent form, which is what `cmd-time-exponent`
                // is for: its `sent command` line's time is `1E+20`, and a port
                // rendering it with `Display` reads `100000000000000000000`
                // against the same recording line.
                crate::wind_volumes::dotnet_general_text(command.command_block.time),
            )),
            _ => None,
        })
        .collect()
}

/// The packet's text field as the pin's server-side call handed it to the
/// mock. Q661's builder writes the three text fields of a `ParcelMediaUpdate`
/// through `parcel_media::string_to_bytes`, which carries the terminator the
/// captured datagrams show, and the pin's `SendParcelMediaUpdate` hands its
/// client the same three strings unterminated (`LLClientView.cs`
/// 13081-13097) — which is what the recording's `sent update` lines carry, the
/// mock reading the arguments and not the packet. The terminator itself is
/// Q661's to prove: `cargo test -p ferroan-client
/// the_parcel_media_packets_match_the_pinned_sender` compares the whole
/// datagram against the capture.
fn pmm_wire_text(bytes: &[u8]) -> Vec<u8> {
    match bytes.last() {
        Some(0) => bytes[..bytes.len() - 1].to_vec(),
        _ => bytes.to_vec(),
    }
}

/// Lowercase hex, the shape `Convert.ToHexString(...).ToLowerInvariant()`
/// writes (`Program.cs` 256) and the recording carries.
fn pmm_hex_text(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// ── The compare ──────────────────────────────────────────────────────────────

/// One recorded section, driven case by case on `frame`: every call on the
/// frame's own channel, every say compared to the case's recorded line, the
/// shouts compared in order, the nine stored fields of every band and the two
/// packets every seated viewer was sent. The feeds are drained here, so a group
/// of sections run over one frame each records its own sends the way the
/// oracle's `sent.Skip(from)` does.
fn pmm_run(frame: &TerrainFrame, viewers: &[PmmViewer], section: &PmmSection) {
    let mut shouts: Vec<String> = Vec::new();
    let mut say_index = 0;
    for case in &section.cases {
        let mut last = None;
        for call in &case.calls {
            let answer = pmm_answer(frame, pmm_call(call));
            if let SceneAnswer::ValueDelayed {
                shout: Some(shout), ..
            } = &answer
            {
                shouts.push(shout.clone());
            }
            last = Some(answer);
        }
        let answer = last.expect("a case with no calls");
        let rendered = pmm_render(
            &answer,
            case.calls.last().expect("a case with no calls"),
            &case.name,
        );
        let mut expected = format!("{} ", case.name).into_bytes();
        expected.extend_from_slice(&rendered);
        let want = section
            .says
            .get(say_index)
            .unwrap_or_else(|| panic!("the {} section ran past its last say", section.name));
        say_index += 1;
        assert_eq!(
            expected,
            *want,
            "case {} of {}: Ferroan says {}, the pin recorded {}",
            case.name,
            section.name,
            String::from_utf8_lossy(&expected),
            String::from_utf8_lossy(want)
        );
    }
    assert_eq!(
        say_index,
        section.says.len(),
        "the {} section's cases do not line up with its says",
        section.name
    );

    // The shouts, the pin's DEBUG_CHANNEL lines, in the order they were spoken.
    let recorded: Vec<String> = section
        .shouts
        .iter()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    assert_eq!(shouts, recorded, "the {} section's shouts", section.name);

    // The stored fields. The frame's own parcel handle is the **load-time**
    // copy and not the live map a write replaces (`TerrainFrame::parcels`,
    // frame.rs 3371-3373, and the same split every parcel edit makes), so the
    // band the part stands in is read back through the two reads this row
    // binds — `llGetParcelMusicURL` for the music url and the query's five
    // codes for the six media fields — which is the same interface the
    // recording's own read-back cases went through. The two the query has no
    // code for, `media-auto-scale` and `media-loop`, are read off the live map
    // through `Request::ParcelProperties` further down.
    let position = section
        .part_position
        .expect("every section records its position");
    let part_band = section
        .bands
        .iter()
        .find(|band| position[0] >= band.min_x as f32 && (position[0] as i32) < band.max_x)
        .expect("the part stands in no recorded band");
    let music = pmm_answer(
        frame,
        pmm_call(&PmmCall {
            func: "llGetParcelMusicURL".to_owned(),
            render: "raw".to_owned(),
            arg: "-".to_owned(),
        }),
    );
    let music_text = match music {
        SceneAnswer::Value(SceneValue::Text(bytes)) => pmm_hex_text(&bytes),
        other => panic!("llGetParcelMusicURL answered {other:?} after the section"),
    };
    let query = pmm_answer(
        frame,
        pmm_call(&PmmCall {
            func: "llParcelMediaQuery".to_owned(),
            render: "dump:|".to_owned(),
            arg: "list:n:PARCEL_MEDIA_COMMAND_URL;n:PARCEL_MEDIA_COMMAND_TEXTURE;".to_owned()
                + "n:PARCEL_MEDIA_COMMAND_TYPE;n:PARCEL_MEDIA_COMMAND_DESC;"
                + "n:PARCEL_MEDIA_COMMAND_SIZE",
        }),
    );
    let fields: Vec<String> = match query {
        SceneAnswer::Value(SceneValue::List(items))
        | SceneAnswer::ValueDelayed {
            value: SceneValue::List(items),
            ..
        } => items.iter().map(pmm_lsl_string).collect(),
        other => panic!("llParcelMediaQuery answered {other:?} after the section"),
    };
    let refused = fields.is_empty();
    if refused {
        // The gate refused, so no case of this section wrote the band: five
        // valid codes always answer six fields, and the empty list is the
        // refusal at 11067-11068. The band holds the state its `parcel` line
        // installed, and the music url with it — `llGetParcelMusicURL` reads
        // no gate (10896-10902), so it answers the stored value either way.
        assert_eq!(
            music_text,
            pmm_hex_text(&part_band.music_url),
            "the {} section's stored music-url moved on a refusal",
            section.name
        );
    } else {
        assert_eq!(
            fields.len(),
            6,
            "the read-back answered {} fields, not six",
            fields.len()
        );
    }
    let recorded: Vec<(String, String)> = section
        .stored
        .iter()
        .enumerate()
        .filter(|(index, _)| section.bands[*index].id == part_band.id)
        .flat_map(|(_, group)| group.iter().cloned())
        .collect();
    let by_field = |name: &str| -> String {
        recorded
            .iter()
            .find(|(field, _)| field == name)
            .unwrap_or_else(|| panic!("the {} section stores no {name}", section.name))
            .1
            .clone()
    };
    if !refused {
        // The recording carries the four text fields as hex, the way it
        // carries every text field of a `parcel` and `stored` line.
        let hexed = [
            pmm_hex_text(fields[0].as_bytes()),
            fields[1].clone(),
            pmm_hex_text(fields[2].as_bytes()),
            pmm_hex_text(fields[3].as_bytes()),
            fields[4].clone(),
            fields[5].clone(),
        ];
        for (field, value) in [
            ("media-url", hexed[0].as_str()),
            ("media-id", hexed[1].as_str()),
            ("media-type", hexed[2].as_str()),
            ("media-desc", hexed[3].as_str()),
            ("media-width", hexed[4].as_str()),
            ("media-height", hexed[5].as_str()),
        ] {
            assert_eq!(
                value,
                by_field(field),
                "the {} section stored {field} {value}, the pin recorded {}",
                section.name,
                by_field(field)
            );
        }
    }

    // `media-loop` is never written by this row: 11040-11046 writes seven
    // fields and not `MediaLoop`, so every band's stored group holds the value
    // its `parcel` line installed and the recording is asserted to say so.
    //
    // That loop is a check on the recording's own two line families and
    // **not** on the port, and the mutation battery measured it: adding
    // `parcel.media_loop = loop_byte != 0;` to the write branch left all seven
    // tests green, because neither stored byte is reachable from any interface
    // this row binds. `llParcelMediaQuery` has no code for either (its thirteen
    // arms at 11074-11093 name url, desc, texture, type and size), and the
    // walk's two locals start where the land cannot feed them back inside one
    // walk: `byte loop = 0;` at 10912 is a constant, and `bool autoAlign =
    // landData.MediaAutoScale != 0;` at 10916 is read once before the walk and
    // then overwritten by its own argument, so the wire byte on a `sent update`
    // line is the local's and not the land's — the per-viewer comparison below
    // pins the walk's argument handling and not the stored field.
    // `TerrainFrame::parcels()` (frame.rs 3371-3373) answers the load-time copy
    // a write does not replace, so the frame's own handle cannot read it
    // either.
    for (band, group) in section.bands.iter().zip(&section.stored) {
        let loop_value = group
            .iter()
            .find(|(field, _)| field == "media-loop")
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("the {} section stores no media-loop", section.name));
        assert_eq!(
            loop_value,
            if band.media_loop { "true" } else { "false" },
            "the {} section's band moved media-loop, which 11040-11046 does not write",
            section.name
        );
        if band.id != part_band.id {
            // No case writes off the part's position, so every other band's
            // group is the state its `parcel` line installed.
            for (field, value) in group {
                let installed = match field.as_str() {
                    "music-url" => pmm_hex_text(&band.music_url),
                    "media-url" => pmm_hex_text(&band.media_url),
                    "media-id" => band.media_id.to_string(),
                    "media-auto-scale" => band.media_auto_scale.to_string(),
                    "media-type" => pmm_hex_text(&band.media_type),
                    "media-desc" => pmm_hex_text(&band.media_description),
                    "media-width" => band.media_width.to_string(),
                    "media-height" => band.media_height.to_string(),
                    "media-loop" => {
                        if band.media_loop {
                            "true".to_owned()
                        } else {
                            "false".to_owned()
                        }
                    }
                    other => panic!("a stored field is not one of the nine: {other}"),
                };
                assert_eq!(
                    value, &installed,
                    "the {} section's other band {} moved {field}",
                    section.name, band.id
                );
            }
        }
    }
    let last_update = section
        .sent
        .iter()
        .rfind(|line| line.starts_with("sent update "));
    if let Some(line) = last_update {
        let fields: Vec<&str> = line.split(' ').collect();
        assert_eq!(fields.len(), 11, "a sent update line carries eleven words");
        // `sent update <agent> <mediaURL> <mediaID> <autoScale> <mediaType>
        // <mediaDesc> <width> <height> <loop>`: the word, the kind, the agent
        // and then the eight the packet carries.
        assert_eq!(
            fields[5],
            by_field("media-auto-scale"),
            "the {} section's last update carries a different auto-scale than the land holds",
            section.name
        );
    }

    // The two stored bytes the reads above cannot reach, compared against the
    // live map through the one frame-thread request that answers it.
    // `TerrainFrame::parcel_request` (frame.rs 4452) posts
    // `Request::ParcelProperties`, whose handler (frame.rs 7849) runs
    // `Scene::answer_parcel` (frame.rs 14814), and that reads `self.parcels` —
    // the map the walk's write replaced — while `encode`'s `MediaAutoScale` and
    // `MediaLoop` elements (`parcels/properties.rs` 926 and 965) carry it. The
    // recording's `stored` lines are the pin's own `LandData` after the same
    // calls, so this is the comparison both mutation survivors needed: storing
    // `0` for the auto-scale, or storing the loop byte at all, reddens it here
    // instead of passing every other test in the file.
    let (auto_scale, media_loop) = pmm_live_media(
        frame,
        section
            .part_owner
            .expect("every section records its part's owner"),
        position,
    );
    assert_eq!(
        auto_scale,
        by_field("media-auto-scale"),
        "the {} section's live map stores a different media-auto-scale than the pin recorded",
        section.name
    );
    assert_eq!(
        media_loop,
        by_field("media-loop"),
        "the {} section's live map stores a different media-loop than the pin recorded, which 11040-11046 does not write",
        section.name
    );

    // The two packets every seated viewer was sent, per viewer and in order.
    let mut total = 0;
    for viewer in viewers {
        let agent = viewer.agent.to_string();
        let recorded: Vec<String> = section
            .sent
            .iter()
            .filter(|line| line.split(' ').nth(2) == Some(agent.as_str()))
            .cloned()
            .collect();
        let got = pmm_sent_lines(viewer.agent, &viewer.feed);
        total += got.len();
        assert_eq!(
            got, recorded,
            "the {} section's sends to {agent}",
            section.name
        );
    }
    assert_eq!(
        total,
        section.sent.len(),
        "the {} section sent {} packets and the recording holds {}",
        section.name,
        total,
        section.sent.len()
    );
}

/// Every case of one section, compared.
fn pmm_run_section(name: &str) {
    let recording = pmm_recording();
    let section = recording.section(name);
    let (frame, viewers) = pmm_frame(section);
    pmm_run(&frame, &viewers, section);
}

/// The `owned` group: three scripts over one harness and one frame, so the
/// command battery's writes are the query battery's starting state and the
/// stored fields and the sends accumulate the way the oracle's group does.
#[test]
fn the_owned_group_matches_the_pin() {
    let recording = pmm_recording();
    // The walk's sends are what prove the receiver filter ran: a frame whose
    // arrival stamped neither agent would send nothing, and every compare in
    // the three sections would then pass on an empty list.
    assert!(
        !recording.section("owned-commands").sent.is_empty(),
        "the command section recorded no sends"
    );
    let (frame, viewers) = pmm_frame(recording.section("owned-music"));
    for name in ["owned-music", "owned-commands", "owned-query"] {
        pmm_run(&frame, &viewers, recording.section(name));
    }
}

/// The query's five arms and the element **kind** each one appends, read off the
/// pin's `llParcelMediaQuery` (11062-11098): URL, DESC, TEXTURE and TYPE append a
/// string (11077, 11079, 11081 and 11083) and SIZE appends two **integers**
/// (11085-11086, `ld?.MediaWidth ?? 0` and `ld?.MediaHeight ?? 0` boxed into
/// `List<object>`), where YEngine's same arm appends `new LSL_String(land.MediaWidth)`
/// and `new LSL_String(land.MediaHeight)` (`LSL_Api.cs` 14326-14327).
///
/// **No recording can carry that reading, and the reason is the pin's own.** Every
/// query case in this row reads its answer through `llDumpList2String`, which turns
/// "every element … into its string form" (16441-16447), so the SIZE arm's two
/// integers and two strings would both say `640,480` and `q-order`'s own recorded
/// line carries no kind. The kinds are therefore measured here against the C# and
/// not against the recording, the way
/// `the_group_membership_leg_admits_a_holder_and_refuses_the_rest` reads 11157 and
/// 11167-11172; the values are still the recording's, read out of the section's own
/// `q-order` say rather than written as literals.
///
/// Without this test the mutation `query-size-adds-strings` — which pushes
/// `ListValue::Text` of the decimal digits where the arm pushes `ListValue::Int` —
/// passes all thirteen, because [`pmm_lsl_string`] answers `value.to_string()` for
/// an `Int` and the text for a `Text`, so the two render the same bytes and the
/// section compare cannot see the difference. The battery read it as a survivor at
/// `5eee2b611`, and `docs/found/Q491.md` bullet 32 records the measurement.
#[test]
fn the_query_adds_the_element_kind_the_pin_adds() {
    let recording = pmm_recording();
    let section = recording.section("owned-query");
    // The three `owned` sections over one harness and one frame, so the band holds
    // what `cmd-walk` wrote and `q-order`'s recorded answers are the ones this
    // frame answers. The query reads and writes nothing, so driving `q-order` a
    // second time answers the same list.
    let (frame, viewers) = pmm_frame(recording.section("owned-music"));
    for name in ["owned-music", "owned-commands", "owned-query"] {
        pmm_run(&frame, &viewers, recording.section(name));
    }

    let case = section
        .cases
        .iter()
        .find(|case| case.name == "q-order")
        .expect("the owned-query section records no q-order case");
    let call = case.calls.first().expect("q-order makes no call");
    assert_eq!(
        call.func, "llParcelMediaQuery",
        "q-order's first call is not the query, so this test is not measuring the query"
    );
    let answer = pmm_answer(&frame, pmm_call(call));
    // The query sleeps at 11096, so its answer is a delayed one and the sleep is
    // part of what the arm owes.
    let (items, sleep_ms) = match &answer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(items),
            sleep_ms,
            ..
        } => (items, *sleep_ms),
        other => panic!("the query answered {other:?}, and not a delayed list"),
    };
    assert_eq!(
        sleep_ms, 2_000,
        "the query left a {} ms sleep, and 11096 is its own `ScriptSleep(2000)`",
        sleep_ms
    );

    // DESC, URL, SIZE, TYPE, TEXTURE in the query's own order, SIZE contributing
    // two elements: six in all, which is what the recording's say joins.
    let kinds: Vec<&str> = items
        .iter()
        .map(|item| match item {
            ListValue::Int(_) => "int",
            ListValue::Text(_) => "text",
            ListValue::Key(_) => "key",
            other => panic!(
                "the query's five arms append strings and integers only, and this is {other:?}"
            ),
        })
        .collect();
    assert_eq!(
        kinds,
        ["text", "text", "int", "int", "text", "text"],
        "the query appended the wrong element kinds: 11077, 11079, 11081 and 11083 append a \
         string and 11085-11086 append two integers, while YEngine's 14326-14327 would make all \
         six strings — which is the divergence this row does not follow"
    );

    // The values are the recording's own, read out of the section's say.
    let want = section
        .says
        .iter()
        .map(|say| String::from_utf8_lossy(say).into_owned())
        .find(|say| say.starts_with("q-order "))
        .unwrap_or_else(|| panic!("the owned-query section records no q-order say"))
        .strip_prefix("q-order ")
        .expect("the say's own prefix")
        .to_owned();
    let got = items
        .iter()
        .map(pmm_lsl_string)
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        got, want,
        "the query answered the recording's q-order line differently, kinds aside"
    );
}

/// The part's owner does not own the band and is not in its group: every gate
/// in the four bodies refuses, which is the reading that tells the row's
/// permission gate apart from a body that writes whatever it is asked to.
#[test]
fn the_other_owner_section_matches_the_pin() {
    pmm_run_section("other-owner");
}

/// The band is group-owned **by the part's owner**, in the host group, and the
/// gate still admits: `HasParcelPowers` (11149-11164) tests
/// `land.OwnerID == user` at 11153 and returns before the group branch at
/// 11154-11158 is reached. So `IsGroupOwned` on its own does not move a parcel
/// out of its owner's hands, and this section is the reading that says so: the
/// music battery's five writes land here exactly as they land in `owned-music`,
/// and a port that gated on group-ownership alone — or that read the group
/// branch before the owner's — writes nothing and fails every `stored` line.
///
/// The section runs the music battery only and so carries no `sent` line, which
/// is also why the pin's `MediaLoop` asymmetry cannot be read here: the send
/// carries the local `loop` (11050) while the land's `MediaLoop` is never
/// written (11040-11046), and the two disagreeing lines are both in
/// `owned-commands`, the one section that runs the command walk.
#[test]
fn the_group_owned_section_matches_the_pin() {
    pmm_run_section("group-owned");
}

/// The other half of the gate. Here the band is group-owned and owned by
/// somebody else, and the part's own owner **is** the band's group, so
/// `land.OwnerID == user` at 11153 is false and `land.GroupID == user` at 11156
/// is the only leg left that can admit the call.
///
/// `group-owned` cannot carry that reading: it makes the band group-owned by the
/// part's owner, so 11153 returns true and the group branch at 11154-11158 is
/// never reached. A port that dropped 11156, that read the membership leg at
/// 11157 first, or that gated on the band's group equalling its own owner writes
/// nothing in this section and fails every one of the music battery's five write
/// cases and their read-backs.
///
/// The membership leg stays unrecorded, and this section is the proof of how far
/// the recording reaches: 11157 asks
/// `World.RequestModuleInterface<IGroupsModule>()?.GetMembershipData(group, user)`
/// (11169), and the oracle harness registers no groups module — only
/// `IPermissionsModule` (ParcelMediaMusic.cs 940-943) — so the `?.` answers null and
/// `HasGroupPower` returns false at 11170 for every agent it could ask about.
/// docs/found/Q491.md records that gap beside the three mutations that leave it
/// open, and its bullet 29 records that the gap is a line the recording does not
/// have — the `agent` line carries a stamp and no group powers — and not a mock
/// the pin cannot carry.
#[test]
fn the_group_id_section_matches_the_pin() {
    let recording = pmm_recording();
    let section = recording.section("group-id");
    let owner = section
        .part_owner
        .expect("every section records its part's owner");
    let position = section
        .part_position
        .expect("every section records its part's position");
    let band = section
        .bands
        .iter()
        .find(|band| position[0] >= band.min_x as f32 && (position[0] as i32) < band.max_x)
        .expect("the part stands in no recorded band");
    // The shape the reading turns on, asserted before a single answer is
    // compared. A band that moved back onto its owner's leg, or a part that
    // moved onto the group's, would leave 11153 admitting every call and this
    // test passing with 11156 never run.
    assert!(
        band.group_owned,
        "the {} section's band is not group-owned, so 11154 refuses the group branch",
        section.name
    );
    assert_ne!(
        band.owner, owner,
        "the {} section's part owns its own band, so 11153 admits and 11156 never runs",
        section.name
    );
    assert_eq!(
        band.group, owner,
        "the {} section's band group is not the part's owner, so 11156 cannot admit",
        section.name
    );
    let (frame, viewers) = pmm_frame(section);
    pmm_run(&frame, &viewers, section);
}

/// The membership leg of the gate, which no recording can reach and which the
/// ninth self-review's check-4 finding named.
///
/// `HasParcelPowers` at 11157 asks `powers.HasValue && !land.GroupID.IsZero() &&
/// HasGroupPower(land.GroupID, user, powers.Value)`, and `HasGroupPower` at
/// 11167-11172 is `GroupMembershipData m =
/// World.RequestModuleInterface<IGroupsModule>()?.GetMembershipData(group,
/// user); if (m == null) return false; return powers == 0 || (m.GroupPowers &
/// powers) != 0;`. The oracle harness registers no groups module —
/// `SceneHelpers.SetupSceneModules` is handed a `ChatModule` and the pin's own
/// `DefaultPermissionsModule` and nothing else (`ParcelMediaMusic.cs` 940-943)
/// — so the `?.` answers null and the pin refuses every agent on that leg. That
/// is why `group-id` reaches 11156 and stops there, and why the leg is driven
/// here instead, on the frame's own channel, with its expectations read off
/// those two lines and not off a Ferroan round trip.
///
/// The part's owner is a third uuid: not the band's owner, so 11153 is false,
/// and not the band's group, so 11156 is false, and the agent is seated as a
/// viewer whose login membership — the map `Scene::login_groups` reads, which
/// `parcel_has_group_power` answers from — carries either `ChangeMedia`, a
/// different power, or nothing at all. The first admits and
/// writes; the other two refuse and the band keeps its starting url. Both
/// observables are the bodies' own: an admitted write leaves the pin's two-second
/// wake (10893) where a refused one answers before it (10890), and
/// `llGetParcelMusicURL` reads no gate at all (10896-10902), so its text is the
/// band's stored url whatever the write did.
///
/// The three cases together are what make the leg measurable rather than merely
/// reached. A port that dropped 11157 reddens the first; one that admitted any
/// member, or a member with no powers, reddens the second and the third; and one
/// that reached 11156 or 11153 instead reddens all three, because neither of
/// those legs depends on the membership map at all.
#[test]
fn the_group_membership_leg_admits_a_holder_and_refuses_the_rest() {
    use crate::parcels::edit::powers::{CHANGE_MEDIA, SET_LANDING_POINT};

    /// The band's owner, which is not the part's.
    const OWNER: u128 = 0x4920;
    /// The band's group, which is not the part's either.
    const GROUP: u128 = 0x4921;
    /// The part's owner: the agent every gate asks about, and the one seated.
    const MEMBER: u128 = 0x4922;
    const START: &str = "http://oracle.invalid/starting";
    const WRITTEN: &str = "http://oracle.invalid/member";

    let cases = [
        ("a member holding ChangeMedia", Some(CHANGE_MEDIA), true),
        (
            "a member holding another power",
            Some(SET_LANDING_POINT),
            false,
        ),
        ("an agent with no membership", None, false),
    ];
    for (name, held, admitted) in cases {
        let band = crate::parcels::ParcelMediaBand {
            min_x: 0,
            max_x: 128,
            id: Uuid::from_u128(0x4914),
            owner: Uuid::from_u128(OWNER),
            group: Uuid::from_u128(GROUP),
            group_owned: true,
            music_url: START.to_owned(),
            ..Default::default()
        };
        let parcels = Some(crate::parcels::test_parcel_media_bands(&[band]));

        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(PMM_PART);
        part.owner_id = Uuid::from_u128(MEMBER);
        part.group_position = [64.0, 128.0, 25.0];
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(PMM_ITEM);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);

        let frame = TerrainFrame::with_object_settings(
            None,
            parcels,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            String::new(),
            default_jolt_config().unwrap(),
        )
        .expect("the frame builds");

        let member = Uuid::from_u128(MEMBER);
        let feed = frame.new_feed();
        let seeds = Arc::new(AtomicBool::new(false));
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::clone(&seeds),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look_of(name),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights {
                groups: match held {
                    Some(power) => {
                        std::collections::HashMap::from([(Uuid::from_u128(GROUP), power)])
                    }
                    None => std::collections::HashMap::new(),
                },
                ..DeleteRights::default()
            },
            god: crate::GodController::default(),
        };
        frame
            .attach(member, link)
            .expect("the frame is running")
            .blocking_wait()
            .expect("the attach answered");
        seeds.store(true, Ordering::Release);

        // The shape the reading turns on, read back off the frame's own map
        // rather than off the band this test built: a band whose owner or group
        // equalled the part's would let 11153 or 11156 admit every case, and the
        // two refusing ones would then pass on a leg that never consults the
        // membership map.
        let land = frame
            .parcels()
            .expect("the frame holds a parcel map")
            .at_metres(64.0, 128.0)
            .unwrap_or_else(|| panic!("{name}: no parcel under the part"));
        assert!(land.group_owned, "{name}: the band is not group-owned");
        assert_ne!(
            land.owner, member,
            "{name}: 11153 admits and 11157 never runs"
        );
        assert_ne!(
            land.group, member,
            "{name}: 11156 admits and 11157 never runs"
        );
        assert_eq!(
            land.id,
            Uuid::from_u128(0x4914),
            "{name}: the part stands in no band"
        );

        let written = pmm_answer(
            &frame,
            SceneCall {
                func: SCENE_SET_PARCEL_MUSIC_URL,
                owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
                session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
                item: Some(Uuid::from_u128(PMM_ITEM)),
                args: SceneArgs {
                    texts: vec![WRITTEN.as_bytes().to_vec()],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            matches!(written, SceneAnswer::ValueDelayed { .. }),
            admitted,
            "{name}: an admitted write leaves the pin's two-second wake (10893) and a \
             refused one answers before it (10890), and the answer was {written:?}"
        );

        let read = pmm_answer(
            &frame,
            SceneCall {
                func: SCENE_GET_PARCEL_MUSIC_URL,
                owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
                session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
                item: Some(Uuid::from_u128(PMM_ITEM)),
                args: SceneArgs::default(),
            },
        );
        let SceneAnswer::Value(SceneValue::Text(bytes)) = read else {
            panic!(
                "{name}: llGetParcelMusicURL reads no gate and always answers text, and it answered {read:?}"
            );
        };
        assert_eq!(
            String::from_utf8(bytes).expect("a url is utf-8"),
            if admitted { WRITTEN } else { START },
            "{name}: the gate's membership leg answered {admitted}, and the band's url is \
             what the write did"
        );
    }
}

/// The pin's null host, which no recording carries: a scene call whose
/// `SceneOwner::Part` names no live part.
///
/// `m_host` is the part the drive runs in, and the pin's four bodies read
/// `m_host.AbsolutePosition` (10889, 10899, 10907 and 11065) with no null
/// test of their own, so a call whose owner names nothing throws there. Ferroan
/// answers each body's neutral instead — nothing spoken, no stored write, no
/// sleep — which is a divergence and not a port, and [docs/found/Q491.md](../../../../../docs/found/Q491.md) names
/// it beside the four answers.
///
/// `no_parcel_under_the_part_refuses_and_reads_empty` covers the exit beside
/// this one, where the part is live and the *land* is missing; the two are
/// different branches with different answers and only the second had a test.
/// The frame here holds a part and a band and the calls name a uuid it holds no
/// part for, so the only thing they can do is answer, and the last call reads
/// the real part's band to prove the four made no write on the way.
#[test]
fn a_call_naming_no_live_part_answers_the_four_neutrals() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, _viewers) = pmm_frame(section);
    // A part uuid the frame holds nothing for: `scene_owner_local` resolves it
    // through `objects.local_id_of_uuid`, which answers `None`, and so does
    // every branch after it in `parcel_media_host`.
    let ghost = |func: i32, args: SceneArgs| SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(0x49fe)),
        session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
        item: Some(Uuid::from_u128(PMM_ITEM)),
        args,
    };

    let set = pmm_answer(
        &frame,
        ghost(
            SCENE_SET_PARCEL_MUSIC_URL,
            SceneArgs {
                texts: vec![b"http://oracle.invalid/ghost".to_vec()],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(&set, SceneAnswer::Value(SceneValue::Void)),
        "llSetParcelMusicURL on a part the frame holds nothing for answered {set:?}; the pin \
         throws on `m_host.AbsolutePosition` at 10889 and Ferroan answers the neutral, which is \
         a void and not a delay"
    );

    let get = pmm_answer(
        &frame,
        ghost(SCENE_GET_PARCEL_MUSIC_URL, SceneArgs::default()),
    );
    assert!(
        matches!(&get, SceneAnswer::Value(SceneValue::Text(bytes)) if bytes.is_empty()),
        "llGetParcelMusicURL on a part the frame holds nothing for answered {get:?}; 10896-10902 \
         reads no gate, so the answer is the empty text and not a void"
    );

    let walked = pmm_answer(
        &frame,
        ghost(
            SCENE_PARCEL_MEDIA_COMMAND_LIST,
            SceneArgs {
                lists: vec![vec![ListValue::Int(0)]],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(&walked, SceneAnswer::Value(SceneValue::Void)),
        "llParcelMediaCommandList on a part the frame holds nothing for answered {walked:?}; \
         10906-10909 is the same null host as 10889 and the body returns before the sleep"
    );

    let queried = pmm_answer(
        &frame,
        ghost(
            SCENE_PARCEL_MEDIA_QUERY,
            SceneArgs {
                lists: vec![vec![ListValue::Int(5)]],
                ..SceneArgs::default()
            },
        ),
    );
    assert!(
        matches!(&queried, SceneAnswer::Value(SceneValue::List(items)) if items.is_empty()),
        "llParcelMediaQuery on a part the frame holds nothing for answered {queried:?}; \
         throws at 11065 and 11067-11068 answers the same empty list"
    );

    // No write: the real part's band still holds the url the recording read off
    // it before the rez, which is the only band the four calls could have
    // reached had they resolved a host.
    let real = pmm_answer(
        &frame,
        SceneCall {
            func: SCENE_GET_PARCEL_MUSIC_URL,
            owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
            session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
            item: Some(Uuid::from_u128(PMM_ITEM)),
            args: SceneArgs::default(),
        },
    );
    let SceneAnswer::Value(SceneValue::Text(bytes)) = real else {
        panic!("the real part's own read answered {real:?}, which is not text");
    };
    assert_eq!(
        bytes,
        section
            .bands
            .first()
            .expect("the section records a band")
            .music_url,
        "the four calls on a part the frame holds nothing for wrote the band's music url"
    );
}

/// The named-agent leg's child term, which the recording cannot show: the set
/// seats roots, and [docs/found/Q491.md](../../../../../docs/found/Q491.md) recorded the term as ported and not
/// recorded. It is measurable on the frame, and this is where.
///
/// 11029-11030 refuses a named presence that is
/// `IsChildAgent || IsDeleted || IsInTransit || currentParcelUUID !=
/// landData.GlobalID`. Ferroan holds no deleted-presence state — a departure
/// removes the presence — and represents no `IsInTransit`, so the filter here is
/// `!is_child() && parcel == Some(id)` and the child term is the one of the four
/// with a Ferroan counterpart a test can reach.
///
/// `TerrainFrame::set_child` pushes `Inbound::Child`, whose handler
/// (`frame/inbound.rs` 570-576) sets the body's flag and leaves `avatar.parcel`
/// alone, unlike `Request::MakeChild` (frame.rs 7735-7742), which mirrors
/// `MakeChildAgent` and zeroes the stamp. So the agent driven here is still
/// stamped on the part's parcel, the parcel term passes, and only the child term
/// can refuse it — which is what keeps the witness from passing on a presence
/// that went away. The drives are the recording's own `cmd-agent-one` and
/// `cmd-agent-two` cases.
///
/// **The first drive is the one that makes the rest a witness, and it is here
/// because the recording lost it.** Both cases name a seated agent, and the walk
/// branch would send to the part's parcel's only root either way, so a packet
/// count cannot tell "the named leg resolved and refused" from "nothing resolved
/// and the walk ran". `cmd-agent-two` can: it names the second seated agent, who
/// is a root stamped on the *other* band, so 11030's parcel term refuses it and
/// the walk does not run — and the observable is that the part's own parcel hears
/// nothing at all. Until this round the recording's three agent cases all named
/// the nil key, a C# static field initialiser reading a `static readonly` field
/// declared below the array as `default(UUID)`, so `presence` was never
/// `Some` in any recorded case, this test's middle read was empty because of
/// `parcel_media_recipients`'s own child filter and not because of the term it
/// names, and `receiver-drops-the-child-term` survived all thirteen tests.
/// [docs/found/Q491.md](../../../../../docs/found/Q491.md) records the measurement.
#[test]
fn the_named_agent_leg_refuses_a_child_and_admits_the_same_agent_as_a_root() {
    let recording = pmm_recording();
    let section = recording.section("owned-commands");
    let (frame, viewers) = pmm_frame(section);
    let viewer = viewers.first().expect("the section seats an agent");
    let agent = viewer.agent;
    let drive_case = |frame: &TerrainFrame, name: &str| {
        let case = section
            .cases
            .iter()
            .find(|case| case.name == name)
            .unwrap_or_else(|| panic!("the command section records no {name} case"));
        pmm_answer(
            frame,
            pmm_call(case.calls.first().expect("the case makes a call")),
        )
    };
    // Drain whatever the seating left, so each read below is this drive's alone.
    let _ = pmm_sent_lines(agent, &viewer.feed);

    // The named leg resolves, which is what the three drives below measure.
    drive_case(&frame, "cmd-agent-two");
    let refused = pmm_sent_lines(agent, &viewer.feed);
    assert!(
        refused.is_empty(),
        "`cmd-agent-two`, which names the second seated agent, received {refused:?} on the part's \
         own parcel; 11030 refuses a presence stamped on another band and the walk at 11033 does \
         not run, so this root hears nothing — and a frame that never resolved `presence` would \
         have sent it here"
    );

    drive_case(&frame, "cmd-agent-one");
    let root = pmm_sent_lines(agent, &viewer.feed);
    assert_eq!(
        root.len(),
        1,
        "the root the recording's own `cmd-agent-one` case names received {root:?}, and 11057 \
         sends one `ParcelMediaCommandMessage` to it"
    );
    assert!(
        root[0].starts_with(&format!("sent command {agent} ")),
        "the packet went to {root:?}, which is not `sent command {agent} ...`"
    );

    frame.set_child(agent, true).expect("the frame is running");
    wait_frames(&frame, 2);
    drive_case(&frame, "cmd-agent-one");
    let child = pmm_sent_lines(agent, &viewer.feed);
    assert!(
        child.is_empty(),
        "the same agent, made a child, received {child:?}; 11029 refuses `IsChildAgent` and the \
         parcel term alone cannot be what refused it, because `Inbound::Child` leaves the stamp"
    );

    frame.set_child(agent, false).expect("the frame is running");
    wait_frames(&frame, 2);
    drive_case(&frame, "cmd-agent-one");
    let again = pmm_sent_lines(agent, &viewer.feed);
    assert_eq!(
        again.len(),
        1,
        "the agent received {again:?} after being made a root again, so the empty read above was \
         the child term and not a presence the frame had dropped"
    );
}

/// The text bytes of a stored element, for the hex comparisons of the test
/// below. A closure cannot return the reference, so this is a function.
fn pmm_stored_text(item: &ListValue) -> &[u8] {
    match item {
        ListValue::Text(bytes) => bytes,
        other => panic!("a stored field answered a non-text element: {other:?}"),
    }
}

/// The update branch's named-agent leg, which no recorded case carries: every
/// `cmd-agent-*` case pairs its key with `STOP`, which sets no update
/// (11046-11049), so the recording never reaches 11036-11052 with a resolved
/// agent, and the child/root test above drives `STOP` cases alone. The drive
/// is synthetic, the shape the float rows use: the six stored elements read
/// through the query's own arms must be the same bytes before and after the
/// drive, because the pin writes nothing with a named agent — the guard at
/// 11038 stores the seven fields, 11040-11046, only when `presence == null` —
/// and the one `sent update` line must ride to that agent carrying the drive's
/// own URL argument beside the stored fields the walk started from
/// (11049-11051 sends it over the receivers 11028-11031 answers with one).
/// A port that wrote the land unconditionally reddens the before/after
/// comparison — the mutation this test is the witness for, measured surviving
/// all seventeen module tests at the merge tip and recorded in
/// docs/found/Q491.md.
#[test]
fn the_named_agent_update_leg_writes_no_land_and_sends_the_arguments() {
    let recording = pmm_recording();
    let section = recording.section("owned-commands");
    let (frame, viewers) = pmm_frame(section);
    let viewer = viewers.first().expect("the section seats an agent");
    let agent = viewer.agent;
    // Drain whatever the seating left, so every read below is the drives' alone.
    for seated in &viewers {
        let _ = pmm_sent_lines(seated.agent, &seated.feed);
    }

    // The stored elements before the drive, through the query's own arms:
    // URL, TEXTURE, TYPE, DESC and SIZE's two.
    let stored_elements = |frame: &TerrainFrame| {
        let answer = pmm_answer(
            frame,
            pmm_query_call(vec![
                ListValue::Int(5),
                ListValue::Int(4),
                ListValue::Int(10),
                ListValue::Int(12),
                ListValue::Int(11),
            ]),
        );
        match answer {
            SceneAnswer::ValueDelayed {
                value: SceneValue::List(items),
                ..
            } => items,
            other => panic!("the query answered {other:?}"),
        }
    };
    let before = stored_elements(&frame);
    assert_eq!(
        before.len(),
        6,
        "URL, TEXTURE, TYPE, DESC and SIZE's two elements"
    );
    let int_of = |item: &ListValue| -> String {
        match item {
            ListValue::Int(value) => value.to_string(),
            other => panic!("a stored field answered a non-int element: {other:?}"),
        }
    };

    // AGENT's key resolving to the seated root, then the URL argument that
    // sets the update — and no command code, so the drive is the update
    // branch's named-agent leg and nothing else. The key rides as the pin's
    // own text form, the spelling the recording's `cmd-agent-*` cases carry
    // (`s:` the hyphenated uuid's bytes): `inventory_key` is the pin's
    // `UUID.TryParse` over UTF-8 text, and the raw 16 bytes are not it —
    // the first draft of this test drove those and the walk answered the
    // no-agent leg, writing the land, which is the very red the test exists
    // to catch and not its witness.
    let argument: &[u8] = b"http://oracle.invalid/agent-leg";
    pmm_answer(
        &frame,
        pmm_command_call(vec![
            ListValue::Int(7),
            ListValue::Text(agent.to_string().into_bytes()),
            ListValue::Int(5),
            ListValue::Text(argument.to_vec()),
        ]),
    );

    // The one update rides to the named agent: the drive's own URL argument
    // beside the stored fields the walk started from, in the recording's own
    // field order and hex shape.
    let sent = pmm_sent_lines(agent, &viewer.feed);
    assert_eq!(
        sent.len(),
        1,
        "the update branch's named-agent leg sent {sent:?}; 11049-11051 answers \
         the walk's receivers and no other line belongs to this drive"
    );
    let words: Vec<&str> = sent[0].split(' ').collect();
    assert_eq!(
        words.len(),
        11,
        "the line is not the two words plus the eight fields: {}",
        sent[0]
    );
    assert_eq!(
        words[1], "update",
        "the drive's line is not an update: {}",
        sent[0]
    );
    assert_eq!(
        words[2],
        agent.to_string(),
        "the update's receiver is not the drive's named agent: {}",
        sent[0]
    );
    assert_eq!(
        words[3],
        pmm_hex_text(argument),
        "the update's URL field is not the drive's own argument"
    );
    assert_eq!(
        words[4],
        String::from_utf8_lossy(pmm_stored_text(&before[1])),
        "the update's media id is not the stored one the walk started from"
    );
    assert_eq!(
        words[6],
        pmm_hex_text(pmm_stored_text(&before[2])),
        "the update's type is not the stored one's hex"
    );
    assert_eq!(
        words[7],
        pmm_hex_text(pmm_stored_text(&before[3])),
        "the update's description is not the stored one's hex"
    );
    assert_eq!(
        words[8],
        int_of(&before[4]),
        "the update's width is not the stored one"
    );
    assert_eq!(
        words[9],
        int_of(&before[5]),
        "the update's height is not the stored one"
    );
    // The eighth field is the walk's own `loop` local, which 11012 starts at 0
    // and only the Loop (11043) or Play (11045) arms set; the drive carries
    // neither, so the line's last field is 0 whether or not the land was
    // written — which is why the before/after comparison below and not this
    // field is the mutation's witness.
    assert_eq!(
        words[10], "0",
        "the drive carries no Loop or Play element, so 11012's local is still 0: {}",
        sent[0]
    );
    for seated in &viewers {
        if seated.agent == agent {
            continue;
        }
        let heard = pmm_sent_lines(seated.agent, &seated.feed);
        assert!(
            heard.is_empty(),
            "11028-11031 answers the named agent alone, but {} heard {heard:?}",
            seated.agent
        );
    }

    // The land is untouched: with a resolved agent the guard at 11038 stores
    // nothing, so the query's six elements are the bytes they were before the
    // drive.
    let after = stored_elements(&frame);
    assert_eq!(
        before, after,
        "the named-agent leg wrote the land: the guard at 11038 stores the seven \
         fields only when `presence == null`, so a query after the drive must \
         answer the same six elements — this comparison is the mutation's witness"
    );
}

/// No agent seated: the receiver filter answers nobody, the walk still writes
/// the land, and every `sent` line is absent while every `stored` line moves.
#[test]
fn the_no_agent_section_matches_the_pin() {
    pmm_run_section("no-agent");
}

/// The four bodies' nil-land branches, which no recording can carry and the
/// Rust compare reads off the C# lines instead — the shape
/// `region_identity_replay.rs`'s gone-part test takes.
///
/// The pin cannot record them: `PhloxEngine.ParcelAllowsScripts`
/// (`PhloxEngine.cs` 1487-1494) answers `false` for `land == null`, so the
/// engine never starts a script on a parcel-less position and a battery run
/// there says nothing at all. The branches are still the bodies' own —
/// `LSLSystemAPI.cs` 10890 and 10909 return before any sleep on a nil land,
/// 11067-11068 answer the empty list, and 10896-10902's
/// `llGetParcelMusicURL` reads no gate at all — and this drives them on the
/// frame's channel over a frame that carries no parcels.
#[test]
fn no_parcel_under_the_part_refuses_and_reads_empty() {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(PMM_PART);
    part.owner_id = Uuid::from_u128(0x4911);
    part.group_position = [12.5, 12.5, 23.0];
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().unwrap(),
    )
    .expect("the frame builds");
    assert!(
        frame.parcels().is_none(),
        "the frame carries a parcel map, so this is not the nil-land reading"
    );

    // `llGetParcelMusicURL` (10896-10902) reads no gate and runs no sleep, so
    // it answers the empty text on a parcel-less position exactly as it does
    // everywhere: the one read the nil-land branch does not refuse.
    let get = pmm_answer(
        &frame,
        pmm_call(&PmmCall {
            func: "llGetParcelMusicURL".to_owned(),
            render: "raw".to_owned(),
            arg: "-".to_owned(),
        }),
    );
    assert_eq!(
        get,
        SceneAnswer::Value(SceneValue::Text(Vec::new())),
        "llGetParcelMusicURL on no parcel"
    );

    // The three that read the gate refuse it on the nil land, and a refusal
    // runs no sleep (10890, 10909 and 11067-11068): the answer is the value
    // with no pause, which is what tells a refusal apart from a write that
    // landed and slept.
    for (func, want) in [
        ("llSetParcelMusicURL", SceneAnswer::Value(SceneValue::Void)),
        (
            "llParcelMediaCommandList",
            SceneAnswer::Value(SceneValue::Void),
        ),
        (
            "llParcelMediaQuery",
            SceneAnswer::Value(SceneValue::List(Vec::new())),
        ),
    ] {
        let arg = if func == "llSetParcelMusicURL" {
            "s:".to_owned() + &pmm_hex_text(b"http://oracle.invalid/nil")
        } else {
            "list:n:PARCEL_MEDIA_COMMAND_URL;s:".to_owned()
                + &pmm_hex_text(b"http://oracle.invalid/nil")
        };
        let call = PmmCall {
            func: func.to_owned(),
            render: if func == "llParcelMediaQuery" {
                "list".to_owned()
            } else {
                "raw".to_owned()
            },
            arg,
        };
        let answer = pmm_answer(&frame, pmm_call(&call));
        assert_eq!(answer, want, "{func} on no parcel");
    }
}

/// The same `owned-music` battery through the production region start: the
/// entry the region's own start runs and the bridge's part owner serves (D39).
/// This is the end-to-end wiring check — the binding, the shim, the frame and
/// the stored parcel — and it is also the pin's sleep read end to end.
///
/// The first drive stops at the second case. Its first case, `get-start`, is a
/// read that runs no sleep, so it says; the second, `set-relative`, writes and
/// answers `ScriptSleep(2000)` (10893), and Ferroan's engine serves that sleep
/// for real (`executor.cpp` 3201-3206 sets the script's sleep from the answer's
/// `sleep_ms`), so the drive parks with the script held. How far a drive gets
/// past the park is a fact of the engine's checkpoints and not of this test,
/// so the says are compared as a prefix of the recording's and the park itself
/// is what is asserted: `state_entry` ran, the start is not finished, and the
/// hold is two seconds — the pin's number, not one typed here.
#[test]
fn the_owned_music_section_runs_end_to_end_through_the_region_start() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, _viewers) = pmm_frame(section);
    let source = recording.source(section);
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(PMM_ITEM),
        part_id: Uuid::from_u128(PMM_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    let (says, sleep) = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            says_truncated,
            sleep,
            ..
        } => {
            // `ran_state_entry` says the state ran to its end, and the park
            // means it did not: the drive stops inside `state_entry` at the
            // second case's sleep. That the state started at all is what
            // `Started` already says, and the says below are its evidence.
            let _ = ran_state_entry;
            assert!(
                !finished,
                "the drive ran past the pin's 2 s sleep, so this is not the park"
            );
            assert!(!says_truncated, "the start's says stopped at a cap");
            (says, sleep)
        }
        other => panic!("the section did not start: {other:?}"),
    };
    assert!(
        (2.0f32 - 1e-6..2.0f32 + 1e-6).contains(&sleep),
        "the engine holds the script {sleep} s, not the pin's 2 s"
    );
    assert!(
        !says.is_empty(),
        "the first drive said nothing, so the binding never reached the frame"
    );
    assert!(
        says.len() <= section.says.len(),
        "the drive said {} lines, more than the section's {}",
        says.len(),
        section.says.len()
    );
    for ((case, say), want) in section.cases.iter().zip(&says).zip(&section.says) {
        assert_eq!(
            say.channel, 0,
            "the case {} did not say on channel 0",
            case.name
        );
        assert_eq!(
            &say.message,
            want,
            "case {} of owned-music: Ferroan says {:?}, the pin recorded {:?}",
            case.name,
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    let notes = match rx.recv_timeout(PMM_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    assert_eq!(
        notes.len(),
        says.len(),
        "the sink got a different say count"
    );
    for (note, say) in notes.iter().zip(&says) {
        assert_eq!(*note, *say, "the sink and the start disagree");
    }
}

/// The refusing battery end to end through the same production region start:
/// `other-owner` puts the part on a band somebody else owns, so every case in
/// it refuses at the gate or reads without one, and **nothing sleeps** — the
/// pin's refusals answer at 10890, 10909 and 11067-11068 before the
/// `ScriptSleep(2000)` each body ends with. That is the one battery the region
/// start can run to its last case, so it is the one that proves the whole path
/// end to end and not only its first park: `state_entry` runs to completion,
/// the start reports `finished`, and all fifteen of the section's says arrive
/// in order.
///
/// A port that let a refusal sleep parks here exactly where the pin does not,
/// and `finished` goes false with the says cut short — which is the reading
/// the per-case replay cannot carry, because the replay drives the frame's
/// scene-call channel and never runs the engine that serves the sleep.
#[test]
fn the_other_owner_battery_runs_to_its_last_case_through_the_region_start() {
    let recording = pmm_recording();
    let section = recording.section("other-owner");
    let (frame, _viewers) = pmm_frame(section);
    let source = recording.source(section);
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(PMM_ITEM),
        part_id: Uuid::from_u128(PMM_PART),
        asset_id: Uuid::nil(),
    };
    let outcome = frame
        .start_region_script(
            item,
            source.as_bytes(),
            true,
            Box::new(|_note| {}),
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    let RegionScriptOutcome::Started {
        says,
        finished,
        says_truncated,
        sleep,
        ..
    } = outcome
    else {
        panic!("the section did not start: {outcome:?}");
    };
    assert!(
        finished,
        "the refusing battery parked, so a refusal slept: the drive said {} of {} lines",
        says.len(),
        section.says.len()
    );
    assert!(!says_truncated, "the start's says stopped at a cap");
    assert_eq!(
        sleep, 0.0,
        "the refusing battery left a hold, and the pin runs no sleep on a refusal"
    );
    assert_eq!(
        says.len(),
        section.says.len(),
        "the drive said {} lines, the pin recorded {}",
        says.len(),
        section.says.len()
    );
    for ((case, say), want) in section.cases.iter().zip(&says).zip(&section.says) {
        assert_eq!(
            say.channel, 0,
            "the case {} did not say on channel 0",
            case.name
        );
        assert_eq!(
            &say.message,
            want,
            "case {} of other-owner: Ferroan says {:?}, the pin recorded {:?}",
            case.name,
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// One `llParcelMediaCommandList` call over a list this row builds rather than
/// reads off the recording: no recorded case carries a float or a non-scalar
/// command element, and the pin reads one through `LSLList.GetLSLIntegerItem`
/// (`InWorldz.Phlox/Types/LSLList.cs` 414-435).
fn pmm_command_call(items: Vec<ListValue>) -> SceneCall {
    SceneCall {
        func: SCENE_PARCEL_MEDIA_COMMAND_LIST,
        owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
        session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
        item: Some(Uuid::from_u128(PMM_ITEM)),
        args: SceneArgs {
            lists: vec![items],
            ..SceneArgs::default()
        },
    }
}

/// One `llParcelMediaQuery` call over a list this row builds rather than reads
/// off the recording: the recording's element writer carries three markers and
/// all three are scalars (`ParcelMediaMusic.cs` 364-379, and
/// docs/found/Q491.md bullet 38), so the fall-through, the throw and the
/// '+'-strip rows no recorded case carries are driven off the C# instead.
fn pmm_query_call(items: Vec<ListValue>) -> SceneCall {
    SceneCall {
        func: SCENE_PARCEL_MEDIA_QUERY,
        owner: SceneOwner::Part(Uuid::from_u128(PMM_PART)),
        session: SessionId::Item(Uuid::from_u128(PMM_ITEM)),
        item: Some(Uuid::from_u128(PMM_ITEM)),
        args: SceneArgs {
            lists: vec![items],
            ..SceneArgs::default()
        },
    }
}

/// The query answer's rendered code: the empty list a `default`-arm refusal
/// leaves, and the shout the arm spoke.
fn pmm_query_default(answer: &SceneAnswer) -> (Vec<ListValue>, String) {
    match answer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(items),
            shout: Some(shout),
            ..
        } => (items.clone(), shout.clone()),
        other => panic!("a query element answered {other:?}"),
    }
}

/// The band the part stands in, and the agents the recording stamps on it: the
/// two the receiver walk answers (`11032-11034`), and not the one on the
/// neighbouring band.
fn pmm_part_receivers(section: &PmmSection) -> (Vec<String>, Vec<String>) {
    let position = section
        .part_position
        .expect("every section records its position");
    let band = section
        .bands
        .iter()
        .find(|band| position[0] >= band.min_x as f32 && (position[0] as i32) < band.max_x)
        .expect("the part stands in no recorded band");
    let stamped: Vec<(Uuid, Uuid)> = section
        .agents
        .iter()
        .filter(|(_, parcel)| *parcel == band.id)
        .copied()
        .collect();
    let agents: Vec<String> = stamped.iter().map(|(agent, _)| agent.to_string()).collect();
    let other: Vec<String> = section
        .agents
        .iter()
        .filter(|(_, parcel)| *parcel != band.id)
        .map(|(agent, _)| agent.to_string())
        .collect();
    (agents, other)
}

/// The float rows docs/found/Q491.md bullet 42 measures, driven through the
/// walk because the recording carries no float code element. The pin reads one
/// through `LSLList.GetLSLIntegerItem`'s float arm (`InWorldz.Phlox/Types/
/// LSLList.cs` 425-427), which is `Util.LslConvert.FloatToInteger
/// (`LslConvert.cs` 22-26): NaN and every magnitude at or past the int limits
/// answer `int.MinValue`, and the rest truncate toward zero. A saturating
/// `(int)` cast — what .NET 9 on x64 does, and what the first draft of this
/// row read through [`crate::wind::cast_int`], the bare-cast rule measured
/// for the wind row — answers the other way on the guard rows: 0 for the NaN,
/// which the pin's `default` arm shouts as -2147483648 but the cast sends as
/// Stop, and `i32::MAX` for the magnitudes, which no arm names either.
#[test]
fn a_float_command_element_reads_the_way_float_to_integer_reads() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, viewers) = pmm_frame(section);
    let (on_the_band, on_the_other) = pmm_part_receivers(section);
    assert!(
        !on_the_band.is_empty() && !on_the_other.is_empty(),
        "the section seats {} agent(s) on the part's band and {} elsewhere, and the compare needs one of each",
        on_the_band.len(),
        on_the_other.len()
    );

    // The four guard rows: NaN, +inf's neighbours and both limit sides. Each
    // answers `int.MinValue`, which no arm names, so each shouts its number
    // the way `Enum.ToString()` renders an unnamed value, and each sends
    // nothing — the `default` arm sets no `commandToSend` (11016-11019).
    for value in [f32::NAN, f32::INFINITY, 1e30, 2147483648.0, -4.0e9] {
        let answer = pmm_answer(&frame, pmm_command_call(vec![ListValue::Float(value)]));
        let shout = match &answer {
            SceneAnswer::ValueDelayed {
                shout: Some(shout), ..
            } => shout.clone(),
            other => panic!("a {value} command element answered {other:?}"),
        };
        assert_eq!(
            shout,
            "Script error: Command not implemented: llParcelMediaCommandList parameter not supported yet: -2147483648",
            "a {value} command element did not shout the number FloatToInteger answers"
        );
    }
    let mut sent: Vec<String> = Vec::new();
    for viewer in &viewers {
        sent.extend(pmm_sent_lines(viewer.agent, &viewer.feed));
    }
    assert!(
        sent.is_empty(),
        "a guard-row command element sent {:?}, and the pin's `default` arm sets no `commandToSend`",
        sent
    );

    // The truncation row: 7.9 reads 7, the Agent arm, which consumes the uuid
    // beside it and leaves the walk's last element — a Stop — to send to that
    // one named agent and to nobody else. A port reading the float as
    // `int.MinValue` would shout instead, and one reading it as 0 would send
    // to every receiver on the band.
    let agent = Uuid::parse_str(&on_the_band[0]).expect("the recording's agent is a uuid");
    let answer = pmm_answer(
        &frame,
        pmm_command_call(vec![
            ListValue::Float(7.9),
            ListValue::Text(agent.as_bytes().to_vec()),
            ListValue::Int(0),
        ]),
    );
    assert!(
        !matches!(&answer, SceneAnswer::ValueDelayed { shout: Some(_), .. }),
        "a 7.9 command element reads 7 and takes the Agent arm, which shouts nothing: {answer:?}"
    );
    let mut sent: Vec<String> = Vec::new();
    for viewer in &viewers {
        sent.extend(pmm_sent_lines(viewer.agent, &viewer.feed));
    }
    sent.sort();
    let want = vec![format!("sent command {} 4 Stop 0 0", on_the_band[0])];
    assert_eq!(
        sent, want,
        "a 7.9 command element read 7 and named its agent, so the walk's Stop went to that one receiver and not to the band"
    );
}

/// The fall-through row bullet 42 measures: the pin's
/// `LSLList.GetLSLIntegerItem` answers 0 for an element that is none of
/// `int`, `float` or `string` (LSLList.cs 434), so a nested-list code element
/// is `PARCEL_MEDIA_COMMAND_STOP` — a command the pin sends — and not a fault.
/// The recording cannot carry it: its element writer emits three markers and
/// `s:`, `n:` and `v:` are all scalars (bullet 38), so the expectations are
/// read off the C# and the shapes the two bodies answer.
#[test]
fn a_non_scalar_command_element_falls_through_to_zero() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, viewers) = pmm_frame(section);
    let (on_the_band, on_the_other) = pmm_part_receivers(section);
    assert!(
        !on_the_band.is_empty() && !on_the_other.is_empty(),
        "the section seats {} agent(s) on the part's band and {} elsewhere, and the compare needs one of each",
        on_the_band.len(),
        on_the_other.len()
    );

    // The command walk: code 0 is the Stop arm, which sets `commandToSend`
    // and nothing else (10946-10949), so one command goes to every receiver
    // stamped on the part's band and to nobody else.
    let answer = pmm_answer(
        &frame,
        pmm_command_call(vec![ListValue::List(vec![ListValue::Int(1)])]),
    );
    assert!(
        !matches!(&answer, SceneAnswer::ValueDelayed { shout: Some(_), .. }),
        "a nested-list command element reads 0, which is Stop, and the Stop arm shouts nothing: {answer:?}"
    );
    let mut sent: Vec<String> = Vec::new();
    for viewer in &viewers {
        sent.extend(pmm_sent_lines(viewer.agent, &viewer.feed));
    }
    sent.sort();
    let mut want = on_the_band
        .iter()
        .map(|agent| format!("sent command {agent} 4 Stop 0 0"))
        .collect::<Vec<_>>();
    want.sort();
    assert_eq!(
        sent, want,
        "a nested-list command element sent the wrong commands: the pin reads 0 and sends one Stop to each receiver on the part's band"
    );

    // The query walk: code 0 has no arm, so the `default` arm shouts the name
    // `Enum.ToString()` renders for it and the answer stays empty (11090-11091).
    let answer = pmm_answer(
        &frame,
        pmm_query_call(vec![ListValue::List(vec![ListValue::Int(1)])]),
    );
    let (items, shout) = pmm_query_default(&answer);
    assert!(
        items.is_empty(),
        "a nested-list query element reads 0, which the query has no arm for: {answer:?}"
    );
    assert_eq!(
        shout,
        "Script error: Command not implemented: llParcelMediaQuery parameter do not supported yet: Stop",
        "a nested-list query element did not shout the name code 0 renders as"
    );
}

/// The string rows bullet 42 measures. The pin reads a code element's text
/// through `Util.Encoding.CastToInt` (`Encoding.cs` 45-83): one leading '+'
/// comes off, the regex takes a hex or a decimal run, the hex parse answers
/// the 32-bit value reinterpreted — the high half wraps — an overflow answers
/// -1, and the hex arm's leading spaces throw a `FormatException` the catch
/// at 76-79 does not take — TB257, which docs/found/Q362.md records and
/// probes. The first draft of this row transcribed the `LSLInteger`
/// constructor's scanner (`LSL_Types.cs` 2574-2658) instead: a different
/// class's constructor, which agrees with `CastToInt` on all seven recorded
/// `q-code-*` rows — which is why ten rounds passed over it — and parts
/// company with it on a sign before a hex run, on a negative decimal
/// boundary, and on the leading space the hex arm throws on.
#[test]
fn a_string_element_reads_the_way_cast_to_int_reads() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, _viewers) = pmm_frame(section);

    // The query's `default` arm renders the code, so each row reads off its
    // own shout: "-2147483648" parses as itself where the scanner's checked
    // accumulation overflowed to -1, "0x80000000" is the high half the pin's
    // hex parse wraps to `int.MinValue` — the recording's own
    // `q-code-hex-sign-bit` row, and the one shape the scanner answered the
    // same way, its unchecked `(int)` wrapping the `uint` to the same value,
    // so the row pins the wrap and not a divergence — "+0x1F" strips its sign
    // into the hex arm where the scanner read 0, and "0x" falls to the
    // decimal arm's "0" — which is `Stop`, not `Url`.
    let rows: &[(&str, &str)] = &[
        ("-2147483648", "-2147483648"),
        ("0x80000000", "-2147483648"),
        ("+0x1F", "31"),
        ("0x", "Stop"),
        ("-2147483649", "-1"),
    ];
    for (text, code) in rows {
        let answer = pmm_answer(
            &frame,
            pmm_query_call(vec![ListValue::Text(text.as_bytes().to_vec())]),
        );
        let (items, shout) = pmm_query_default(&answer);
        assert!(
            items.is_empty(),
            "a {text:?} element added an answer: {answer:?}"
        );
        assert_eq!(
            shout,
            format!(
                "Script error: Command not implemented: llParcelMediaQuery parameter do not supported yet: {code}"
            ),
            "a {text:?} element did not read the way CastToInt reads it"
        );
    }

    // The throw row: a leading space shifts the hex arm's `Substring(2)` onto
    // the `x` itself, `int.Parse` throws a `FormatException` the catch does
    // not take, and the script dies — which Ferroan's bridge answers as the
    // refusal. The scanner read 31 here and the cast_int draft's text never
    // reached this shape at all.
    let answer = pmm_answer(
        &frame,
        pmm_query_call(vec![ListValue::Text(b" 0x1F".to_vec())]),
    );
    assert!(
        matches!(&answer, SceneAnswer::Failed(_)),
        "a leading-space hex element threw the pin's FormatException and the script died, but the bridge answered {answer:?}"
    );

    // The item the first-pass review raised, and the loss it measures: a list
    // whose first element shouts and whose third throws. The pin spoke the
    // URL argument's refusal to DEBUG_CHANNEL the moment the walk met it
    // (10954 through `ScriptShoutError`, which simchats at once) and stopped
    // the script at the third element after it; the refusal below carries no
    // shout, so the accumulated text is lost. The bridge cannot carry it —
    // widening `SceneAnswer::Failed` is Q375's and Q432d's shape — and
    // docs/found/Q491.md bullet 42 records the divergence. What this row
    // pins is that the throw still refuses the call after a shout: a port
    // that swallowed the fault would answer the walk's Stop as a value and
    // leave the shout riding it.
    let answer = pmm_answer(
        &frame,
        pmm_command_call(vec![
            ListValue::Int(5),
            ListValue::Int(5),
            ListValue::Text(b" 0x1F".to_vec()),
        ]),
    );
    assert!(
        matches!(&answer, SceneAnswer::Failed(_)),
        "the throw after a shouted argument still refuses the call, but the bridge answered {answer:?}"
    );
}

/// The one `list_code` arm no recording can carry, and the bridge's own
/// refusal shape beside the throw: bytes no .NET `string` holds. The pin's
/// engine cannot produce the shape — its LSL strings are .NET strings, so
/// the recording's `s:` elements never carry it — while Ferroan's engine
/// can: its strings are bytes, and a script's base64-decoded binary reaches
/// the bridge as `ListValue::Text` intact (`scene.rs` 237). The arm answers
/// the refusal the loss-on-refusal record names (docs/found/Q491.md bullet
/// 42): a `SceneAnswer::Failed` carrying no shout and riding nothing. This
/// test is its witness — the battery's `nottext-arm-falls-through` run
/// turns the arm into the fall-through, and both walks then answer values
/// the assertions below refuse.
#[test]
fn a_non_utf8_code_element_is_the_bridges_own_refusal() {
    let recording = pmm_recording();
    let section = recording.section("owned-music");
    let (frame, viewers) = pmm_frame(section);
    let (on_the_band, _on_the_other) = pmm_part_receivers(section);
    assert!(
        !on_the_band.is_empty(),
        "the section seats no agent on the part's band, and the sent check needs one to watch"
    );
    let position = section
        .part_position
        .expect("every section records its position");
    let owner = section
        .part_owner
        .expect("every section records its part's owner");

    // The command walk: the refusal answers inside the read, before the
    // walk's send and write, so the band hears nothing and the live map
    // still holds the section's own two media bytes. The fall-through the
    // mutation makes answers 0 — the Stop arm, which sends one Stop to every
    // receiver on the band — and this assertion pair is what reddens it.
    let before = pmm_live_media(&frame, owner, position);
    let answer = pmm_answer(
        &frame,
        pmm_command_call(vec![ListValue::Text(vec![0xFF, 0xC3])]),
    );
    match &answer {
        SceneAnswer::Failed(reason) => assert_eq!(
            reason.as_ref(),
            "llParcelMediaCommandList's command element is text the engine cannot speak as a string",
            "a non-UTF-8 command element is the bridge's own refusal, but the bridge answered {answer:?}"
        ),
        other => panic!(
            "a non-UTF-8 command element answered {other:?}: the arm the pin's engine cannot reach refuses with a Failed carrying no shout"
        ),
    }
    let mut sent: Vec<String> = Vec::new();
    for viewer in &viewers {
        sent.extend(pmm_sent_lines(viewer.agent, &viewer.feed));
    }
    assert!(
        sent.is_empty(),
        "a non-UTF-8 command element sent {:?}, and the refusal answers before the walk's Stop arm could send",
        sent
    );
    let after = pmm_live_media(&frame, owner, position);
    assert_eq!(
        before, after,
        "a non-UTF-8 command element wrote the land, and the refusal answers before the walk's write"
    );

    // The query walk, on both variants of the arm: the refusal names the
    // query's own element, and the fall-through the mutation makes would
    // read 0 — a code the query has no arm for, which shouts a name and
    // answers empty instead of refusing.
    for item in [
        ListValue::Text(vec![0xFF]),
        ListValue::Key(vec![0xC3, 0x28]),
    ] {
        let answer = pmm_answer(&frame, pmm_query_call(vec![item.clone()]));
        match &answer {
            SceneAnswer::Failed(reason) => assert_eq!(
                reason.as_ref(),
                "llParcelMediaQuery's query element is text the engine cannot speak as a string",
                "a non-UTF-8 query element is the bridge's own refusal, but the bridge answered {answer:?}"
            ),
            other => panic!(
                "a non-UTF-8 query element answered {other:?}: the query's read refuses with a Failed carrying no shout"
            ),
        }
    }
}

// ── The command walk through the engine ──────────────────────────────────────

/// One recorded case of the command script, wrapped in the one-case program
/// `ParcelMediaMusic.cs`'s `CaseScript` builds around a case.
///
/// The recorded script is the whole battery inside one `state_entry`, and every
/// case ends in the pin's `ScriptSleep(2000)` (11059), so a region start of it
/// parks at its first case and the walk never runs. A single case's statements
/// are the bytes the pin hashed onto its own `case` line: [`pmm_case_sources`]
/// cuts them out of the script's shell, and `pmm_recording` has already compared
/// every one of those hashes, so a drive over them is a drive over the
/// recording's own call and not over a script written for this test.
fn pmm_case_program(recording: &PmmRecording, section: &PmmSection, name: &str) -> String {
    let names: Vec<String> = section.cases.iter().map(|case| case.name.clone()).collect();
    let index = names
        .iter()
        .position(|case| case == name)
        .unwrap_or_else(|| panic!("the {} section records no {name} case", section.name));
    let statements = &pmm_case_sources(recording.source(section), &names)[index];
    format!("default\n{{\n    state_entry()\n    {{\n{statements}\n    }}\n}}\n")
}

/// One recorded case through the production region start — the entry the
/// region's own start runs and the bridge's part owner serves (D39) — asserting
/// the park, and answering how many says the drive made before it.
///
/// Both cases this drives end in the walk's `ScriptSleep(2000)` (11059), and
/// the case's own `llSay` is the statement after it, so a drive that parks
/// inside the call has said nothing: a non-zero count would mean the park is
/// somewhere other than the pin's sleep.
fn pmm_case_drive(frame: &TerrainFrame, source: &str) -> usize {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(PMM_ITEM),
        part_id: Uuid::from_u128(PMM_PART),
        asset_id: Uuid::nil(),
    };
    let sink: RegionSink = Box::new(|_note| {});
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
    let RegionScriptOutcome::Started {
        says,
        finished,
        sleep,
        ..
    } = outcome
    else {
        panic!("the recorded case did not start");
    };
    assert!(
        !finished,
        "the drive ran past the pin's 2 s sleep, so this is not the park"
    );
    assert!(
        (2.0f32 - 1e-6..2.0f32 + 1e-6).contains(&sleep),
        "the engine holds the script {sleep} s, not the pin's 2 s"
    );
    says.len()
}

/// The agent a recording send line stamps.
fn pmm_sent_agent(line: &str) -> String {
    line.split(' ').nth(2).unwrap_or_default().to_owned()
}

/// One of the recording's send lines with its agent replaced, so the expected
/// packets can be built for any receiver the section seats and not only for the
/// one the recording happened to stamp.
fn pmm_sent_for(line: &str, agent: &str) -> String {
    let mut words = line.split(' ');
    let name = words.next().unwrap_or_default();
    let kind = words.next().unwrap_or_default();
    let stamped = words.next().unwrap_or_default();
    assert_eq!(name, "sent", "a send line is not one: {line}");
    assert!(
        kind == "update" || kind == "command",
        "a send line is neither an update nor a command: {line}"
    );
    assert!(
        parse_uuid(stamped).to_string() == stamped,
        "a send line's agent is not a uuid: {stamped}"
    );
    format!(
        "sent {kind} {agent} {}",
        words.collect::<Vec<_>>().join(" ")
    )
}

/// `llParcelMediaCommandList`'s own binding, reached through the production
/// region start — the only path its `args=l` trampoline has.
///
/// Every other test in this file drives the frame's scene-call channel with a
/// `SceneCall` built by hand, so none of them runs the binding: a trampoline
/// that read the wrong stack slot, or handed the handler an empty list, would
/// leave all of them green while the LSL call the recording made never reached
/// the body at all. `llParcelMediaQuery`'s trampoline does not have that gap —
/// the `other-owner` battery's ten `query-*` cases run through the engine above
/// — but a region start of the recorded command script parks at its first case,
/// `cmd-empty`, whose empty list sends nothing, so the walk is never reached
/// that way either.
///
/// So this drives two of the recording's own cases, one region start each, cut
/// out of the recorded script and tied to the pin by each `case` line's hash.
/// Both park on the pin's two seconds and both say nothing. `cmd-stop` is the
/// smallest list that sends: the Pause/Stop/Unload arm sets `commandToSend` and
/// no `update` (10946-10949), so the section's leading sends are its and they
/// are one `ParcelMediaCommandMessage` per receiver stamped on the part's band
/// and none to the agent on the other. `cmd-walk` is the thirteen-element list
/// that writes every argument arm and sends both packets the binding produces —
/// the update off the land it just wrote (11049-11051) and then the command the
/// last of Loop/Play/Pause/Stop/Unload in the list set (11057) — and both of
/// its recording lines are the only ones in the section that carry them, which
/// the test asserts rather than assumes.
///
/// A binding that mis-indexed the list, a handler that dropped either send, and
/// a shim that answered without calling the body all redden this.
#[test]
fn the_command_walks_list_reaches_the_body_through_the_region_start() {
    let recording = pmm_recording();
    let section = recording.section("owned-commands");
    let (on_the_band, _on_the_other) = pmm_part_receivers(section);
    assert!(
        !on_the_band.is_empty(),
        "the {} section seats no agent on the part's band, so a drive through it could send nothing and still pass",
        section.name
    );

    // `cmd-stop`: the section's leading sends are this case's, because the case
    // before it carries an empty list and so sets neither `commandToSend` nor
    // `update`.
    let leading = &section.sent[..on_the_band.len()];
    assert!(
        leading
            .iter()
            .all(|line| line.starts_with("sent command ") && line.ends_with(" Stop 0 0")),
        "the {} section's first {} sends are not `cmd-stop`'s: {leading:?}",
        section.name,
        on_the_band.len()
    );
    let stop = pmm_case_program(&recording, section, "cmd-stop");
    let (frame, viewers) = pmm_frame(section);
    assert_eq!(
        pmm_case_drive(&frame, &stop),
        0,
        "the `cmd-stop` drive said before the call parked, so the park is not the pin's sleep"
    );
    let mut stopped = 0;
    for viewer in &viewers {
        let agent = viewer.agent.to_string();
        let want: Vec<String> = leading
            .iter()
            .filter(|line| pmm_sent_agent(line) == agent)
            .map(|line| pmm_sent_for(line, &agent))
            .collect();
        let got = pmm_sent_lines(viewer.agent, &viewer.feed);
        assert_eq!(
            got, want,
            "the `cmd-stop` drive sent the wrong packets to {agent}: the pin's Stop arm sets no `update`, so an update line here is a write the arm does not make"
        );
        stopped += got.len();
    }
    assert!(
        stopped >= on_the_band.len(),
        "the `cmd-stop` drive sent {stopped} packets to {} receiver(s) on the part's band",
        on_the_band.len()
    );
    drop(frame);
    drop(viewers);

    // `cmd-walk`: the whole walk in one list, and the only two sends in the
    // section that carry what it wrote.
    let update = section.sent[section.sent.len() - 2].clone();
    let command = section.sent[section.sent.len() - 1].clone();
    assert!(
        update.starts_with("sent update ") && command.starts_with("sent command "),
        "the {} section's last two sends are {:?} and {:?}, not an update and a command",
        section.name,
        update,
        command
    );
    for line in [&update, &command] {
        assert_eq!(
            section.sent.iter().filter(|other| *other == line).count(),
            1,
            "the {} section carries {:?} {} times, so the compare below could pass on a line the walk did not produce",
            section.name,
            line,
            section.sent.iter().filter(|other| *other == line).count()
        );
    }
    let walk = pmm_case_program(&recording, section, "cmd-walk");
    let (frame, viewers) = pmm_frame(section);
    assert_eq!(
        pmm_case_drive(&frame, &walk),
        0,
        "the `cmd-walk` drive said before the call parked, so the park is not the pin's sleep"
    );
    let mut walked = 0;
    for viewer in &viewers {
        let agent = viewer.agent.to_string();
        let want = if on_the_band.contains(&agent) {
            vec![
                pmm_sent_for(&update, &agent),
                pmm_sent_for(&command, &agent),
            ]
        } else {
            Vec::new()
        };
        let got = pmm_sent_lines(viewer.agent, &viewer.feed);
        assert_eq!(
            got, want,
            "the `cmd-walk` drive sent the wrong packets to {agent}: the pin writes the land, sends the update off it (11049-11051) and then the command the list's last Loop/Play/Pause/Stop/Unload element set (11057)"
        );
        walked += got.len();
    }
    assert!(
        walked >= 2 * on_the_band.len(),
        "the `cmd-walk` drive sent {walked} packets, and one receiver on the part's band owes two"
    );
}
