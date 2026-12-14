// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The wire layer against the capture: the envelope steps of
//! `fixtures/profiles/service.json`, the member forms of
//! `fixtures/profiles/members.json` and the scalar forms of
//! `fixtures/profiles/scalars.json`, recorded by the pinned connector,
//! `OSD.SerializeMembers` on a real `BaseHttpServer`, and the pinned runtime's
//! own answer for a Real and for a UUID text. The expectations are the recorded
//! output of `tools/profiles-oracle` at OpenSim-NGC/OpenSim-Tranquillity
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a, not a reading of the source.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use ferroan_diag::{PROFILES_RPC_BYTES, PROFILES_RPC_DEPTH};

use super::rpc::{MAX_RPC_BODY_BYTES, MAX_RPC_DEPTH};
use super::{
    JsonRpcRegistry, JsonRpcResponse, Osd, OsdMembers, deserialize_json, deserialize_members,
    handle_post_root, serialize_json_string,
};
use crate::profiles::{
    UserAppData, UserClassifiedAdd, UserPreferences, UserProfileNotes, UserProfilePick,
    UserProfileProperties,
};

/// docs/LIMITS.md records these for `profiles.rpc-bytes` and `profiles.rpc-depth`.
const DOCUMENTED_MAX_RPC_BYTES: usize = 1024 * 1024;
const DOCUMENTED_MAX_RPC_DEPTH: usize = 128;

fn local() -> IpAddr {
    IpAddr::from(Ipv4Addr::LOCALHOST)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `fixtures/profiles/scalars.json`, compiled in so a fixture that is missing or
/// moved fails the build rather than skipping the comparison.
fn scalars() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/scalars.json"
    ))
    .expect("scalars.json parses")
}

/// `fixtures/profiles/members.json`, compiled in so a fixture that is missing or
/// moved fails the build rather than skipping the comparison.
fn members() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/members.json"
    ))
    .expect("members.json parses")
}

/// One answer the pin gave, which is `{ok, value}` or the `{ok, error,
/// message}` a throw became; a throw is a failure here, not an expectation.
fn recorded(row: &serde_json::Value, key: &str, context: &str) -> String {
    let answer = &row[key];
    assert!(
        answer["ok"].as_bool().unwrap_or(false),
        "{context}{key} threw: {answer}"
    );
    answer["value"]
        .as_str()
        .unwrap_or_else(|| panic!("{context}{key}"))
        .to_owned()
}

/// The input one recorded row carries. A Real arrives by its bits, because `NaN`
/// and the two infinities have no JSON number that round trips to them; every
/// other form is the JSON text the pin's own writer gave it, which `coerce`
/// records as `text` and `osd_as_string` as `json`.
fn recorded_input(row: &serde_json::Value, context: &str) -> Osd {
    if let Some(bits) = row["bits"].as_str() {
        let value = u64::from_str_radix(bits, 16)
            .unwrap_or_else(|error| panic!("{context}the recorded bits are hex: {error}"));
        return Osd::Real(f64::from_bits(value));
    }
    let text = row["text"]
        .as_str()
        .or_else(|| row["json"].as_str())
        // `osd_as_string` wraps every answer in the oracle's `Guard`, so its
        // `json` column is `{ok, value}` and not the text itself.
        .or_else(|| row["json"]["value"].as_str())
        .unwrap_or_else(|| panic!("{context}the row carries no text: {row}"));
    osd_of_text(text, context)
}

/// The value the recorded JSON text carries. It is read as a member of an
/// object, because a bare scalar is not a document this reader accepts — the
/// capture records a top-level array as a 500 too — and a request body does not
/// carry one either.
fn osd_of_text(text: &str, context: &str) -> Osd {
    let body = format!("{{\"v\":{text}}}");
    let parsed = deserialize_json(body.as_bytes(), MAX_RPC_DEPTH)
        .unwrap_or_else(|error| panic!("{context}{body} parses: {error:?}"));
    parsed.get("v").clone()
}

