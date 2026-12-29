// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The `convert-numbers` recording (Q877) replayed over both widths.
//!
//! The recording is `fixtures/script-oracle/convert-numbers.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the pin. It holds no
//! script's verdicts but one: it calls `Convert.ToDouble` and `Convert.ToSingle`
//! directly, over en-US, on every text the row names — all twenty-five
//! `White_Space` code points at both ends of a digit and of each of the two
//! words, the eight near misses that are not white, the signs of NaN and of the
//! infinity symbol, embedded and trailing NULs, exponents, group separators,
//! overflow to the infinity, underflow to zero, a negative zero and the empty
//! text — and writes each row's answer as the value's own bits or as the
//! `FormatException`'s type and message. `section double` and `section single`
//! carry the same texts in the same order, so a row that one width answers and
//! the other refuses is visible here rather than argued about.
//!
//! The comparison is against the runtime's bits and not against a Ferroan round
//! trip: an `OK` row is compared as the hexadecimal the engine wrote from
//! `BitConverter.DoubleToInt64Bits` and `SingleToInt32Bits`, and an `ERR` row as
//! the type and message .NET threw. The digest (`convert-numbers.sha256`,
//! written by the oracle beside it) covers the file, and `script_oracle_digests`
//! checks it for every set without this one naming it.
//!
//! The escape is the recording's own and is checked here in both directions:
//! [`unescape`] feeds the functions and [`escape`] reads back what it took, so a
//! mis-parse cannot quietly compare the wrong text against the right answer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use ferroan_scripting::{ScriptThread, convert_to_double, convert_to_single};
use sha2::{Digest, Sha256};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

const RECORDING: &str = include_str!("../../../fixtures/script-oracle/convert-numbers.txt");
const DIGEST: &str = include_str!("../../../fixtures/script-oracle/convert-numbers.sha256");
const SCRIPT: &str = include_str!("../../../fixtures/script-oracle/convert-numbers-hollow.lsl");

/// The floor under the row count, so a section that stopped being read cannot
/// pass as a clean one. The set carries 903 texts per width.
const ROW_FLOOR: usize = 900;

/// One recorded row: the text the runtime was given, as the recording escapes
/// it, and the answer it gave, as one string.
struct Row {
    escaped: String,
    answer: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording's escape of one text: a code unit below U+0020 as `\xxxx`, one
/// above U+007E as `\uxxxx`, and the printable ASCII between them raw. The C#
/// side walks UTF-16 code units and this loop walks code points; the two agree
/// because no text in the case list is outside the BMP, which [`unescape`]
/// relies on for its own reading.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let unit = u32::from(ch);
        if unit < 0x20 {
            out.push('\\');
            out.push_str(&format!("{unit:04x}"));
        } else if unit > 0x7e {
            out.push_str(&format!("\\u{unit:04x}"));
        } else {
            out.push(ch);
        }
    }
    out
}

/// The inverse of [`escape`], over the code units the recording carries. None of
/// them is a surrogate, so every unit becomes one `char`.
fn unescape(escaped: &str) -> String {
    let bytes = escaped.as_bytes();
    let mut out = String::with_capacity(escaped.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'\\' {
            assert!(
                (0x20..=0x7e).contains(&bytes[at]),
                "a raw byte outside the printable range in {escaped:?}"
            );
            out.push(bytes[at] as char);
            at += 1;
            continue;
        }
        let mut cursor = at + 1;
        if cursor < bytes.len() && bytes[cursor] == b'u' {
            cursor += 1;
        }
        let digits = escaped
            .get(cursor..cursor + 4)
            .unwrap_or_else(|| panic!("a short escape in {escaped:?}"));
        let unit = u32::from_str_radix(digits, 16)
            .unwrap_or_else(|_| panic!("a non-hex escape in {digits:?}"));
        let ch = char::from_u32(unit)
            .unwrap_or_else(|| panic!("the recording carries the surrogate unit {unit:#06x}"));
        out.push(ch);
        at = cursor + 4;
    }
    out
}

