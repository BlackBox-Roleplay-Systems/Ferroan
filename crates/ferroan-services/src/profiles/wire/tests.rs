// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The wire layer against the capture: the envelope steps of
//! `fixtures/profiles/service.json` and the member forms of
//! `fixtures/profiles/members.json`, both recorded by the pinned connector and
//! `OSD.SerializeMembers` on a real `BaseHttpServer`. The expectations are the
//! recorded output of `tools/profiles-oracle` at OpenSim-NGC/OpenSim-Tranquillity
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
