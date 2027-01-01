// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The landmark oracle replay: every section of `fixtures/landmark/round.json`,
//! recorded from the pinned C# by `cargo xtask landmark generate`, replayed
//! through `decode_asset_landmark` and the two scalar ports it reuses. The
//! inputs are mirrored from `tools/landmark-oracle/Program.cs`; every expected
//! verdict comes from the fixture, so a changed pin shows up as a red test
//! here — the rule this crate's wind replay states at the head of
//! `wind_oracle_tests.rs`.
//!
//! Unlike the wind row, which carries its inputs as Rust literals and only its
//! verdicts in the fixture, this recording carries both sides: each decode
//! row's `inputBytes` is the asset body the oracle handed the pin, and its
//! `origin` names the pinned method or test the input came from. So this file
//! reads the bytes out of `round.json` and compares them with the verdict
//! recorded beside them, and `Program.cs` is the mirror of what each row means
//! rather than a second source of inputs.
//!
//! Four things this side cannot witness, and why:
//!
//! - The pin's `FormatException` carries a type and a message; `LandmarkDecode`
//!   carries neither. A recorded throw therefore only has to be the *right
//!   refusal variant* here, and `errorType` and `errorMessage` stay the
//!   fixture's evidence of what the pin did. The two messages are mapped by
//!   name, so a regenerated fixture carrying a third one fails this file
//!   instead of passing as one of the two.
//! - Three decode rows are the one measured divergence between this port and
//!   the pin, and are asserted as such rather than compared row by row:
//!   `the_landmark_group_separator_divergence_is_read_by_the_pin_and_refused`.
//! - `compareRegionHandles`' 20 `(handle, position, region, size)` verdicts and
//!   its three overload signatures answer `Util.CompareRegionHandles`, whose
//!   port is `ferroan_client::teleport::compare_region_handles`, and
//!   ferroan-scene does not depend on ferroan-client. Its eight handle round
//!   trips are the one part of that section this crate can answer, through
//!   `inventory_edits::long_to_uints`, and the next-to-last test does; the rest
//!   is disclosed by `the_landmark_compare_region_handles_section_is_beyond_this_crate`
//!   rather than skipped.
//! - The fixture's `position` field is .NET's `float.ToString("R")`, which
//!   spells the infinities `Infinity` and the subnormal `7E-40`; Rust's `f32`
//!   `Display` spells them `inf` and a run of zeroes. The replay compares
//!   `positionBits`, never that spelling. `regionHandle` is a decimal `u64` and
//!   is compared.
//!
//! Floats are recorded as IEEE-754 bit patterns, most significant byte first
//! (`3f800000` is 1.0), the way `f32_hex` below writes them; the two NaN
//! patterns compare equal in either sign, because the pin's carries the sign
//! bit and Rust's does not and nothing downstream can tell them apart.
//!
//! The six `sourceText` rows are recordings against the pinned reference text
//! and not behavioural ones — the oracle read the sentences and the delivery
//! category out of the source, it did not run them — so this file asserts the
//! sentences Ferroan sends as literals and says where each is checked: the miss
//! sentence by `landmark_miss_body` in
//! `crates/ferroan-scene/src/frame/scene_landmark_teleport.rs`, and
//! `"Landmark region not found"` as `ferroan_client::teleport::LANDMARK_NO_REGION`,
//! which this crate cannot read. A literal asserted here is a transcription of
//! that declaration, not a link to it. The two the viewer's own asset door
//! sends — `landmark-no-asset` and `landmark-unreadable` — are transcribed and
//! consumed where they are sent, by
//! `the_viewer_asset_door_answers_the_pins_two_failure_sentences` in
//! `crates/ferroan-client/src/circuit_tests.rs`, which reads the row instead of
//! restating it; `region-handle-delivery` is the category that reply travels on
//! and is consumed by the Land-bucket case in that file.

use super::{LandmarkDecode, decode_asset_landmark};
use crate::inventory_edits::{dotnet_single_parse, long_to_uints};
use serde_json::Value;

const ROUND: &str = include_str!("../../../fixtures/landmark/round.json");

/// The three decode rows whose `local_pos` carries a group separator: the one
/// measured divergence between this port and the pin, named once here and read
/// by both the census and the generic replay so the 63 rows are accounted for
/// in one place.
const GROUP_SEPARATOR_ROWS: [&str; 3] = [
    "local-pos-group-separated-x",
    "legacy-comma-decimal-under-the-pin-culture",
    "legacy-comma-decimal-under-de-de",
];

fn round() -> Value {
    serde_json::from_str(ROUND).expect("the landmark fixture parses")
}

/// The `decode` section's rows, in the order the oracle wrote them.
fn decode_rows(round: &Value) -> &[Value] {
    round["decode"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a decode section"))
}

/// One decode row by name.
fn decode_row<'a>(round: &'a Value, name: &str) -> &'a Value {
    decode_rows(round)
        .iter()
        .find(|row| row["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture carries no decode row named {name}"))
}

/// One `scalars` row by text.
fn scalar_row<'a>(round: &'a Value, text: &str) -> &'a Value {
    round["scalars"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a scalars section"))
        .iter()
        .find(|row| row["text"].as_str() == Some(text))
        .unwrap_or_else(|| panic!("the fixture carries no scalar row for {text:?}"))
}