/// One `coerce` row read end to end: the map the recorded form goes into, the
/// class that carries the field, and the field afterwards. The record's own
/// field name is asserted, so a cell cannot be read by a kind that does not
/// carry it.
fn coerced(kind: &str, field: &str, osd: &Osd) -> String {
    let (recorded_field, value) = match kind {
        "uuid" => {
            let mut map = Osd::map();
            map.insert("ClassifiedId", osd.clone());
            (
                "ClassifiedId",
                deserialize_members::<UserClassifiedAdd>(&map)
                    .classified_id
                    .to_string(),
            )
        }
        "int" => {
            let mut map = Osd::map();
            map.insert("CreationDate", osd.clone());
            (
                "CreationDate",
                deserialize_members::<UserClassifiedAdd>(&map)
                    .creation_date
                    .to_string(),
            )
        }
        "byte" => {
            let mut map = Osd::map();
            map.insert("Flags", osd.clone());
            (
                "Flags",
                deserialize_members::<UserClassifiedAdd>(&map)
                    .flags
                    .to_string(),
            )
        }
        "bool" => {
            let mut map = Osd::map();
            map.insert("TopPick", osd.clone());
            let read = deserialize_members::<UserProfilePick>(&map).top_pick;
            // The record spells a boolean the way C#'s `Convert.ToString` does,
            // `True` and `False`, so the read is rendered that way and not in
            // Rust's lowercase.
            (
                "TopPick",
                if read {
                    "True".to_owned()
                } else {
                    "False".to_owned()
                },
            )
        }
        "string" => {
            let mut map = Osd::map();
            map.insert("Name", osd.clone());
            ("Name", deserialize_members::<UserClassifiedAdd>(&map).name)
        }
        "string, null default" => {
            let mut map = Osd::map();
            map.insert("Notes", osd.clone());
            (
                "Notes",
                deserialize_members::<UserProfileNotes>(&map)
                    .notes
                    .unwrap_or_else(|| "<null>".to_owned()),
            )
        }
        other => panic!("unrecorded kind {other}"),
    };
    assert_eq!(
        field, recorded_field,
        "the record's field for a {kind} cell"
    );
    value
}

/// The class the record names, as the member map a fresh instance of it gives.
fn fresh_members(label: &str) -> Osd {
    match label {
        "UserClassifiedAdd" => UserClassifiedAdd::fresh().to_osd(),
        "UserProfilePick" => UserProfilePick::fresh().to_osd(),
        "UserProfileNotes" => UserProfileNotes::fresh().to_osd(),
        "UserProfileProperties" => UserProfileProperties::fresh().to_osd(),
        "UserPreferences" => UserPreferences::fresh().to_osd(),
        "UserAppData" => UserAppData::fresh().to_osd(),
        other => panic!("unrecorded class {other}"),
    }
}

/// The class the record names, with `map` read into a fresh instance of it and
/// written back the way `SerializeMembers` and `SerializeJsonString` do.
fn read_class(label: &str, map: &Osd) -> String {
    match label {
        "UserClassifiedAdd" => {
            serialize_json_string(&deserialize_members::<UserClassifiedAdd>(map).to_osd())
        }
        "UserProfilePick" => {
            serialize_json_string(&deserialize_members::<UserProfilePick>(map).to_osd())
        }
        "UserProfileNotes" => {
            serialize_json_string(&deserialize_members::<UserProfileNotes>(map).to_osd())
        }
        "UserProfileProperties" => {
            serialize_json_string(&deserialize_members::<UserProfileProperties>(map).to_osd())
        }
        "UserPreferences" => {
            serialize_json_string(&deserialize_members::<UserPreferences>(map).to_osd())
        }
        "UserAppData" => serialize_json_string(&deserialize_members::<UserAppData>(map).to_osd()),
        other => panic!("unrecorded class {other}"),
    }
}

fn refuse_count(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// The envelope steps the wire layer answers without a method handler: the
/// version, the unknown, blank and missing method, the malformed body, the two
/// the pin answers 500 with no body, and the two content types it refuses. The
/// steps that reach a handler (`avatarpicksrequest` and the rest) are P1.11e.
const ENVELOPE_STEPS: &[&str] = &[
    "version is a number",
    "unknown method",
    "blank method",
    "no method key",
    "malformed json",
    "top level array",
    "number past long",
    "charset suffix refused",
    "json type refused",
];

#[test]
fn the_envelope_cases_match_the_capture() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/service.json"
    ))
    .expect("service.json parses");
    let steps = fixture["steps"].as_array().expect("steps is an array");
    // The registry is empty until P1.11e registers the eighteen names, so every
    // method the capture reaches a handler with is out of scope here; the steps
    // below are the ones the envelope alone answers.
    let registry = JsonRpcRegistry::new();
    let mut checked = 0;
    for step in steps {
        let label = step["label"].as_str().expect("label");
        if !ENVELOPE_STEPS.contains(&label) {
            continue;
        }
        checked += 1;
        let body = step["body"].as_str().expect("body").as_bytes();
        let request_type = step["requestType"].as_str().expect("requestType");
        let shard = step["shard"].as_bool().expect("shard");
        let reply = handle_post_root(request_type, body, local(), shard, &registry);
        let context = format!("{label}: ");
        assert_eq!(
            reply.status,
            step["status"].as_u64().expect("status") as u16,
            "{context}status"
        );
        assert_eq!(
            reply.content_type,
            step["contentType"].as_str().expect("contentType"),
            "{context}content type"
        );
        assert_eq!(
            hex(&reply.body),
            step["reply"].as_str().expect("reply"),
            "{context}reply"
        );
    }
    assert_eq!(
        checked,
        ENVELOPE_STEPS.len(),
        "every named envelope step is in the capture"
    );
}

