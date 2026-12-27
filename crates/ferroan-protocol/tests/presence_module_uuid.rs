// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! [`ferroan_protocol::uuid_from_text`] replays the `uuid-ctor` case of the
//! presence-module recording: every text `tools/presence-module-oracle` put
//! through `OpenMetaverse.UUID`'s string constructor on the assembly the pin
//! links, and the sixteen bytes each produced or the word `throws`.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use ferroan_protocol::uuid_from_text;
use serde_json::Value;
use uuid::Uuid;

fn recording() -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/presence-module");
    let document: Value =
        serde_json::from_str(&fs::read_to_string(root.join("observations.json")).unwrap()).unwrap();
    assert_eq!(
        document["env"]["openmetaverse"].as_str(),
        Some("1.2.0.0"),
        "the recording is not the UtopiaSkye.OpenMetaverse 1.2.9 assembly's"
    );
    document
}

fn rows(document: &Value, case: &str) -> Vec<Value> {
    document["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["case"].as_str() == Some(case))
        .unwrap_or_else(|| panic!("the recording carries no case {case}"))["rows"]
        .as_array()
        .unwrap()
        .clone()
}

/// The constructor's accept set, row by row, and the disagreement with
/// `Uuid::parse_str` the documents rest on, in both directions over the same
/// thirty rows. A wrong implementation goes red here rather than in a packet:
/// `parse_str` refuses the space-padded and tail-carrying forms these rows
/// accept and accepts the urn and brace forms they refuse, and a rule that
/// trims every whitespace character accepts the CR, LF, vertical-tab,
/// form-feed and U+00A0 rows they refuse.
#[test]
fn the_uuid_constructor_accepts_exactly_the_recorded_texts() {
    let document = recording();
    let rows = rows(&document, "uuid-ctor");
    assert_eq!(
        rows.len(),
        30,
        "the recording carries a different row count"
    );
    for row in &rows {
        let text = row["text"].as_str().unwrap();
        let recorded = row["bytes"].as_str().unwrap();
        let read = uuid_from_text(text).map(|id| {
            let mut hex = String::with_capacity(32);
            for byte in id.as_bytes() {
                hex.push_str(&format!("{byte:02X}"));
            }
            hex
        });
        let expected = if recorded == "throws" {
            None
        } else {
            Some(recorded.to_owned())
        };
        assert_eq!(
            read.as_deref(),
            expected.as_deref(),
            "text {text:?} is read differently from the assembly"
        );
    }
    // The disagreement in both directions, over the same thirty rows. `parse_str`
    // reads thirty-two or thirty-six characters and nothing else, so it refuses
    // what the constructor forgives and accepts what the constructor throws on.
    // Dashes outside the four dashed places are not among the forms it forgives:
    // both readings refuse `0000-0000-0000-4000-8000-000000000861`, which is
    // what rules out stripping the dashes and reading what is left.
    let mut only_constructor = Vec::new();
    let mut only_parse_str = Vec::new();
    for row in &rows {
        let text = row["text"].as_str().unwrap();
        match (
            uuid_from_text(text).is_some(),
            Uuid::parse_str(text).is_ok(),
        ) {
            (true, false) => only_constructor.push(text),
            (false, true) => only_parse_str.push(text),
            _ => {}
        }
    }
    assert_eq!(
        only_parse_str,
        [
            "{00000000-0000-4000-8000-000000000861}",
            "urn:uuid:00000000-0000-4000-8000-000000000861",
        ],
        "the two forms the constructor throws on and `parse_str` reads, in the \
         order the recording lists them"
    );
    assert_eq!(
        only_constructor.len(),
        12,
        "the forms the constructor reads and `parse_str` refuses, each carrying \
         a space in front, a tail past the digits it reads, or both"
    );
}

/// The bare-hex and dashed readings ignore their tails, so a text longer than
/// the digits it reads is accepted on the digits alone. The recording carries
/// one of each; this holds the threshold the two branches turn on, which no
/// single recorded row states on its own.
#[test]
fn the_two_readings_take_their_thirty_second_and_thirty_sixth_unit() {
    let dashed = "00000000-0000-4000-8000-000000000861";
    assert_eq!(
        uuid_from_text(dashed).map(|id| id.as_bytes().to_vec()),
        Some(vec![
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x08, 0x61,
        ]),
        "the dashed form does not read"
    );
    // Thirty-five characters with the dashes in the dashed places: the dashed
    // reading needs thirty-six, so this falls to the bare one and its window
    // carries the dashes.
    assert_eq!(uuid_from_text("00000000-0000-4000-8000-00000000086"), None);
    // The same thirty-five with a space in front is still thirty-five.
    assert_eq!(
        uuid_from_text(&format!(" {dashed}")),
        uuid_from_text(&format!("  {dashed}")),
        "a leading space changes the reading"
    );
    // Thirty-two hex digits with a space on either side, which the recording
    // accepts, and thirty-one, which it refuses.
    let bare = "00000000000040008000000000000861";
    assert_eq!(uuid_from_text(bare), uuid_from_text(dashed));
    assert_eq!(
        uuid_from_text(&format!("{bare} ")).map(|id| id.to_string()),
        Some(dashed.to_owned())
    );
    assert_eq!(
        uuid_from_text(&format!(" {bare}")).map(|id| id.to_string()),
        Some(dashed.to_owned())
    );
    assert_eq!(uuid_from_text(&bare[..31]), None);
}
