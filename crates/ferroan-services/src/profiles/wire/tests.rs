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
/// (`BaseHttpServer.cs` 1449), so a number the request sends as its `id`
/// reaches the reply through `OSD.AsString`. This drives the real `POST /`
/// function over those numbers and compares the reply with the record, which
/// is what keeps the unit test above from being the whole of the evidence.
#[test]
fn a_real_id_reaches_the_reply_as_the_pin_writes_it() {
    let fixture = scalars();
    let reals = fixture["reals"].as_array().expect("reals is an array");
    let registry = JsonRpcRegistry::new();
    // Bodies a viewer or another server can send: the version, whole values
    // either side of the exponent window, an exponential one, a negative zero
    // and a number past `double`'s range, which .NET's `double.Parse`
    // saturates to an infinity and Rust's parse does too.
    let bodies = [
        "2.0", "1e15", "1e16", "1e17", "1e-5", "0.5", "-0.0", "1e400",
    ];
    for body in bodies {
        let text = format!("{{\"jsonrpc\":\"2.0\",\"id\":{body},\"method\":\"no_such\"}}");
        let request = deserialize_json(text.as_bytes(), MAX_RPC_DEPTH)
            .unwrap_or_else(|error| panic!("{body} parses: {error:?}"));
        let bits = match request.get("id") {
            Osd::Real(value) => format!("{:016x}", f64::to_bits(*value)),
            other => panic!("{body} is not read as a real: {other:?}"),
        };
        let row = reals
            .iter()
            .find(|row| row["bits"].as_str() == Some(bits.as_str()))
            .unwrap_or_else(|| panic!("{body} is not among the recorded reals"));
        let expected = recorded(row, "as_string", &format!("{body}: "));

        let reply = handle_post_root(
            "application/json-rpc",
            text.as_bytes(),
            local(),
            false,
            &registry,
        );
        assert_eq!(reply.status, 200, "{body} is answered 200");
        let sent = String::from_utf8_lossy(&reply.body);
        assert!(
            sent.starts_with(&format!("{{\"id\":\"{expected}\"")),
            "{body}: the reply's id is not the recorded AsString: {sent}"
        );
        assert!(
            sent.ends_with("\"message\":\"No handler defined for no_such\"}}"),
            "{body}: the rest of the envelope is the pin's: {sent}"
        );
    }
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
