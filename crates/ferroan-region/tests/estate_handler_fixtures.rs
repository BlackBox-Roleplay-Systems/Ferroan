// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The estate handler's answers against the pin's own, recorded by
//! `tools/http-oracle`'s estate cases (`cargo xtask http estate-generate`)
//! from the pin's real `EstateSimpleRequestHandler` at the pinned revision
//! (Q663), over the empty scene list the module starts with.
//!
//! Every POST row compares the whole decision: Ferroan's [`parse_call`] and
//! [`decide`] — the second over `None`, the empty scene list the pin's loops
//! run zero times over — must answer the pin's exact reply bytes, its 200 and
//! its closed connection. The estate id comparisons (the `(uint)` cast of
//! `update_covenant` and `update_estate` against the long promotion of the
//! other three) are not observable through an empty scene list and are not
//! here; the crate's decision unit tests carry them from the source, and
//! `docs/found/Q663.md` records the gap. The non-POST row records the pin's
//! 404; the route-level answers are the crate's transport tests.

use std::fs;
use std::path::PathBuf;

use ferroan_region::estate::decide;
use ferroan_region::estate::parse_call;
use ferroan_region::estate::response_bytes;
use serde_json::Value;

fn cases() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/estate-handler/cases.json");
    serde_json::from_str(&fs::read_to_string(path).expect("the estate fixture is readable"))
        .expect("the estate fixture is JSON")
}

/// Every recorded request answers the pin's bytes, under the pin's status and
/// closed connection.
#[test]
fn every_recorded_request_answers_the_pins_bytes() {
    let value = cases();
    assert!(
        value["revision"].as_str().is_some_and(|r| r.len() == 40),
        "the fixture carries the pin it was measured at"
    );
    let rows = value["cases"].as_array().expect("the cases array");
    let mut compared = 0_usize;
    for case in rows {
        let name = case["name"]
            .as_str()
            .unwrap_or_else(|| panic!("a case without a name"));
        let method = case["method"].as_str().expect("a case without a method");
        let keep_alive = case["keep_alive"].as_bool().expect("keep_alive");
        // The pin sets `KeepAlive = false` at line 59 on every answer, the
        // 404 included.
        assert!(!keep_alive, "{name}: the pin closes the connection");
        if method != "POST" {
            assert_eq!(case["status"].as_i64(), Some(404), "{name}");
            assert_eq!(
                case["reply"].as_str(),
                Some(""),
                "{name}: the 404 carries no body"
            );
            continue;
        }
        assert_eq!(case["status"].as_i64(), Some(200), "{name}");
        let body = case["body"].as_str().expect("a case without a body");
        let token = case["token"].as_str().expect("a case without a token");
        let reply = case["reply"].as_str().expect("a case without a reply");
        // The fixture's body is the decoded text the pin's parse saw; the two
        // raw-byte rows also carry their wire bytes in `body_hex`, which the
        // crate's transport test feeds over the real handler. The pin's
        // StreamReader drops one leading byte-order mark while decoding, so
        // the handler's parse never sees it; `handle` does the same strip
        // before `parse_call`, and the decision runs here on what the
        // handler's parse would have received.
        let body = body.strip_prefix('\u{feff}').unwrap_or(body);
        // The pin's scene list is empty here, so the decision runs over the
        // same empty list: a parsed method answers True over loops that run
        // zero times, and a refusal answers the False document.
        let call = parse_call(body, Some(token));
        let outcome = decide(&call, None);
        assert_eq!(
            response_bytes(&outcome),
            reply.as_bytes(),
            "{name}: the reply bytes differ from the pin's"
        );
        compared += 1;
    }
    // The fixture's own shape: the count guard, so a renamed or emptied array
    // cannot read as all-green over zero rows.
    assert!(compared >= 40, "only {compared} POST cases compared");
}

/// The two documents the fixture's replies are drawn from: every recorded
/// reply is one of them, which is what makes the comparison above a comparison
/// of the decision and not of two serializers.
#[test]
fn every_reply_is_one_of_the_pins_two_documents() {
    let value = cases();
    for case in value["cases"].as_array().expect("the cases array") {
        let reply = case["reply"].as_str().expect("a case without a reply");
        if reply.is_empty() {
            continue;
        }
        assert!(
            reply.starts_with("<?xml version=\"1.0\"?>")
                && (reply.ends_with("<RESULT>True</RESULT>\n</ServerResponse>")
                    || reply.ends_with("<RESULT>False</RESULT>\n</ServerResponse>")),
            "case {:?} answered a document neither side knows: {reply:?}",
            case["name"].as_str().expect("name")
        );
    }
}