/// The recording, split into its two width sections and its one script section.
struct Recording {
    double: Vec<Row>,
    single: Vec<Row>,
    script: BTreeSet<String>,
}

/// Read the fixture, checking its digest, its pin and the engine it ran on.
fn recording() -> Recording {
    assert_eq!(
        DIGEST.trim(),
        sha256_hex(RECORDING.as_bytes()),
        "convert-numbers.sha256 is not the digest of convert-numbers.txt"
    );
    let mut double = Vec::new();
    let mut single = Vec::new();
    let mut script = BTreeSet::new();
    let mut section = "";
    for line in RECORDING.lines() {
        if let Some(rest) = line.strip_prefix("pin ") {
            assert_eq!(
                rest, PIN,
                "convert-numbers.txt is not the recording at the pin"
            );
            continue;
        }
        if let Some(rest) = line.strip_prefix("section ") {
            section = match rest {
                "double" | "single" | "script-hollow" => rest,
                other => panic!("convert-numbers.txt carries an unknown section {other:?}"),
            };
            continue;
        }
        match section {
            "double" | "single" => {
                assert!(line.starts_with("case "), "a {section} row reads {line:?}");
                let (escaped, answer) = split_row(&line["case ".len()..]);
                // The escape is canonical, so reading it back and writing it
                // again is the same string; a mis-parse would not survive that.
                assert_eq!(escape(&unescape(&escaped)), escaped, "an unfaithful escape");
                let row = Row { escaped, answer };
                if section == "double" {
                    double.push(row);
                } else {
                    single.push(row);
                }
            }
            "script-hollow" => {
                script.insert(line.to_owned());
            }
            _ => panic!("convert-numbers.txt opens with {line:?} before any section"),
        }
    }
    assert_eq!(
        script
            .iter()
            .filter(|line| line.starts_with("engine "))
            .count(),
        1,
        "the script section names one engine"
    );
    assert!(
        script.iter().any(|line| line == "engine InWorldz.Phlox"),
        "convert-numbers.txt was not recorded on the pinned Phlox engine"
    );
    assert!(
        script
            .iter()
            .any(|line| line.as_str() == format!("script {}", sha256_hex(SCRIPT.as_bytes()))),
        "convert-numbers-hollow.lsl is not the script the engine ran"
    );
    Recording {
        double,
        single,
        script,
    }
}

/// Split one row into its escaped text and its answer. The split is on the
/// first answer keyword; the set's case table carries no text holding either,
/// and [`escape`]'s canonicality check above is what would show a row that did.
fn split_row(row: &str) -> (String, String) {
    for keyword in [" OK ", " ERR "] {
        if let Some(at) = row.find(keyword) {
            return (row[..at].to_owned(), row[at + 1..].to_owned());
        }
    }
    panic!("a convert-numbers row carries no answer: {row:?}");
}

/// What Ferroan answers where the recording says the runtime threw: the row's
/// whole answer, the `ERR` keyword and the `FormatException`'s own type and
/// message, whose text names the input the runtime escaped. Every recorded throw
/// is this one, at both widths.
fn throw(escaped: &str) -> String {
    format!("ERR FormatException The input string '{escaped}' was not in a correct format.")
}