/// One `sourceText` row by name.
fn source_row<'a>(round: &'a Value, name: &str) -> &'a Value {
    round["sourceText"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a sourceText section"))
        .iter()
        .find(|row| row["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the fixture carries no sourceText row named {name}"))
}

/// A row's recorded bytes. The oracle writes
/// `Convert.ToHexString(...).ToLowerInvariant()`, and an empty string for both
/// the empty asset and the null one, because `InternData` 66 replaces a null
/// `Data` with `string.Empty` before the walk.
fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the recorded hex carries a half byte"
    );
    (0..text.len() / 2)
        .map(|byte| u8::from_str_radix(&text[byte * 2..byte * 2 + 2], 16).expect("a hex byte pair"))
        .collect()
}

/// The fixture's spelling of a decoded text: every code point above U+007E as
/// `<U+XXXX>`, which is what `Escape` in `tools/landmark-oracle/Program.cs`
/// does so that a recording carrying a substitution stays ASCII. Both sides
/// walk code points and not UTF-16 code units — the C# side over
/// `EnumerateRunes()`, this one over `chars()` — so an astral character is one
/// token on both and the two spellings cannot drift apart.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if character > '\u{7E}' {
            escaped.push_str(&format!("<U+{:04X}>", u32::from(character)));
        } else {
            escaped.push(character);
        }
    }
    escaped
}

fn f32_hex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn fixture_f32(hex: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(hex, 16).expect("the fixture carries f32 bits"))
}

/// A recorded float bit pattern against the one Ferroan produced. Two NaN
/// patterns compare equal whichever sign each carries, the way the wind
/// replay's `same_token` does.
fn same_f32(recorded: &str, actual: f32, context: &str) {
    if fixture_f32(recorded).is_nan() {
        assert!(
            actual.is_nan(),
            "{context}: the pin recorded NaN and Ferroan must too, it answered {}",
            f32_hex(actual)
        );
    } else {
        assert_eq!(f32_hex(actual), recorded, "{context}");
    }
}

/// One recorded scalar half against what Ferroan's port answers for the same
/// text. Ferroan's port takes the invariant half of `TryParseScalar` only, so
/// this is compared against `invariantFirstHalf` and not against the reflected
/// verdict.
fn same_scalar_half(text: &str, half: &Value, context: &str) {
    let ok = half["ok"].as_bool().expect("a recorded ok");
    let bits = half["bits"].as_str().expect("a recorded bits");
    let actual = dotnet_single_parse(text);
    if ok {
        let Some(value) = actual else {
            panic!("{context}: the recorded half reads {bits} and Ferroan refused {text:?}");
        };
        same_f32(bits, value, context);
    } else {
        assert!(
            actual.is_none(),
            "{context}: the recorded half refuses {text:?} and Ferroan read {actual:?}"
        );
    }
}

/// The recording is of the pin `landmark_asset.rs` is ported from, on the
/// runtime the oracle fails closed on. The full sha is in that file's porting
/// header and in `docs/REFERENCES.md`; this asserts the revision and its shape
/// and not a second copy of all forty characters.
#[test]
fn the_landmark_recording_is_of_the_pin_the_port_names() {
    let round = round();
    let pin = round["pin"].as_str().expect("the pin");
    assert!(
        pin.starts_with("7dbaf74dd6"),
        "{pin}: the recording is not of the pin the port cites"
    );
    assert_eq!(pin.len(), 40, "the pin is a full commit sha");
    assert!(
        pin.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{pin}: a sha and not a branch name"
    );
    // `runtime` is the one field `verify` exempts, and only in its patch number.
    let runtime = round["runtime"].as_str().expect("the runtime");
    assert!(
        runtime.starts_with(".NET 10."),
        "{runtime}: the oracle fails closed on another major, and the culture \
         and float answers below are that runtime's"
    );
    assert!(
        !round["method"].as_str().expect("the method").is_empty(),
        "the method string is part of the recording: it says what was measured \
         and what the measurement answered about the culture question"
    );
}

