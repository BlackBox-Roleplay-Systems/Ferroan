// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q375's async notecard reads as the pin recorded them:
//! `fixtures/script-oracle/notecard.txt`, written by `tools/script-oracle` from
//! a real Phlox engine on the Tranquillity pin, with its digest in
//! `notecard.sha256` and the scripts' source in `notecard.lsl`.
//!
//! This file is the recording's own guard; the behaviour the lines describe is
//! replayed against the Ferroan frame in `notecard_replay.rs`. It checks the
//! fixture is the file its digest names — the check that stops a hand-edited
//! recording passing as the pin's output — that the sections come in the order
//! the run records them, that every `read` names a script the run declared, and
//! the load-bearing one: that each script in `notecard.lsl` hashes to the
//! `script` line the recording carries, so the replay is pinned to the exact
//! LSL the engine ran.
//!
//! The recording covers the six reads the row names across twelve sections:
//! `llGetNotecardLine` and `llGetNumberOfNotecardLines` on the fresh card, the
//! cached card and the halcyon pause stance; `iwGetNotecardSegment` and its
//! past-the-end and cap knobs; the link count and the link-line and link-name
//! misses. The two paths the harness could not record without racing its own
//! pump — the link-segment fetch and the prim-wide fan-out of an answer — are
//! covered behaviourally in `notecard_replay.rs`, not here.

pub(super) const NOTECARD_TXT: &str =
    include_str!("../../../../../fixtures/script-oracle/notecard.txt");
const NOTECARD_SHA: &str = include_str!("../../../../../fixtures/script-oracle/notecard.sha256");
const NOTECARD_LSL: &str = include_str!("../../../../../fixtures/script-oracle/notecard.lsl");

const NOTECARD_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The twelve sections in `RunNotecards`' order.
const NOTECARD_SECTIONS: [&str; 12] = [
    "line",
    "count",
    "answers",
    "cap",
    "embedded",
    "cached",
    "miss",
    "wrongtype",
    "missing",
    "halcyon",
    "link",
    "link-empty",
];

fn notecard_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The tags of every script the recording declared, in declaration order.
fn notecard_script_tags() -> Vec<&'static str> {
    NOTECARD_TXT
        .lines()
        .filter_map(|line| {
            line.strip_prefix("script ")
                .map(|rest| rest.split(' ').next().unwrap_or_default())
        })
        .collect()
}

/// The recorded `script` lines as `[tag, item, asset, name, source hash]`.
fn notecard_recorded_scripts() -> Vec<[&'static str; 5]> {
    NOTECARD_TXT
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("script ")?;
            let mut f = rest.split(' ');
            Some([f.next()?, f.next()?, f.next()?, f.next()?, f.next()?])
        })
        .collect()
}

/// Each script's source as `notecard.lsl` carries it: the lines between its
/// `// == tag ==` marker and the next, rejoined with the trailing newline the
/// engine's own source string ends with, so the bytes hash to what was recorded.
pub(super) fn notecard_lsl_sources() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut tag: Option<&'static str> = None;
    let mut body: Vec<&'static str> = Vec::new();
    for line in NOTECARD_LSL.lines() {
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

#[test]
fn the_notecard_fixture_is_the_file_its_digest_names() {
    assert_eq!(
        notecard_sha256(NOTECARD_TXT.as_bytes()),
        NOTECARD_SHA.trim(),
        "notecard.txt is not the file its digest records"
    );
}

#[test]
fn the_notecard_recording_opens_with_its_pin_engine_and_card() {
    let mut lines = NOTECARD_TXT.lines();
    let pin_line = format!("pin {NOTECARD_PIN}");
    assert_eq!(lines.next(), Some(pin_line.as_str()));
    assert_eq!(lines.next(), Some("engine InWorldz.Phlox"));
    let card = lines.next().expect("the card line");
    let mut f = card
        .strip_prefix("card ")
        .expect("the card line")
        .split(' ');
    let asset = f.next().expect("the card asset");
    let item = f.next().expect("the card item");
    assert_eq!(f.next(), None, "the card line carries a trailing field");
    let prefix = "00000000-0000-0000-0000-00000375";
    assert!(
        asset.starts_with(prefix),
        "the card asset {asset} is not a Q375 key"
    );
    assert!(
        item.starts_with(prefix),
        "the card item {item} is not a Q375 key"
    );
}

#[test]
fn every_notecard_section_comes_in_the_recorded_order() {
    let sections: Vec<&str> = NOTECARD_TXT
        .lines()
        .filter_map(|line| line.strip_prefix("section "))
        .collect();
    assert_eq!(
        sections, NOTECARD_SECTIONS,
        "the sections are not the run's twelve, in order"
    );
}

#[test]
fn every_notecard_read_names_a_declared_script() {
    let declared = notecard_script_tags();
    assert!(!declared.is_empty(), "the recording declared no scripts");
    let mut sorted = declared.clone();
    sorted.sort_unstable();
    let n = sorted.len();
    sorted.dedup();
    assert_eq!(sorted.len(), n, "two scripts of the run share a tag");
    let reads: Vec<&str> = NOTECARD_TXT
        .lines()
        .filter_map(|line| line.strip_prefix("read "))
        .collect();
    assert!(!reads.is_empty(), "the recording ran no read");
    for tag in reads {
        assert!(
            declared.contains(&tag),
            "read {tag} names a script the run never declared"
        );
    }
}

#[test]
fn every_notecard_script_hashes_to_its_recorded_line() {
    let recorded = notecard_recorded_scripts();
    let sources = notecard_lsl_sources();
    assert_eq!(
        recorded.len(),
        sources.len(),
        "the recording and notecard.lsl disagree on how many scripts the run has"
    );
    for row in recorded {
        let (tag, hash) = (row[0], row[4]);
        let (_, src) = sources
            .iter()
            .find(|(t, _)| *t == tag)
            .unwrap_or_else(|| panic!("notecard.lsl carries no script {tag}"));
        assert_eq!(
            notecard_sha256(src.as_bytes()),
            hash,
            "script {tag} hashes differently than its recorded line"
        );
    }
}
