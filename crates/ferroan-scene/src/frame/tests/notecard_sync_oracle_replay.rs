// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q376's synchronous and `os` notecard reads as the pin recorded them:
//! `fixtures/script-oracle/notecard-sync.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, with its digest in
//! `notecard-sync.sha256` and the scripts' source in `notecard-sync.lsl`.
//!
//! This file is the recording's own guard. It checks the fixture is the file
//! its digest names — the check that stops a hand-edited recording passing as
//! the pin's output — that the eight sections come in the order the run records
//! them, that every section's `config` line is one the run names, and the
//! load-bearing one: that each script in `notecard-sync.lsl` hashes to the
//! `script` line the recording carries, so the replay is pinned to the exact
//! LSL the engine ran.
//!
//! The values the recording holds are compared against Ferroan's own answers in
//! `notecard_sync_replay.rs`, which drives the same seven calls through the
//! frame; this file proves the fixture and the source behind those comparisons
//! are the pin's, and nothing else.
//!
//! What the recording covers, and where each line of the pin it came from:
//! `llGetNotecardLineSync` (5844-5859) on a card of three lines, past its end,
//! below zero and on a line of 1400 characters it reads whole; the three ways a
//! name finds no card (5846-5848); the integer `llFindNotecardTextSync`
//! (5860-5878) from line 0, from a later line, from a negative one, under both
//! folds; the list form (10397-10432) with its strided matches, the 64-match
//! ceiling, a count, a start, a pattern that does not parse and the missing
//! card's NAK; `llFindNotecardTextCount` (10435-10457) with its event's count
//! and its three NULL_KEYs; the three `os` reads (13971-14000) at VeryHigh and
//! the shipped configuration's refusal of one of them; and the two pattern
//! walks over the card whose stored lines each end in a `'\r'` — `NotecardMatches`
//! matching `card.Line(line)` (10374 over `PhloxNotecardCache.cs` 94) and the
//! count body reaching the same helper (10449), against the integer find's
//! stored line (5875) in the same section as its control.

pub(super) const NOTECARD_SYNC_TXT: &str =
    include_str!("../../../../../fixtures/script-oracle/notecard-sync.txt");
const NOTECARD_SYNC_SHA: &str =
    include_str!("../../../../../fixtures/script-oracle/notecard-sync.sha256");
const NOTECARD_SYNC_LSL: &str =
    include_str!("../../../../../fixtures/script-oracle/notecard-sync.lsl");

const NOTECARD_SYNC_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The row's key space, the prefix every id the run rez's or stores carries.
pub(super) const NOTECARD_SYNC_PREFIX: &str = "00000000-0000-0000-0000-00000376";

/// The eight sections in `RunNotecardSync`' order.
const NOTECARD_SYNC_SECTIONS: [&str; 8] = [
    "line",
    "line-miss",
    "find-int",
    "find-list",
    "count",
    "os",
    "os-denied",
    "find-crlf",
];

/// The four cards every section's prim carries, in the order the run adds them:
/// the name each read uses, and the tail of the row's key space its asset and
/// item carry.
const NOTECARD_SYNC_CARDS: [(&str, &str, &str); 4] = [
    ("card", "0001", "0301"),
    ("long", "0002", "0302"),
    ("many", "0003", "0303"),
    ("crlf", "0005", "0304"),
];

fn notecard_sync_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The recorded `script` lines as `[tag, item, asset, name, source hash]`.
fn notecard_sync_recorded_scripts() -> Vec<[&'static str; 5]> {
    NOTECARD_SYNC_TXT
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("script ")?;
            let mut f = rest.split(' ');
            Some([f.next()?, f.next()?, f.next()?, f.next()?, f.next()?])
        })
        .collect()
}