/// The decode section's census, which is what makes "60 replayed here and 3 by
/// the divergence test" a claim about the fixture and not about this file.
#[test]
fn the_landmark_decode_census_is_the_one_the_readme_states() {
    let round = round();
    let rows = decode_rows(&round);
    assert_eq!(rows.len(), 63, "the recorded decode rows");

    let names: Vec<&str> = rows
        .iter()
        .map(|row| row["name"].as_str().expect("a row name"))
        .collect();
    let mut distinct = names.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        names.len(),
        "every decode row carries a name the others do not"
    );

    // 43 read and 20 throw, and every row carries one of the two.
    let read = rows
        .iter()
        .filter(|row| row["outcome"].as_str() == Some("read"))
        .count();
    let thrown = rows
        .iter()
        .filter(|row| row["outcome"].as_str() == Some("throw"))
        .count();
    assert_eq!((read, thrown), (43, 20), "the read and throw split");
    assert_eq!(read + thrown, rows.len(), "no row carries a third outcome");

    // The two messages, and only the two: 16 `region_id` refusals and 4
    // `local_pos` ones. Every throw is the pin's `FormatException`, which is
    // the type this side's two variants stand for.
    let mut no_region_id = 0;
    let mut no_local_pos = 0;
    for row in rows {
        let name = row["name"].as_str().expect("a row name");
        if row["outcome"].as_str() != Some("throw") {
            continue;
        }
        assert_eq!(
            row["errorType"].as_str().expect("an error type"),
            "FormatException",
            "{name}: the pin threw a type this side has no variant for"
        );
        match row["errorMessage"].as_str().expect("an error message") {
            "landmark has no valid region_id" => no_region_id += 1,
            "landmark has no valid local_pos" => no_local_pos += 1,
            other => panic!(
                "{name}: the fixture carries a third message {other:?}, and this \
                 side has no `LandmarkDecode` variant to answer it with"
            ),
        }
    }
    assert_eq!(
        (no_region_id, no_local_pos),
        (16, 4),
        "the two messages and how many rows carry each"
    );

    // 62 rows of bytes and one null, and the null one throws exactly like the
    // empty one beside it, because `InternData` 66 substitutes `string.Empty`.
    let nulls: Vec<&str> = rows
        .iter()
        .filter(|row| row["dataKind"].as_str() == Some("null"))
        .map(|row| row["name"].as_str().expect("a row name"))
        .collect();
    assert_eq!(nulls, ["null-data"], "the one null-body row");
    let empty = decode_row(&round, "empty-data");
    let null = decode_row(&round, "null-data");
    assert_eq!(
        empty["outcome"].as_str().expect("an outcome"),
        null["outcome"].as_str().expect("an outcome"),
        "a null body and an empty body must answer alike"
    );
    assert_eq!(
        empty["errorMessage"].as_str().expect("an error message"),
        null["errorMessage"].as_str().expect("an error message"),
        "a null body throws the same refusal as the empty one, because `InternData` \
         66 replaces it with `string.Empty` before the walk"
    );

    // One row runs under de-DE and it is one of the three divergent ones; the
    // other 62 run under the culture the pin forces.
    let de_de: Vec<&str> = rows
        .iter()
        .filter(|row| row["world"].as_str() == Some("de-de"))
        .map(|row| row["name"].as_str().expect("a row name"))
        .collect();
    assert_eq!(
        de_de,
        ["legacy-comma-decimal-under-de-de"],
        "the one de-DE row"
    );
    assert_eq!(
        rows.len() - de_de.len(),
        62,
        "the rows under the pin's own culture"
    );

    // 2 texts the inventory modules write, 5 of the pin's
    // `AShortOrReorderedLandmarkIsRead`, 9 of its
    // `ALandmarkWithoutRegionOrPositionIsRefused` and 47 adversarial.
    for (needle, expected) in [
        ("GenerateLandmark", 2usize),
        ("AShortOrReorderedLandmarkIsRead", 5),
        ("ALandmarkWithoutRegionOrPositionIsRefused", 9),
        ("adversarial", 47),
    ] {
        let found = rows
            .iter()
            .filter(|row| row["origin"].as_str().expect("an origin").contains(needle))
            .count();
        assert_eq!(found, expected, "the rows whose origin names {needle}");
    }
    assert_eq!(
        2 + 5 + 9 + 47,
        rows.len(),
        "the four buckets account for every row"
    );

    // The three divergent rows are decode rows, and the generic replay leaves
    // exactly the other 60.
    for name in GROUP_SEPARATOR_ROWS {
        assert!(
            names.contains(&name),
            "{name}: a divergence test must name a row the fixture carries"
        );
    }
    assert_eq!(
        rows.len() - GROUP_SEPARATOR_ROWS.len(),
        60,
        "the rows the generic replay compares"
    );
}

/// The 60 decode rows that are not the divergence: each row's bytes through
/// `decode_asset_landmark`, against the verdict recorded beside them.
#[test]
fn sixty_landmark_decode_rows_replay_through_the_port() {
    let round = round();
    let mut replayed = 0;
    for row in decode_rows(&round) {
        let name = row["name"].as_str().expect("a row name");
        if GROUP_SEPARATOR_ROWS.contains(&name) {
            // Asserted by the divergence test, which holds both halves of it.
            continue;
        }
        replayed += 1;
        let context = format!(
            "{name} ({})",
            row["origin"].as_str().unwrap_or("<no origin recorded>")
        );
        let bytes = unhex(row["inputBytes"].as_str().expect("the recorded bytes"));
        let actual = decode_asset_landmark(&bytes);
        match row["outcome"].as_str().expect("an outcome") {
            "read" => match actual {
                LandmarkDecode::Parsed(landmark) => {
                    assert_eq!(
                        landmark.version,
                        row["version"].as_i64().expect("a recorded version") as i32,
                        "{context}: the version line"
                    );
                    assert_eq!(
                        landmark.region_id.to_string(),
                        row["regionId"].as_str().expect("a recorded region id"),
                        "{context}: the region identifier"
                    );
                    let bits = row["positionBits"]
                        .as_array()
                        .expect("the recorded position bits");
                    assert_eq!(bits.len(), 3, "{context}: three axes");
                    for (axis, recorded) in bits.iter().enumerate() {
                        same_f32(
                            recorded.as_str().expect("f32 bits"),
                            landmark.position[axis],
                            &format!("{context}: position axis {axis}"),
                        );
                    }
                    assert_eq!(
                        format!("{:016x}", landmark.region_handle),
                        row["regionHandleBits"]
                            .as_str()
                            .expect("the recorded handle bits"),
                        "{context}: the region handle"
                    );
                    assert_eq!(
                        landmark.region_handle.to_string(),
                        row["regionHandle"].as_str().expect("the recorded handle"),
                        "{context}: the region handle's decimal spelling"
                    );
                    assert_eq!(
                        &*landmark.gatekeeper,
                        row["gatekeeper"].as_str().expect("the recorded gatekeeper"),
                        "{context}: the gatekeeper"
                    );
                }
                refused => panic!(
                    "{context}: the pin read the landmark and Ferroan refused it: {refused:?}"
                ),
            },
            "throw" => {
                let expected = match row["errorMessage"].as_str().expect("an error message") {
                    "landmark has no valid region_id" => LandmarkDecode::NoRegionId,
                    "landmark has no valid local_pos" => LandmarkDecode::NoLocalPos,
                    other => panic!("{context}: an unrecognised message {other:?}"),
                };
                // The Rust enum carries no message, so the witness here is the
                // variant and not the string; the census test above holds the
                // type and the message as the pin's.
                assert_eq!(
                    actual, expected,
                    "{context}: the refusal Ferroan answered is not the one the pin threw"
                );
            }
            other => panic!("{context}: the fixture records an outcome {other:?}"),
        }
    }
    assert_eq!(
        replayed, 60,
        "the 63 recorded rows less the three divergent"
    );
}