/// The capture's own record: each step the wire layer answers is one the pin
/// answered, and the two 500s carry no body while every 200 carries the
/// `text/html; charset=UTF-8` default the pin leaves.
#[test]
fn the_capture_records_what_the_wire_layer_answers() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/service.json"
    ))
    .expect("service.json parses");
    let steps = fixture["steps"].as_array().expect("steps is an array");
    for label in ENVELOPE_STEPS {
        let step = steps
            .iter()
            .find(|step| step["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("{label} is in the capture"));
        let status = step["status"].as_u64().expect("status");
        if *label == "top level array" || *label == "number past long" {
            assert_eq!(status, 500, "{label} is the 500 the cast throws");
            assert_eq!(step["reply"].as_str(), Some(""), "{label} has no body");
        } else if *label == "charset suffix refused" || *label == "json type refused" {
            assert_eq!(status, 404, "{label} is the 404 the content type refuses");
            assert_eq!(step["reply"].as_str(), Some(""), "{label} has no body");
        } else {
            assert_eq!(status, 200, "{label} is answered 200");
        }
    }
}

fn round_trip(base: &str, serialized: &str) -> String {
    let osd = deserialize_json(serialized.as_bytes(), 256).expect("the recorded map parses");
    match base {
        "UserClassifiedAdd" => {
            serialize_json_string(&deserialize_members::<UserClassifiedAdd>(&osd).to_osd())
        }
        "UserProfilePick" => {
            serialize_json_string(&deserialize_members::<UserProfilePick>(&osd).to_osd())
        }
        "UserProfileNotes" => {
            serialize_json_string(&deserialize_members::<UserProfileNotes>(&osd).to_osd())
        }
        "UserProfileProperties" => {
            serialize_json_string(&deserialize_members::<UserProfileProperties>(&osd).to_osd())
        }
        "UserPreferences" => {
            serialize_json_string(&deserialize_members::<UserPreferences>(&osd).to_osd())
        }
        "UserAppData" => serialize_json_string(&deserialize_members::<UserAppData>(&osd).to_osd()),
        other => panic!("members.json names an unknown class {other}"),
    }
}

#[test]
fn the_member_forms_round_trip_through_the_capture() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../fixtures/profiles/members.json"
    ))
    .expect("members.json parses");
    let members = fixture["members"].as_array().expect("members is an array");
    let mut checked = 0;
    for member in members {
        let label = member["label"].as_str().expect("label");
        let serialized = member["serialized"].as_str().expect("serialized");
        let base = label.split(" defaults").next().unwrap_or(label);
        // The oracle's own round trip first: its recorded map re-serializes to
        // itself, so a difference below is Ferroan's, not the capture's.
        assert_eq!(
            member["round_trip"].as_str(),
            Some(serialized),
            "{label}: the capture round trips"
        );
        assert_eq!(
            member["same"].as_bool(),
            Some(true),
            "{label}: the capture agrees"
        );
        assert_eq!(
            round_trip(base, serialized),
            serialized,
            "{label}: the member forms round trip"
        );
        checked += 1;
    }
    assert_eq!(
        checked,
        members.len(),
        "every recorded member case round trips"
    );
    assert!(
        members.len() >= 12,
        "members.json carries the six classes at their set values and their defaults"
    );
}