/// Each script's source as `notecard-sync.lsl` carries it: the lines between its
/// `// == tag ==` marker and the next, rejoined with the trailing newline the
/// engine's own source string ends with, so the bytes hash to what was recorded.
pub(super) fn notecard_sync_lsl_sources() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in NOTECARD_SYNC_LSL.lines() {
        if let Some(t) = line
            .strip_prefix("// == ")
            .and_then(|rest| rest.strip_suffix(" =="))
        {
            if let Some(prev) = tag.replace(t) {
                out.push((prev, body.join("\n") + "\n"));
                body.clear();
            }
            continue;
        }
        if tag.is_some() {
            body.push(line);
        }
    }
    if let Some(t) = tag {
        out.push((t, body.join("\n") + "\n"));
    }
    out
}

/// One section's recorded lines: its name, its `config` text, and the says it
/// left as `[channel, hex]`.
pub(super) struct RecordedSection {
    pub name: &'static str,
    pub config: String,
    pub says: Vec<(u32, Vec<u8>)>,
    pub run_state: Option<String>,
    pub killed: bool,
}

/// Every section of the recording, in order, with its says decoded.
pub(super) fn notecard_sync_sections() -> Vec<RecordedSection> {
    let mut out: Vec<RecordedSection> = Vec::new();
    let mut current: Option<RecordedSection> = None;
    for line in NOTECARD_SYNC_TXT.lines() {
        if let Some(rest) = line.strip_prefix("section ") {
            if let Some(done) = current.replace(RecordedSection {
                name: rest,
                config: String::new(),
                says: Vec::new(),
                run_state: None,
                killed: false,
            }) {
                out.push(done);
            }
            continue;
        }
        let Some(section) = current.as_mut() else {
            continue;
        };
        if let Some(rest) = line.strip_prefix("config ") {
            section.config = rest.to_owned();
        } else if let Some(rest) = line.strip_prefix("said ") {
            let (channel, hex) = rest
                .split_once(' ')
                .expect("a said line carries a channel and hex");
            section.says.push((
                channel.parse().expect("a said channel is a number"),
                unhex(hex),
            ));
        } else if let Some(rest) = line.strip_prefix("run-state ") {
            section.run_state = Some(rest.to_owned());
        } else if line == "on-run-queue false" {
            section.killed = true;
        }
    }
    if let Some(done) = current {
        out.push(done);
    }
    out
}

/// Hex bytes back, the lower-case pairs `Hex` wrote.
fn unhex(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "a hex payload has a half byte");
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex is hex"))
        .collect()
}

#[test]
fn the_notecard_sync_fixture_is_the_file_its_digest_names() {
    assert_eq!(
        notecard_sync_sha256(NOTECARD_SYNC_TXT.as_bytes()),
        NOTECARD_SYNC_SHA.trim(),
        "notecard-sync.txt is not the file its digest records"
    );
}

#[test]
fn the_notecard_sync_recording_opens_with_its_pin_engine_and_cards() {
    let mut lines = NOTECARD_SYNC_TXT.lines();
    assert_eq!(
        lines.next(),
        Some(format!("pin {NOTECARD_SYNC_PIN}").as_str())
    );
    assert_eq!(lines.next(), Some("engine InWorldz.Phlox"));
    for (name, asset, item) in NOTECARD_SYNC_CARDS {
        let line = lines
            .next()
            .unwrap_or_else(|| panic!("the {name} card line is gone"));
        let mut f = line
            .strip_prefix("card ")
            .unwrap_or_else(|| panic!("the card line {line} carries no card"))
            .split(' ');
        assert_eq!(
            f.next(),
            Some(name),
            "the {name} card line names another card"
        );
        let a = f.next().expect("the card asset");
        let i = f.next().expect("the card item");
        assert_eq!(
            f.next(),
            None,
            "the {name} card line carries a trailing field"
        );
        let expected_asset = format!("{NOTECARD_SYNC_PREFIX}{asset}");
        let expected_item = format!("{NOTECARD_SYNC_PREFIX}{item}");
        assert_eq!(
            a, expected_asset,
            "the {name} card's asset is not a Q376 key"
        );
        assert_eq!(i, expected_item, "the {name} card's item is not a Q376 key");
    }
    // The eight `script` lines follow the cards; the hash test below holds
    // every one of them against the source in notecard-sync.lsl, and this one
    // only holds the count and the key space here.
    let scripts: Vec<&str> = NOTECARD_SYNC_TXT
        .lines()
        .filter(|line| line.starts_with("script "))
        .collect();
    assert_eq!(
        scripts.len(),
        NOTECARD_SYNC_SECTIONS.len(),
        "the recording carries {} script lines for eight scripts",
        scripts.len()
    );
    for line in scripts {
        let tag = line
            .strip_prefix("script ")
            .and_then(|rest| rest.split(' ').next())
            .expect("a script line carries a tag");
        assert!(
            NOTECARD_SYNC_SECTIONS.contains(&tag),
            "script {tag} is not one of the run's eight"
        );
    }
}