/// The one measured divergence, asserted on both halves so a pin move that
/// changes either goes red.
///
/// `TryParseScalar` (`Source/OpenSim.Framework/AssetLandmark.cs` 121-125) is
/// `float.TryParse(s, NumberStyles.Float, InvariantCulture, out v) ||
/// float.TryParse(s, out v)`, and the second half reads the **current**
/// culture. `landmark_asset.rs` takes the invariant half only, and the reason
/// is in its header: a started process is already en-US on every thread it
/// reads a landmark on, so the fallback is reachable only where that setup was
/// skipped. The consequence the fixture measures under the pin's own forced
/// en-US is that a group-separated scalar is **read by the pin and refused by
/// Ferroan** — `"10,5"` at 105 and `"1,000"` at 1000, because .NET strips a
/// group separator without checking `NumberGroupSizes`, and en-US declares `[3]`
/// while the group here is one digit. On the teleport leg the refusal is the
/// `llTeleportAgent` miss shout and not a teleport.
///
/// This is the same shape as the wind row's thousands-separated `"1,0"`, which
/// `fixtures/wind/README.md` records: the pin's wider overload reads it and
/// Ferroan refuses it. The decision to take the invariant half stands and is
/// recorded elsewhere; nothing here asks for the second half.
#[test]
fn the_landmark_group_separator_divergence_is_read_by_the_pin_and_refused() {
    let round = round();

    // The scalar half: the invariant half refuses both texts, which is why
    // Ferroan's port refuses them, and the pin's reflected `TryParseScalar`
    // reads them anyway because its second half supplies the value.
    for (text, pin_bits, what_the_pin_read) in
        [("10,5", "42d20000", "105"), ("1,000", "447a0000", "1000")]
    {
        let context = format!("the scalar {text:?}");
        let first = &scalar_row(&round, text)["invariantFirstHalf"];
        assert!(
            !first["ok"].as_bool().expect("a recorded ok"),
            "{context}: the invariant half must refuse it, or there is no divergence \
             for this port to have"
        );
        let reflected = &scalar_row(&round, text)["pinForced"]["tryParseScalar"];
        assert!(
            reflected["ok"].as_bool().expect("a recorded ok"),
            "{context}: the pin's own method must read it, or the divergence is the \
             other way round"
        );
        assert_eq!(
            reflected["bits"].as_str().expect("the recorded bits"),
            pin_bits,
            "{context}: the pin reads it as {what_the_pin_read}, not as the text says"
        );
        assert!(
            dotnet_single_parse(text).is_none(),
            "{context}: Ferroan must refuse it, which is the port's half of the divergence"
        );
    }

    // The decode half: the same texts inside a `local_pos` line, so the refusal
    // is the document's and not only a scalar's. The fixture records the pin
    // reading all three, at the rescaled values named here.
    for (name, world, pin_x_bits, what_the_pin_read) in [
        (
            "local-pos-group-separated-x",
            "pin-forced",
            "447a0000",
            "1000",
        ),
        (
            "legacy-comma-decimal-under-the-pin-culture",
            "pin-forced",
            "42d20000",
            "105",
        ),
        (
            "legacy-comma-decimal-under-de-de",
            "de-de",
            "41280000",
            "10.5",
        ),
    ] {
        let row = decode_row(&round, name);
        let context = format!("{name} ({world})");
        assert_eq!(
            row["world"].as_str().expect("a world"),
            world,
            "{context}: the culture this row was measured under"
        );
        assert_eq!(
            row["outcome"].as_str().expect("an outcome"),
            "read",
            "{context}: the pin read the document"
        );
        let bits = row["positionBits"]
            .as_array()
            .expect("the recorded position bits");
        assert_eq!(
            bits[0].as_str().expect("the X bits"),
            pin_x_bits,
            "{context}: the pin's X is {what_the_pin_read}, which is the group \
             separator stripped and not the text's own value"
        );
        let bytes = unhex(row["inputBytes"].as_str().expect("the recorded bytes"));
        assert_eq!(
            decode_asset_landmark(&bytes),
            LandmarkDecode::NoLocalPos,
            "{context}: Ferroan must refuse a document the pin reads at X={what_the_pin_read}"
        );
    }
}