/// The two texts a Real goes out as, both recorded at the pin: `OSD.AsString`,
/// which is what the reply's `id` carries when the request sent a number, and
/// `OSDParser.SerializeJsonString`, which is what the writer emits. They are
/// not one text — the exponent letter's case and the infinity words differ —
/// and the record covers both ends of the exponent window, a negative zero,
/// the subnormal, the two extremes, NaN and both infinities.
///
/// One value diverges and the test says so rather than passing over it: an
/// exact tie between two 16-digit texts, which .NET rounds half to even and
/// [`ferroan_llsd`]'s shortest form does not. That divergence is recorded in
/// `crates/ferroan-llsd/README.md` and left to its own item; this asserts the
/// pin's text and ours both, so it cannot widen silently or be read as a match.
#[test]
fn the_real_forms_match_the_pinned_runtime() {
    let fixture = scalars();
    let reals = fixture["reals"].as_array().expect("reals is an array");
    let mut checked = 0;
    let mut diverged = 0;
    for row in reals {
        let label = row["label"].as_str().expect("label");
        let context = format!("{label}: ");
        let bits =
            u64::from_str_radix(row["bits"].as_str().expect("bits"), 16).expect("bits are hex");
        let value = f64::from_bits(bits);
        let pin_as_string = recorded(row, "as_string", &context);
        let pin_json = recorded(row, "json", &context);
        let ours_as_string = Osd::Real(value).as_string();
        let ours_json = serialize_json_string(&Osd::Real(value));
        if ours_as_string == pin_as_string && ours_json == pin_json {
            checked += 1;
            continue;
        }
        assert_eq!(
            pin_as_string, PIN_TIE_TEXT,
            "{context}an unrecorded divergence: the pin answered {pin_as_string}"
        );
        assert_eq!(
            pin_json, PIN_TIE_TEXT,
            "{context}the writer's text for the tie"
        );
        assert_eq!(
            ours_as_string, OUR_TIE_TEXT,
            "{context}the tie this crate inherits, recorded not fixed"
        );
        assert_eq!(
            ours_json, OUR_TIE_TEXT,
            "{context}the writer's text for the tie"
        );
        diverged += 1;
    }
    assert_eq!(
        diverged, 1,
        "the one recorded divergence is the one exact tie"
    );
    assert_eq!(
        checked + diverged,
        reals.len(),
        "every recorded real is compared"
    );
    assert!(
        reals.len() >= 26,
        "scalars.json carries the exponent window's edges, the subnormal, the \
         extremes, NaN and both infinities"
    );
}