#[test]
fn the_recording_carries_both_widths_over_the_same_texts() {
    let recording = recording();
    assert!(
        recording.double.len() >= ROW_FLOOR,
        "the double section carries {} rows",
        recording.double.len()
    );
    assert_eq!(
        recording.single.len(),
        recording.double.len(),
        "the two widths do not carry the same number of rows"
    );
    let texts: BTreeSet<&str> = recording
        .double
        .iter()
        .map(|row| row.escaped.as_str())
        .collect();
    assert_eq!(
        texts.len(),
        recording.double.len(),
        "a text is recorded twice at one width"
    );
    for (wide, narrow) in recording.double.iter().zip(&recording.single) {
        assert_eq!(
            wide.escaped, narrow.escaped,
            "the two widths are not in the same order"
        );
    }
    // Every row is one of the two shapes the compares below know: an `OK` with
    // the width's own number of hex digits, or the one throw. A row holding
    // another type or another message would fail those compares for a reason
    // this test does not name, so it is caught here instead.
    for (rows, width) in [(&recording.double, 16usize), (&recording.single, 8)] {
        for row in rows {
            if let Some(bits) = row.answer.strip_prefix("OK ") {
                assert_eq!(bits.len(), width, "an answer of the wrong width");
                assert!(
                    bits.chars().all(|ch| ch.is_ascii_hexdigit()),
                    "an answer that is not hex: {bits:?}"
                );
            } else {
                assert_eq!(
                    row.answer,
                    throw(&row.escaped),
                    "a throw the compares below do not cover"
                );
            }
        }
    }
    // The row's own case is in the table at both ends of the split: a thin space
    // before a word carries and the same space before a digit throws, so a
    // section that lost one of the two would not witness the row.
    for rows in [&recording.double, &recording.single] {
        let thin: Vec<&Row> = rows
            .iter()
            .filter(|row| row.escaped.starts_with("\\u202f"))
            .collect();
        assert!(thin.len() >= 10, "only {} thin-space rows", thin.len());
        assert!(
            thin.iter().any(|row| row.answer.starts_with("OK ")),
            "no thin-space row carries"
        );
        assert!(
            thin.iter().any(|row| row.answer.starts_with("ERR ")),
            "no thin-space row throws"
        );
    }
}

#[test]
fn convert_to_double_answers_every_recorded_row() {
    let recording = recording();
    for row in &recording.double {
        let text = unescape(&row.escaped);
        let answer = match convert_to_double(&text) {
            Some(value) => format!("OK {:016x}", value.to_bits()),
            None => throw(&row.escaped),
        };
        assert_eq!(
            answer, row.answer,
            "Convert.ToDouble({:?}) answers {answer:?} and the pin answered {:?}",
            text, row.answer
        );
    }
}

#[test]
fn convert_to_single_answers_every_recorded_row() {
    let recording = recording();
    for row in &recording.single {
        let text = unescape(&row.escaped);
        let answer = match convert_to_single(&text) {
            Some(value) => format!("OK {:08x}", value.to_bits()),
            None => throw(&row.escaped),
        };
        assert_eq!(
            answer, row.answer,
            "Convert.ToSingle({:?}) answers {answer:?} and the pin answered {:?}",
            text, row.answer
        );
    }
}

/// The two widths agree on every recorded row's carry-or-throw, which is the
/// half of `convert_to_single`'s contract that does not depend on precision.
#[test]
fn the_two_widths_agree_on_which_texts_carry() {
    let recording = recording();
    for (wide, narrow) in recording.double.iter().zip(&recording.single) {
        let text = unescape(&wide.escaped);
        assert_eq!(
            convert_to_double(&text).is_some(),
            convert_to_single(&text).is_some(),
            "the widths part on {:?}",
            text
        );
        assert_eq!(
            wide.answer.starts_with("OK "),
            narrow.answer.starts_with("OK "),
            "the recording's two widths part on {:?}",
            text
        );
    }
}

/// The script section is the row's own case: a hollow value written through
/// `llUnescapeURL` from its escape, which the engine's `PRIM_TYPE` arm reads
/// through `Convert.ToDouble`. Ferroan's side of it is replayed in
/// `ferroan-scene`'s `convert_numbers_replay`; what is checked here is that the
/// recording holds the case and that the answer is the one the clamp gives.
#[test]
fn the_script_section_holds_the_row_own_case() {
    let recording = recording();
    let lines: Vec<&str> = recording.script.iter().map(String::as_str).collect();
    let hollow = lines
        .iter()
        .find(|line| line.starts_with("hollow-profile after "))
        .unwrap_or_else(|| panic!("the script section carries no hollow profile"));
    assert_eq!(*hollow, "hollow-profile after 49500");
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("hollow-profile before ")),
        "the hollow profile is not read before the script runs"
    );
    // Two says on channel 0, the script's own before and after markers, and the
    // run state the engine reached.
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.starts_with("said 0 "))
            .count(),
        2,
        "the script did not say both of its lines"
    );
}