/// The `utf8` section's one probe, which is the single input both decoders'
/// replacement rules were measured on.
#[test]
fn the_landmark_invalid_bytes_probe_decodes_to_the_recorded_spelling() {
    let round = round();
    let utf8 = &round["utf8"];
    assert_eq!(
        utf8["webName"].as_str().expect("the web name"),
        "utf-8",
        "`Util.UTF8` is `Encoding.UTF8` (`Util.cs` 253), whose web name is `utf-8`"
    );
    assert!(
        !utf8["invalidBytesDecodeThrew"]
            .as_bool()
            .expect("a recorded bool"),
        "invalid bytes must reach the walk as a substitution and never as a throw"
    );
    // `[0x41, 0xC3, 0x28, 0xFF, 0x42]`: a valid byte, a lead byte whose
    // continuation is `(`, and a stray continuation byte.
    let probe = [0x41u8, 0xC3, 0x28, 0xFF, 0x42];
    assert_eq!(
        escape(&String::from_utf8_lossy(&probe)),
        utf8["invalidBytesDecoded"]
            .as_str()
            .expect("the recorded spelling"),
        "the two decoders must answer the one input both were measured on alike"
    );
    assert_eq!(
        utf8["invalidBytesDecoded"]
            .as_str()
            .expect("the recorded spelling"),
        "A<U+FFFD>(<U+FFFD>B",
        "the spelling `landmark_asset.rs`'s header quotes"
    );
}

/// The same witness over all 63 rows rather than only the probe: the fixture's
/// `decodedText` is what `Util.UTF8.GetString` made of the bytes, and this is
/// what `String::from_utf8_lossy` makes of them. `landmark_asset.rs`'s header
/// records the two rules as not the same one and no recorded input as telling
/// them apart; this measures that claim on every row, the four that carry
/// invalid bytes among them.
#[test]
fn every_landmark_decoded_text_is_rusts_lossy_decode_of_the_bytes() {
    let round = round();
    let mut rows = 0;
    for row in decode_rows(&round) {
        let name = row["name"].as_str().expect("a row name");
        let bytes = unhex(row["inputBytes"].as_str().expect("the recorded bytes"));
        assert_eq!(
            escape(&String::from_utf8_lossy(&bytes)),
            row["decodedText"].as_str().expect("the recorded text"),
            "{name}: the two decoders answer the recorded bytes differently"
        );
        rows += 1;
    }
    assert_eq!(rows, 63, "every recorded row carries a decoded text");
}