/// A request body carries a UUID field as a JSON string, and the pin reads that
/// text through `UUID.TryParse`, leaving `UUID.Zero` where it is not a UUID.
/// Rust's `Uuid::parse_str` is not that grammar: it takes the braced and
/// `urn:uuid:` texts the pin refuses and refuses the space-padded ones the pin
/// accepts, so each of those spellings is in the record, along with the
/// 36-character bodies whose hyphens are not at indexes 8, 13, 18 and 23 and
/// the tab, newline and NUL forms at either end.
#[test]
fn the_uuid_texts_match_what_deserialize_members_answers() {
    let fixture = scalars();
    let rows = fixture["uuid_text"]
        .as_array()
        .expect("uuid_text is an array");
    let zero = "00000000-0000-0000-0000-000000000000";
    let mut checked = 0;
    for row in rows {
        let input = row["input"].as_str().expect("input");
        let context = format!("{input:?}: ");
        let expected = recorded(row, "field", &context);

        // The rule the wire layer relies on: the field is what `UUID.TryParse`
        // answers, and the zero UUID where it refuses.
        let try_parse = &row["try_parse"];
        if try_parse["ok"].as_bool().unwrap_or(false) {
            assert_eq!(
                try_parse["value"].as_str(),
                Some(expected.as_str()),
                "{context}the field is TryParse's answer"
            );
        } else {
            assert_eq!(
                expected, zero,
                "{context}a refused text leaves the zero UUID"
            );
        }

        // And the path the wire layer actually runs: the string on the request
        // map, read into a fresh instance by `DeserializeMembers`.
        let mut map = Osd::map();
        map.insert("ClassifiedId", Osd::String(input.to_owned()));
        let classified = deserialize_members::<UserClassifiedAdd>(&map);
        assert_eq!(
            classified.classified_id.to_string(),
            expected,
            "{context}ClassifiedId"
        );
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded text is read");
    assert!(
        rows.len() >= 15,
        "scalars.json carries the braced, urn, simple, padded, tab, newline and \
         NUL spellings"
    );
}

/// The `id` is copied out before the version is tested
/// (`BaseHttpServer.cs` 1448), so a number the request sends as its `id`
/// reaches the reply through `OSD.AsString`. This drives the real `POST /`
/// function over the bodies `scalars.json`'s `json_id` array records and
/// compares the reply with what the pin's own reader answered for each, which
/// is what keeps the unit test above from being the whole of the evidence.
///
/// The array also decides the status of a body the reader refuses. The pin
/// calls `OSDParser.DeserializeJson` inside a `try` that catches only
/// `LitJson.JsonException` (1431-1439), so a recorded `json_exception` of false
/// means the throw escapes to the 500 with no body — which is the shape
/// `service.json`'s "number past long" step carries, and the reason that step's
/// own literal is in the array: it is the cell that says the mapping is the
/// capture's and not a reading of it.
#[test]
fn a_real_id_reaches_the_reply_as_the_pin_writes_it() {
    let fixture = scalars();
    let reals = fixture["reals"].as_array().expect("reals is an array");
    let rows = fixture["json_id"].as_array().expect("json_id is an array");
    let registry = JsonRpcRegistry::new();
    let mut checked = 0;
    let mut refused = 0;
    let mut dropped = 0;
    for row in rows {
        let literal = row["literal"].as_str().expect("literal");
        let text = row["body"].as_str().expect("body");
        let context = format!("{literal}: ");
        let reply = handle_post_root(
            "application/json-rpc",
            text.as_bytes(),
            local(),
            false,
            &registry,
        );
        if !row["ok"].as_bool().expect("ok") {
            let json = row["json_exception"].as_bool().expect("json_exception");
            let error = row["error"].as_str().expect("error");
            if json {
                assert_eq!(reply.status, 200, "{context}a JSON exception is caught");
                let sent = String::from_utf8_lossy(&reply.body);
                assert!(
                    sent.contains("\"code\":-32604"),
                    "{context}the caught throw is the internal error: {sent}"
                );
            } else {
                assert_eq!(
                    reply.status, 500,
                    "{context}{error} escapes the catch clause"
                );
                assert!(
                    reply.body.is_empty(),
                    "{context}an escaping throw has no body"
                );
            }
            refused += 1;
            checked += 1;
            continue;
        }

        let expected = row["as_string"].as_str().expect("as_string");
        assert_eq!(reply.status, 200, "{context}the pin answers 200");
        let sent = String::from_utf8_lossy(&reply.body);
        // The handler sets `jsonRpcResponse.Id = val.AsString()`
        // (`BaseHttpServer.cs` 1448), whose setter is
        // `Reply["id"] = OSD.FromString(value)` (`JsonRpcResponse.cs` 105), and
        // `Serialize()` ends in `OSDParser.SerializeJsonString(Reply)` (139),
        // which drops a member whose value is the empty string. So an empty
        // `AsString` means the reply carries no `id` at all rather than an empty
        // one — which is the shape `service.json`'s "null id" step answers.
        if expected.is_empty() {
            dropped += 1;
            assert!(
                !sent.contains("\"id\":"),
                "{context}an empty AsString is dropped, not written empty: {sent}"
            );
            assert!(
                sent.starts_with("{\"jsonrpc\":"),
                "{context}the envelope opens with what it does carry: {sent}"
            );
        } else {
            assert!(
                sent.starts_with(&format!("{{\"id\":\"{expected}\"")),
                "{context}the reply's id is not the recorded AsString: {sent}"
            );
        }
        assert!(
            sent.ends_with("\"message\":\"No handler defined for no_such\"}}"),
            "{context}the rest of the envelope is the pin's: {sent}"
        );

        // And the reader's own answer: the id text above is `AsString` of what
        // `DeserializeJson` boxed, so the type has to be the recorded one and,
        // for a Real, the bits have to be one of the recorded reals.
        let request = deserialize_json(text.as_bytes(), MAX_RPC_DEPTH)
            .unwrap_or_else(|error| panic!("{context}{literal} parses: {error:?}"));
        let boxed = match request.get("id") {
            Osd::Real(_) => "Real",
            Osd::Integer(_) => "Integer",
            Osd::Boolean(_) => "Boolean",
            Osd::String(_) => "String",
            Osd::Map(_) => "Map",
            Osd::Array(_) => "Array",
            _ => "Unknown",
        };
        assert_eq!(
            boxed,
            row["id_type"].as_str().expect("id_type"),
            "{context}the OSD type the pin boxed the id as"
        );
        if boxed == "Real" {
            if let Osd::Real(value) = request.get("id") {
                let bits = format!("{:016x}", f64::to_bits(*value));
                let value_row = reals
                    .iter()
                    .find(|row| row["bits"].as_str() == Some(bits.as_str()))
                    .unwrap_or_else(|| {
                        panic!("{context}{literal} is not among the recorded reals")
                    });
                assert_eq!(
                    recorded(value_row, "as_string", &context),
                    expected,
                    "{context}the reply's id is the recorded AsString of the recorded value"
                );
            }
        }
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded body is driven");
    assert!(
        rows.len() >= 12 && refused >= 1 && dropped >= 1,
        "the array carries the exponent window's edges, a negative zero, a \
         number past `double`'s range, the capture's own past-long literal, a \
         boolean, an integer, a string, a null, a map and an array, and at \
         least one body whose AsString is empty and so drops the member"
    );
}

/// `OSD.AsString` of every OSD type a body can carry, which is the text the
/// reply's `id` carries and the text a `string` field is read through. The
/// boolean is the cell that matters: the pin writes `"1"` and `"0"`, and this
/// crate answered Rust's own words for it until the record said otherwise.
#[test]
fn the_as_string_forms_match_the_pinned_runtime() {
    let fixture = scalars();
    let rows = fixture["osd_as_string"]
        .as_array()
        .expect("osd_as_string is an array");
    let mut checked = 0;
    for row in rows {
        let label = row["label"].as_str().expect("label");
        let context = format!("{label}: ");
        let expected = recorded(row, "as_string", &context);
        let osd = recorded_input(row, &context);
        assert_eq!(
            osd.as_string(),
            expected,
            "{context}OSD.AsString of the recorded value"
        );
        // And the same value written out, which is the other text the wire layer
        // produces and the one whose differences `format_json_real` names: a
        // whole real carries `.0`, an infinity is `Infinity.0` and an exponent
        // letter is uppercase.
        assert_eq!(
            serialize_json_string(&osd),
            recorded(row, "json", &context),
            "{context}SerializeJsonString of the recorded value"
        );
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded form is read");
    assert!(
        rows.len() >= 12,
        "the record carries a boolean both ways, four integers, five reals \
         including `NaN` and an infinity, and a string both ways"
    );
}

/// The exact tie `crates/ferroan-llsd/README.md` records: the pin rounds half
/// to even, `format_real`'s shortest form does not.
const PIN_TIE_TEXT: &str = "0.7068252563476562";
const OUR_TIE_TEXT: &str = "0.7068252563476563";

/// A default model answers only the members the writer does not drop, which is
/// the rule the capture's defaults rows record and what makes a wrong drop rule
/// fail rather than pass.
#[test]
fn a_default_model_answers_only_what_the_writer_keeps() {
    let classified = serialize_json_string(&UserClassifiedAdd::fresh().to_osd());
    assert_eq!(classified, r#"{"GlobalPos":"<0,0,0>"}"#);
    let app = serialize_json_string(&UserAppData::fresh().to_osd());
    assert_eq!(
        app, r#"{"UserId":"00000000-0000-0000-0000-000000000000"}"#,
        "a string field holding the zero UUID's text is kept, a UUID field is not"
    );
    let notes = serialize_json_string(&UserProfileNotes::fresh().to_osd());
    assert_eq!(notes, "{}", "a null note is an undef the writer drops");
}

#[test]
fn the_request_bounds_refuse_instead_of_reading() {
    assert_eq!(
        MAX_RPC_BODY_BYTES, DOCUMENTED_MAX_RPC_BYTES,
        "docs/LIMITS.md records {DOCUMENTED_MAX_RPC_BYTES} bytes for profiles.rpc-bytes"
    );
    assert_eq!(
        MAX_RPC_DEPTH, DOCUMENTED_MAX_RPC_DEPTH,
        "docs/LIMITS.md records {DOCUMENTED_MAX_RPC_DEPTH} for profiles.rpc-depth"
    );

    let registry = JsonRpcRegistry::new();
    let before_bytes = refuse_count(PROFILES_RPC_BYTES);
    let big = vec![b'x'; MAX_RPC_BODY_BYTES + 1];
    let reply = handle_post_root("application/json-rpc", &big, local(), false, &registry);
    assert_eq!(reply.status, 500, "a body past the cap is refused");
    assert!(reply.body.is_empty());
    assert_eq!(
        refuse_count(PROFILES_RPC_BYTES),
        before_bytes + 1,
        "the body bound reports itself once through ferroan-diag"
    );

    let before_depth = refuse_count(PROFILES_RPC_DEPTH);
    let deep = format!(
        "{}1{}",
        "[".repeat(MAX_RPC_DEPTH + 72),
        "]".repeat(MAX_RPC_DEPTH + 72)
    );
    let reply = handle_post_root(
        "application/json-rpc",
        deep.as_bytes(),
        local(),
        false,
        &registry,
    );
    assert_eq!(reply.status, 500, "nesting past the cap is refused");
    assert!(reply.body.is_empty());
    assert_eq!(
        refuse_count(PROFILES_RPC_DEPTH),
        before_depth + 1,
        "the nesting bound reports itself once through ferroan-diag"
    );
}

/// The capture's eighty-deep params are under the cap, so the bound refuses only
/// what the pin would recurse on, not a body the pin answers.
#[test]
fn nesting_under_the_cap_is_parsed() {
    let deep = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":\"1\",\"method\":\"x\",\"params\":{}1{}}}",
        "[".repeat(80),
        "]".repeat(80)
    );
    let registry = JsonRpcRegistry::new();
    let reply = handle_post_root(
        "application/json-rpc",
        deep.as_bytes(),
        local(),
        false,
        &registry,
    );
    // The method is unregistered, so the envelope answers, not the depth bound.
    assert_eq!(reply.status, 200);
    assert!(
        reply
            .body
            .starts_with(b"{\"id\":\"1\",\"jsonrpc\":\"2.0\",\"error\"")
    );
}

/// A registered method is dispatched with the caller's address and the shard
/// flag on the request map, as `BaseHttpServer.cs` 1459-1460 place them, and the
/// handler's result is the reply's. The eighteen real handlers are P1.11e; this
/// pins the dispatch the wire layer makes around one of them.
#[test]
fn a_registered_method_is_dispatched_with_the_caller_keys() {
    let mut registry = JsonRpcRegistry::new();
    registry.insert(
        "echo",
        Arc::new(|req: &Osd, resp: &mut JsonRpcResponse| {
            let address = req.get("__opensim_remote_address").as_string();
            let shard = *req.get("__opensim_llhttprequest") == Osd::Boolean(true);
            resp.result = Some(Osd::Array(vec![Osd::String(address), Osd::Boolean(shard)]));
            true
        }),
    );
    let body = r#"{"jsonrpc":"2.0","id":"1","method":"echo"}"#;
    let reply = handle_post_root(
        "application/json-rpc",
        body.as_bytes(),
        local(),
        true,
        &registry,
    );
    assert_eq!(reply.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&reply.body),
        r#"{"id":"1","jsonrpc":"2.0","result":["127.0.0.1",true]}"#,
        "the handler saw the caller's address and the shard flag"
    );
}

/// A handler that answers false without setting a code is the `-32604` the
/// pin's unspecified-error path answers (`BaseHttpServer.cs` 1462-1468).
#[test]
fn a_handler_that_answers_false_without_a_code_is_internal_error() {
    let mut registry = JsonRpcRegistry::new();
    registry.insert(
        "fail",
        Arc::new(|_req: &Osd, _resp: &mut JsonRpcResponse| false),
    );
    let body = r#"{"jsonrpc":"2.0","id":"1","method":"fail"}"#;
    let reply = handle_post_root(
        "application/json-rpc",
        body.as_bytes(),
        local(),
        false,
        &registry,
    );
    assert_eq!(reply.status, 200);
    assert_eq!(
        String::from_utf8_lossy(&reply.body),
        r#"{"id":"1","jsonrpc":"2.0","error":{"code":-32604}}"#,
        "a false answer with no code of its own is the internal error"
    );
}

/// An empty, whitespace or comment-only body reads as no value, and the
/// `(OSDMap)` cast on it throws where the wire layer does not catch: 500 with no
/// body, the status the sibling port in `ferroan-client` pins. The capture has
/// no such step, so this is the row's own bound on the malformed request.
#[test]
fn an_empty_body_is_a_500_not_an_envelope() {
    let registry = JsonRpcRegistry::new();
    for body in ["", "   ", "// only a comment", "/* mid */"] {
        let reply = handle_post_root(
            "application/json-rpc",
            body.as_bytes(),
            local(),
            false,
            &registry,
        );
        assert_eq!(reply.status, 500, "{body:?} reads as no value");
        assert!(reply.body.is_empty(), "{body:?} has no body");
    }
}

/// `OSD.DeserializeMembers` reads a field by the type it declares, so a member
/// of another type is coerced and not defaulted. Every cell of that rule is
/// recorded: one row per declared kind against every form a body can carry it
/// in, including the texts that are not numbers, the integers that do not fit a
/// byte, the reals on both sides of a half-to-even tie and the three a JSON
/// number cannot carry.
#[test]
fn the_coerced_forms_match_what_deserialize_members_answers() {
    let fixture = members();
    let rows = fixture["coerce"].as_array().expect("coerce is an array");
    let mut checked = 0;
    for row in rows {
        let kind = row["kind"].as_str().expect("kind");
        let field = row["field"].as_str().expect("field");
        let text = row["text"].as_str().expect("text");
        let context = format!("{kind} {field} <- {text}: ");
        assert!(
            row["ok"].as_bool().unwrap_or(false),
            "{context}the pin threw: {row}"
        );
        let osd = recorded_input(row, &context);
        assert_eq!(
            coerced(kind, field, &osd),
            row["value"].as_str().expect("value"),
            "{context}the coerced field"
        );
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded cell is read");
    assert!(
        rows.len() >= 150,
        "the record carries every declared kind against every form a body can \
         carry it in, and a fixture that lost rows would still pass the floor \
         only by losing them in whole kinds"
    );
}

/// The same rule over a whole map at once, which is the shape a client that
/// sends the wrong type for an object produces: every member carries the same
/// OSD type and the pin coerces each field independently rather than refusing
/// the map or stopping at the first mismatch.
#[test]
fn a_map_whose_every_member_mismatches_is_coerced_field_by_field() {
    let fixture = members();
    let rows = fixture["mismatch"]
        .as_array()
        .expect("mismatch is an array");
    let mut checked = 0;
    for row in rows {
        let label = row["label"].as_str().expect("label");
        let variant = row["variant"].as_str().expect("variant");
        let text = row["value"].as_str().expect("value");
        let context = format!("{label} {variant}: ");
        assert!(
            row["ok"].as_bool().unwrap_or(false),
            "{context}the pin threw: {row}"
        );
        let osd = osd_of_text(text, &context);
        let mut map = Osd::map();
        match fresh_members(label) {
            Osd::Map(fresh) => {
                for (key, _) in fresh {
                    map.insert(key, osd.clone());
                }
            }
            other => panic!("{context}{label} gives no members: {other:?}"),
        }
        assert_eq!(
            read_class(label, &map),
            row["after"].as_str().expect("after"),
            "{context}the whole map"
        );
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded map is read");
    assert_eq!(
        rows.len(),
        24,
        "six classes against the four variants, one map each"
    );
}

/// The JSON number texts a body can carry where an `int` field is expected, read
/// by the wire layer's own reader and then by `DeserializeMembers`. The two ends
/// decide the reader: a number past `long` is the one the pin's cast throws on,
/// which is the literal `service.json`'s "number past long" step records and the
/// capture answers 500 with no body, and `1e400` is the one it saturates.
#[test]
fn a_number_text_reaches_an_int_field_the_way_the_pins_reader_boxes_it() {
    let fixture = members();
    let rows = fixture["coerce_numbers"]
        .as_array()
        .expect("coerce_numbers is an array");
    let mut checked = 0;
    let mut refused = 0;
    for row in rows {
        let text = row["text"].as_str().expect("text");
        let context = format!("{text}: ");
        let body = format!("{{\"n\":{text}}}");
        let parsed = deserialize_json(body.as_bytes(), MAX_RPC_DEPTH);
        if !row["ok"].as_bool().expect("ok") {
            assert!(
                parsed.is_err(),
                "{context}the pin threw {} and this reader must refuse too",
                row["error"].as_str().expect("error")
            );
            refused += 1;
            checked += 1;
            continue;
        }
        let osd = parsed
            .unwrap_or_else(|error| panic!("{context}the pin read it and this must too: {error:?}"))
            .get("n")
            .clone();
        assert_eq!(
            serialize_json_string(&osd),
            row["osd"].as_str().expect("osd"),
            "{context}the OSD the pin boxed"
        );
        let mut map = Osd::map();
        map.insert("CreationDate", osd);
        assert_eq!(
            deserialize_members::<UserClassifiedAdd>(&map)
                .creation_date
                .to_string(),
            row["field"].as_str().expect("field"),
            "{context}the int field"
        );
        checked += 1;
    }
    assert_eq!(checked, rows.len(), "every recorded number text is read");
    assert_eq!(refused, 1, "the one text past `long` is the one refusal");
    assert!(
        rows.len() >= 12,
        "the record carries both ends of the integer range, the two that do not \
         fit an int, the saturation and the tie"
    );
}
