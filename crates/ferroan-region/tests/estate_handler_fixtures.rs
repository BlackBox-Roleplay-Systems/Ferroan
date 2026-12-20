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
//!
//! The same command records `teleport-flags.json`, the pin's compiled
//! `Constants.TeleportFlags` read by reflection: the two home methods end at
//! a pre-start whose flag byte the estate handler passes as the literal 16,
//! and the last test below binds Ferroan's constant for it to that measured
//! value rather than to the constant's own declaration.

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

/// The pre-start's flag constant is the pin's measured `ViaLocation`.
///
/// `crates/ferroan-region/src/estate.rs` 792 hands `VIA_LOCATION` to the
/// seat as the pre-start: the byte the pin's two home methods put on the wire
/// as the literal 16 (`EstateRequestHandler.cs` 162 and 196 at Pin10
/// `7dbaf74dd6`), which `LLClientView.SendTeleportStart` (2299-2307) assigns
/// to `Info.TeleportFlags` unchanged. The circuit carries whatever the caller
/// passed
/// (`a_pre_start_command_sends_the_callers_start_packet_verbatim`), so the
/// one link no test measured was the constant's own number: every test in
/// `ferroan-client` compares the wire byte against `VIA_LOCATION` itself, and
/// a constant drifting away from the pin - towards some other enum's
/// `ViaLocation`, say - would leave all of them green while changing the
/// packet. The fixture records the pin's compiled enum by reflection, and
/// this binds the constants to that measurement.
#[test]
fn the_pre_start_flag_constant_is_the_pins_measured_via_location() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/estate-handler/teleport-flags.json");
    let value: Value = serde_json::from_str(
        &fs::read_to_string(path).expect("the teleport flags fixture is readable"),
    )
    .expect("the teleport flags fixture is JSON");
    assert!(
        value["revision"].as_str().is_some_and(|r| r.len() == 40),
        "the fixture carries the pin it was measured at"
    );
    // `Type.FullName` keeps the nesting separator .NET uses for a nested
    // type, so the member is `Constants+TeleportFlags` inside
    // `OpenSim.Framework`.
    assert_eq!(
        value["enum"].as_str(),
        Some("OpenSim.Framework.Constants+TeleportFlags"),
        "the fixture measures the enum the pin's teleport flags come from"
    );
    assert_eq!(
        value["underlying_type"].as_str(),
        Some("System.UInt32"),
        "the pin's enum is unsigned, as the packet field it feeds is"
    );
    let members = value["members"].as_array().expect("the members array");
    // The count guard, so an emptied or truncated array cannot read as
    // all-green over zero rows: the pin's enum holds twenty-two members at
    // this revision.
    assert!(
        members.len() >= 22,
        "only {} members recorded",
        members.len()
    );
    let measured = |name: &str| -> u64 {
        let member = members
            .iter()
            .find(|recorded| recorded["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the pin's enum has no {name}"));
        member["value"]
            .as_u64()
            .unwrap_or_else(|| panic!("{name} records no number"))
    };
    // The literal the pin's two call sites pass, crossed against the measured
    // member. The enum and the call site are two readings of one byte, so a
    // pin that moved either fails here instead of passing silently.
    assert_eq!(
        measured("ViaLocation"),
        16,
        "the pin's ViaLocation is no longer the 16 the estate handler passes"
    );
    assert_eq!(
        u64::from(ferroan_client::VIA_LOCATION),
        measured("ViaLocation"),
        "the estate pre-start's constant is not the pin's ViaLocation"
    );
    assert_eq!(
        u64::from(ferroan_client::IS_FLYING),
        measured("IsFlying"),
        "the flying bit the frame adds is not the pin's IsFlying"
    );
}