/// The 22 scalar texts, each against the half Ferroan's port takes.
#[test]
fn the_twenty_two_landmark_scalar_rows_take_the_invariant_half() {
    let round = round();
    let rows = round["scalars"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a scalars section"));
    assert_eq!(rows.len(), 22, "the literal texts the brief named");
    for row in rows {
        let text = row["text"].as_str().expect("a recorded text");
        same_scalar_half(
            text,
            &row["invariantFirstHalf"],
            &format!("the scalar {text:?}"),
        );
    }
}

/// The recording's own witness that the reflected `TryParseScalar` is
/// `first || second` and short-circuits on the first: the reflected verdict
/// equals the invariant half wherever that one succeeds, and otherwise takes
/// the current-culture half's. Without this the divergence test above would be
/// comparing Ferroan against a method nobody measured.
#[test]
fn the_landmark_recording_witnesses_try_parse_scalar_as_first_or_second() {
    let round = round();
    let rows = round["scalars"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a scalars section"));
    let mut checked = 0;
    for row in rows {
        let text = row["text"].as_str().expect("a recorded text");
        let first = &row["invariantFirstHalf"];
        let first_ok = first["ok"].as_bool().expect("a recorded ok");
        for world in ["pinForced", "deDe"] {
            let context = format!("the scalar {text:?} under {world}");
            let second = &row[world]["secondHalf"];
            let reflected = &row[world]["tryParseScalar"];
            let second_ok = second["ok"].as_bool().expect("a recorded ok");
            assert_eq!(
                reflected["ok"].as_bool().expect("a recorded ok"),
                first_ok || second_ok,
                "{context}: `TryParseScalar` is `first || second` and short-circuits"
            );
            if reflected["ok"].as_bool().expect("a recorded ok") {
                let supplied = if first_ok { first } else { second };
                assert_eq!(
                    reflected["bits"], supplied["bits"],
                    "{context}: the half that supplied the value"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 44, "22 texts under two worlds");
}

/// The three worlds' separators, which are the whole of the divergence: the
/// second half reads the current culture, and en-US's group separator is the
/// comma a legacy server wrote as a decimal point.
#[test]
fn the_landmark_culture_section_names_the_separators_the_divergence_rides() {
    let round = round();
    let culture = &round["culture"];
    assert_eq!(
        culture["formatProvider"]
            .as_str()
            .expect("the format provider"),
        "en-US",
        "`Culture.FormatProvider`'s own name"
    );
    assert!(
        culture["currentCultureIsThePinCulture"]
            .as_bool()
            .expect("a recorded bool"),
        "the culture the rows were measured under is the pin's and not the runner's"
    );
    let worlds = culture["worlds"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries three worlds"));
    assert_eq!(worlds.len(), 3, "the three worlds the oracle measured");
    let mut seen = Vec::new();
    for world in worlds {
        let name = world["name"].as_str().expect("a world name");
        seen.push(name.to_string());
        let (decimal, group) = match name {
            "pin-forced" | "pin-forced-new-thread" => (".", ","),
            "de-de" => (",", "."),
            other => panic!("an unrecorded world {other}"),
        };
        assert_eq!(
            world["decimalSeparator"]
                .as_str()
                .expect("a decimal separator"),
            decimal,
            "{name}: the separator the second half reads as a decimal point"
        );
        assert_eq!(
            world["groupSeparator"].as_str().expect("a group separator"),
            group,
            "{name}: the separator the second half reads as a group separator"
        );
        // The two-argument `float.TryParse` of the two texts the invariant half
        // refuses, which is the second half of `TryParseScalar`.
        assert!(
            world["commaDecimalSecondHalf"]["ok"]
                .as_bool()
                .expect("a recorded ok"),
            "{name}: the second half must read `10,5` in every world recorded"
        );
        assert!(
            world["groupedSecondHalf"]["ok"]
                .as_bool()
                .expect("a recorded ok"),
            "{name}: the second half must read `1,000` in every world recorded"
        );
    }
    assert_eq!(
        seen,
        ["pin-forced", "pin-forced-new-thread", "de-de"],
        "the three worlds in the order the oracle measured them"
    );

    let world = |name: &str| {
        worlds
            .iter()
            .find(|entry| entry["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the fixture carries no world named {name}"))
    };
    // Under the pin's en-US the comma texts are rescaled rather than refused;
    // under de-DE, where `,` is the decimal separator, the same bytes read what
    // they say. That movement, and not the arithmetic, is the divergence.
    assert_eq!(
        world("pin-forced")["commaDecimalSecondHalf"]["bits"],
        "42d20000"
    );
    assert_eq!(world("pin-forced")["groupedSecondHalf"]["bits"], "447a0000");
    assert_eq!(world("de-de")["commaDecimalSecondHalf"]["bits"], "41280000");
    assert_eq!(world("de-de")["groupedSecondHalf"]["bits"], "3f800000");
    // A thread started after the pin's default is set is what a frame thread is,
    // and `DefaultThreadCurrentCulture` is what reaches it.
    assert_eq!(
        world("pin-forced-new-thread")["currentCulture"]
            .as_str()
            .expect("a culture name"),
        "en-US",
        "the worker thread inherits the pin's default and not the runner's"
    );
    assert_eq!(
        world("pin-forced-new-thread")["defaultThreadCurrentCulture"]
            .as_str()
            .expect("a culture name"),
        "en-US",
        "`Culture.SetDefaultCurrentCulture()` is what the worker inherits"
    );
    assert_eq!(
        world("pin-forced-new-thread")["commaDecimalSecondHalf"]["bits"],
        world("pin-forced")["commaDecimalSecondHalf"]["bits"],
        "the worker thread answers the second half as the pin's thread does"
    );
    assert_eq!(
        world("de-de")["defaultThreadCurrentCulture"]
            .as_str()
            .expect("a culture name"),
        "en-US",
        "the de-DE world sets only the current culture, as the pin's own test does"
    );
}

/// The sentences and the delivery category, read out of the pinned source text
/// by the oracle and not executed there. This side asserts the literals it
/// sends; see the module doc for where each is declared and checked.
#[test]
fn the_landmark_sentences_are_the_ones_ferroan_sends() {
    let round = round();
    let rows = round["sourceText"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture carries a sourceText section"));
    // Five sentences and one category, and the split is asserted rather than
    // only the total: a row that arrived with neither kind would otherwise be
    // counted and pass.
    let sentences = rows
        .iter()
        .filter(|row| row["kind"].as_str() == Some("source-text"))
        .count();
    let categories = rows
        .iter()
        .filter(|row| row["kind"].as_str() == Some("source-category"))
        .count();
    assert_eq!(sentences, 5, "the five recorded sentences");
    assert_eq!(categories, 1, "the one recorded delivery category");
    assert_eq!(rows.len(), 6, "and no row of any other kind");
    for row in rows {
        let name = row["name"].as_str().expect("a row name");
        assert!(
            matches!(
                row["kind"].as_str().expect("a kind"),
                "source-text" | "source-category"
            ),
            "{name}: the oracle read this out of the pinned text and did not run it"
        );
        assert_eq!(
            row["fileSha256"].as_str().expect("a file sha").len(),
            64,
            "{name}: a SHA-256 of the whole pinned file"
        );
        assert!(
            row["note"].as_str().expect("a note").len() > 40,
            "{name}: a row that records a line says why that line is the pin's answer"
        );
    }

    // The miss sentence, composed the way the concatenation at
    // `LSLSystemAPI.cs` 4630 composes it: the two literals with the argument
    // between them. The argument is the oracle's own and not the pin's.
    let miss = source_row(&round, "llTeleportAgent-miss");
    let literals = miss["stringLiterals"]
        .as_array()
        .expect("the two literals on that line");
    assert_eq!(
        literals.len(),
        2,
        "the sentence is two literals and an argument"
    );
    let argument = miss["landmark"].as_str().expect("the oracle's argument");
    let composed = format!(
        "{}{}{}",
        literals[0].as_str().expect("the first literal"),
        argument,
        literals[1].as_str().expect("the second literal")
    );
    assert_eq!(
        composed,
        miss["sentence"].as_str().expect("the recorded sentence"),
        "the row composes its own sentence from its own literals"
    );
    // The sentence Ferroan shouts. `landmark_miss_body` in
    // `crates/ferroan-scene/src/frame/scene_landmark_teleport.rs` formats it and
    // `script_error_shout` prefixes `"Script error: "`; this literal is the
    // transcription of that, and the declaration site is where it is checked.
    assert_eq!(
        composed,
        format!("llTeleportAgent: Could not find landmark '{argument}' in the object's inventory."),
        "the miss sentence Ferroan's landmark leg shouts"
    );
    assert_eq!(
        miss["file"].as_str().expect("a file"),
        "Source/Phlox.ScriptEngine/LSLSystemAPI.cs",
        "the leg the sentence is read out of"
    );
    assert_eq!(
        miss["line"].as_u64().expect("a line number"),
        4630,
        "the line"
    );

    // The refusal both entity-transfer modules send. Ferroan's is
    // `ferroan_client::teleport::LANDMARK_NO_REGION`, which this crate cannot
    // read because ferroan-scene does not depend on ferroan-client.
    for name in [
        "landmark-region-not-found",
        "landmark-region-not-found-hypergrid",
    ] {
        let row = source_row(&round, name);
        let sentence = row["sentence"].as_str().expect("the recorded sentence");
        assert_eq!(
            sentence, "Landmark region not found",
            "{name}: the refusal `RequestTeleportLandmark` sends"
        );
        let literals = row["stringLiterals"]
            .as_array()
            .expect("the literals on the line");
        assert_eq!(
            literals.len(),
            1,
            "{name}: one literal, because the sentence carries no interpolation"
        );
        assert_eq!(
            literals[0].as_str().expect("the literal"),
            sentence,
            "{name}: the literal and the sentence are the same text"
        );
        assert!(
            row["landmark"].is_null(),
            "{name}: the sentence takes no argument"
        );
        assert!(
            row["sourceLine"]
                .as_str()
                .expect("a source line")
                .contains(sentence),
            "{name}: the recorded source line carries the sentence verbatim"
        );
    }
    assert_ne!(
        source_row(&round, "landmark-region-not-found")["file"]
            .as_str()
            .expect("a file"),
        source_row(&round, "landmark-region-not-found-hypergrid")["file"]
            .as_str()
            .expect("a file"),
        "the sentence is recorded twice because two modules send it"
    );

    // The viewer's own two asset sentences, both out of
    // `HandleTeleportLandmarkRequest`. Ferroan's are
    // `ferroan_client::teleport::LANDMARK_NO_ASSET` and `…::LANDMARK_UNREADABLE`,
    // which this crate cannot read; the consumption that matters is in
    // `crates/ferroan-client/src/circuit_tests.rs`, where the door's test reads
    // these two rows and asserts the packet carries what they record.
    for (name, line, sentence) in [
        (
            "landmark-no-asset",
            10730,
            "Could not find the landmark asset data",
        ),
        (
            "landmark-unreadable",
            10743,
            "Could not read the landmark asset data",
        ),
    ] {
        let row = source_row(&round, name);
        assert_eq!(
            row["file"].as_str().expect("a file"),
            "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
            "{name}: the viewer's own handler and not a module's"
        );
        assert_eq!(
            row["line"].as_u64().expect("a line number"),
            line,
            "{name}: the line the pin sends from"
        );
        assert_eq!(
            row["sentence"].as_str().expect("the recorded sentence"),
            sentence,
            "{name}: the sentence the viewer hears"
        );
        let literals = row["stringLiterals"]
            .as_array()
            .expect("the literals on the line");
        assert_eq!(
            literals.len(),
            1,
            "{name}: one literal, because neither sentence interpolates the asset"
        );
        assert_eq!(
            literals[0].as_str().expect("the literal"),
            sentence,
            "{name}: the literal and the sentence are the same text"
        );
        assert!(
            row["landmark"].is_null(),
            "{name}: the sentence takes no argument"
        );
        assert!(
            row["sourceLine"]
                .as_str()
                .expect("a source line")
                .contains(sentence),
            "{name}: the recorded source line carries the sentence verbatim"
        );
    }
    assert_ne!(
        source_row(&round, "landmark-no-asset")["line"],
        source_row(&round, "landmark-unreadable")["line"],
        "the two answers are two sends and not one"
    );

    // The category the region-handle reply travels on. It is not a sentence and
    // carries no string literal, which is why the oracle gives it its own kind:
    // `SendRegionHandle`'s line names a `ThrottleOutPacketType` member and
    // nothing a sentence half could read. Ferroan's consumption is the Land
    // bucket — `crates/ferroan-client/src/circuit_tests.rs`'s
    // `the_region_handle_reply_waits_for_the_land_bucket_and_leaves_when_it_resumes`
    // — and this row is what says Land is the right category to wait in.
    let delivery = source_row(&round, "region-handle-delivery");
    assert_eq!(
        delivery["kind"].as_str().expect("a kind"),
        "source-category",
        "the row records a category and not a sentence"
    );
    assert_eq!(
        delivery["file"].as_str().expect("a file"),
        "Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs",
        "the viewer's own send"
    );
    assert_eq!(
        delivery["line"].as_u64().expect("a line number"),
        3833,
        "the line `SendRegionHandle` writes packet 310 on"
    );
    assert_eq!(
        delivery["sentence"]
            .as_str()
            .expect("the recorded category"),
        "Land",
        "the category the pin delivers the reply on"
    );
    assert!(
        delivery["stringLiterals"]
            .as_array()
            .expect("the literals on the line")
            .is_empty(),
        "a line naming an enum member holds no string literal"
    );
    assert!(
        delivery["sourceLine"]
            .as_str()
            .expect("a source line")
            .contains("ThrottleOutPacketType.Land"),
        "the recorded source line carries the category verbatim"
    );
    assert!(
        delivery["sourceLine"]
            .as_str()
            .expect("a source line")
            .contains("OutPacket(reply,"),
        "and the send itself, so the row names the call and not only its argument"
    );
}

/// The `compareRegionHandles` section is **not** replayed here, and this test
/// discloses that rather than letting the section go unread: its 20 verdicts and
/// its three overload signatures answer `Util.CompareRegionHandles`, whose port
/// is `ferroan_client::teleport::compare_region_handles`, and ferroan-scene does
/// not depend on ferroan-client. What this crate can answer from the section is
/// the eight handle round trips, and the next test does.
#[test]
fn the_landmark_compare_region_handles_section_is_beyond_this_crate() {
    let round = round();
    let section = &round["compareRegionHandles"];
    let overloads = section["overloads"]
        .as_array()
        .expect("the three signatures, read off the compiled assembly");
    assert_eq!(
        overloads.len(),
        3,
        "the overloads the pin's assembly carries"
    );
    let parameters: Vec<u64> = overloads
        .iter()
        .map(|overload| overload["parameters"].as_u64().expect("a parameter count"))
        .collect();
    assert_eq!(
        parameters,
        [4, 6, 7],
        "the landmark leg calls the seven-argument one"
    );
    assert!(
        section["overloadTheLandmarkLegCalls"]
            .as_str()
            .expect("the note")
            .contains("seven-argument"),
        "the recording names the overload the landmark leg calls and why"
    );
    let cases = section["cases"].as_array().expect("the 20 verdicts");
    assert_eq!(cases.len(), 20, "the recorded verdicts");
    for case in cases {
        let name = case["name"].as_str().expect("a case name");
        assert!(case["returned"].is_boolean(), "{name}: a recorded verdict");
        assert_eq!(
            case["regionOffsetBits"]
                .as_array()
                .expect("the offset bits")
                .len(),
            3,
            "{name}: three axes out"
        );
    }
    assert_eq!(
        section["roundTrips"]
            .as_array()
            .expect("the round trips")
            .len(),
        8,
        "the eight pairs the next test replays"
    );
}

/// The eight `UIntsToLong` / `RegionHandleToWorldLoc` pairs, through
/// `inventory_edits::long_to_uints`, which is this crate's port of the pin's
/// `X = handle >> 32` and `Y = handle & 0xffffffff` (`Util.cs` 426-430) and its
/// documented inverse. The forward direction has no port here, so the recorded
/// handle is taken from the fixture and not recomputed: the witness is that
/// Ferroan's unpacking answers the pin's own for all eight pairs, including
/// `uint.MaxValue` in each word and both at once, and that the handle carries no
/// grid mask.
#[test]
fn the_eight_landmark_handle_round_trips_replay_through_long_to_uints() {
    let round = round();
    let trips = round["compareRegionHandles"]["roundTrips"]
        .as_array()
        .expect("the recorded round trips");
    assert_eq!(trips.len(), 8, "the eight recorded pairs");
    for trip in trips {
        let name = trip["name"].as_str().expect("a trip name");
        let handle = u64::from_str_radix(trip["handleBits"].as_str().expect("the handle bits"), 16)
            .expect("a handle");
        let (x, y) = long_to_uints(handle);
        assert_eq!(
            x,
            trip["backToX"].as_u64().expect("the recorded X") as u32,
            "{name}: the high word"
        );
        assert_eq!(
            y,
            trip["backToY"].as_u64().expect("the recorded Y") as u32,
            "{name}: the low word"
        );
        assert_eq!(
            handle.to_string(),
            trip["handle"].as_str().expect("the recorded handle"),
            "{name}: the handle's decimal spelling"
        );
        assert_eq!(
            trip["roundTripped"].as_bool().expect("a recorded bool"),
            u64::from(x) == trip["x"].as_u64().expect("the recorded X in")
                && u64::from(y) == trip["y"].as_u64().expect("the recorded Y in"),
            "{name}: the pair is its own inverse"
        );
    }
}