#[test]
fn every_notecard_sync_section_comes_in_the_recorded_order() {
    let sections: Vec<&str> = NOTECARD_SYNC_TXT
        .lines()
        .filter_map(|line| line.strip_prefix("section "))
        .collect();
    assert_eq!(
        sections, NOTECARD_SYNC_SECTIONS,
        "the sections are not the run's eight, in order"
    );
}

#[test]
fn every_notecard_sync_script_hashes_to_its_recorded_line() {
    let recorded = notecard_sync_recorded_scripts();
    let sources = notecard_sync_lsl_sources();
    assert_eq!(
        recorded.len(),
        NOTECARD_SYNC_SECTIONS.len(),
        "the recording and notecard-sync.lsl disagree on how many scripts the run has"
    );
    assert_eq!(
        recorded.len(),
        sources.len(),
        "the recording and notecard-sync.lsl disagree on how many scripts the run has"
    );
    for (row, (tag, src)) in recorded.iter().zip(&sources) {
        assert_eq!(
            row[0], *tag,
            "the recording and the .lsl order the scripts differently"
        );
        assert_eq!(
            notecard_sync_sha256(src.as_bytes()),
            row[4],
            "script {tag} hashes differently than its recorded line"
        );
        for field in [&row[1], &row[2]] {
            assert!(
                field.starts_with(NOTECARD_SYNC_PREFIX),
                "script {tag} carries {field}, which is not a Q376 key"
            );
        }
    }
}

#[test]
fn every_notecard_sync_section_ran_one_of_the_eight_scripts() {
    let ran: Vec<&str> = NOTECARD_SYNC_TXT
        .lines()
        .filter_map(|line| line.strip_prefix("ran "))
        .collect();
    assert_eq!(
        ran, NOTECARD_SYNC_SECTIONS,
        "the sections ran scripts other than the run's eight, or in another order"
    );
}

#[test]
fn every_notecard_sync_section_carries_the_configuration_it_ran_under() {
    let sections = notecard_sync_sections();
    assert_eq!(sections.len(), NOTECARD_SYNC_SECTIONS.len());
    for (section, name) in sections.iter().zip(NOTECARD_SYNC_SECTIONS) {
        assert_eq!(
            section.name, name,
            "the sections are not in the run's order"
        );
        assert!(
            section.config.starts_with("ChatThrottle false"),
            "section {} ran under an unrecorded configuration: {}",
            section.name,
            section.config
        );
        assert!(
            !section.says.is_empty(),
            "section {} said nothing",
            section.name
        );
    }
    // The one section the gate stops, and the one that raises the ceiling: the
    // pair is the evidence that the refusal is the configuration's and not the
    // script's.
    let os = sections
        .iter()
        .find(|s| s.name == "os")
        .expect("the os section");
    assert!(
        os.config.contains("OSFunctionThreatLevel VeryHigh"),
        "the os section ran under {}",
        os.config
    );
    assert!(
        !os.killed,
        "the os section was stopped under a ceiling that admits it"
    );
    let denied = sections
        .iter()
        .find(|s| s.name == "os-denied")
        .expect("the os-denied section");
    assert!(
        denied.killed,
        "the shipped configuration let osGetNotecard through"
    );
    assert!(
        denied.run_state.is_none(),
        "a stopped section carries a run state"
    );
}