/// The text as `llUnescapeURL`'s argument: every byte outside RFC 3986's
/// unreserved set as `%XX` in upper-case hex, the spelling the recording's own
/// hollow script uses for the same two code points.
fn url_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The three `LIST_STAT_NUM_COUNT` values of the review's table, replayed as a
/// running script over the recording's own three rows.
///
/// The pin converts every element with `Convert.ToDouble` inside a `try` whose
/// `catch` drops the failure (`LSLSystemAPI.cs` 16405-16406) and returns
/// `nums.Count` for `LIST_STAT_NUM_COUNT` (16425), so the count of a
/// one-element list *is* the recording's verdict on that element's text: an
/// `OK` row is one conversion and an `ERR` row is none. The three rows are the
/// table's — the word `Infinity`, which is not en-US's infinity symbol and
/// throws (line 881), the symbol U+221E, which carries (line 874), and U+202F
/// before `NaN`, which the word arm's `Trim()` carries where the digit arm's
/// six whites do not (line 336).
///
/// The counts are read off those rows and not written beside them, and each
/// text reaches the script through `llUnescapeURL` with its percent escapes
/// built from the row's own text, so a row that changed fails here instead of
/// drifting. This is a running script and not a call into the converter: the
/// statistics arm is the one place a script's string reached a second parser
/// of its own.
#[test]
fn the_statistic_counts_follow_the_recorded_conversions() {
    let recording = recording();
    const ROWS: [(&str, &str); 3] = [
        ("word", "Infinity"),
        ("symbol", "\\u221e"),
        ("thin-nan", "\\u202fNaN"),
    ];
    let mut source =
        String::from("default\n{\n    state_entry()\n    {\n        string verdicts = \"\";\n");
    let mut expected = String::new();
    for (index, (label, spelling)) in ROWS.iter().enumerate() {
        let row = recording
            .double
            .iter()
            .find(|row| row.escaped == *spelling)
            .unwrap_or_else(|| panic!("the recording carries no row {spelling:?}"));
        assert!(
            row.answer.starts_with("OK ") || row.answer.starts_with("ERR "),
            "an answer the count does not read: {spelling:?} {}",
            row.answer
        );
        let count = if row.answer.starts_with("OK ") { 1 } else { 0 };
        // Two statements and not one cast chain: the engine's parser refuses a
        // cast applied to a cast, so the count lands in an integer local first
        // and the local is what the line carries. The local is named by index
        // because a label is not always an identifier.
        let name = format!("c{index}");
        let url = url_escape(&unescape(&row.escaped));
        source.push_str(&format!(
            "        integer {name} = (integer)llListStatistics(LIST_STAT_NUM_COUNT, [llUnescapeURL(\"{url}\")]);\n"
        ));
        source.push_str(&format!(
            "        verdicts = verdicts + \"count.{label} \" + (string){name} + \"\\n\";\n"
        ));
        expected.push_str(&format!("count.{label} {count}\n"));
    }
    source.push_str("        llSay(0, verdicts);\n    }\n}\n");

    let mut worker = ScriptThread::start().unwrap();
    let (said, _) = worker
        .run_script(source.as_bytes(), true)
        .expect("the count script ran");
    assert_eq!(said.channel, 0);
    let message = String::from_utf8(said.message).unwrap();
    assert_eq!(message, expected, "the statistic counts differ");
    worker.stop().unwrap();
}
