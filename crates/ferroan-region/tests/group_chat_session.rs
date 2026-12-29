// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q753's closing evidence: this row's two event-queue elements and its
//! `[Groups]` gate, against what `tools/group-chat-oracle` recorded from the
//! pin's own `GroupsMessagingModule` at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — bytes captured from the C#
//! module, not a round trip through Ferroan's own encoder and decoder
//! (AGENTS.md §6).
//!
//! Every line number below is in `Addons/OpenSim.Addons.Groups/GroupsMessagingModule.cs`
//! at that pin, except where it names `EventQueue/EventQueueGetHandlers.cs`,
//! which is the same partial class as `EventQueueGetModule.cs` and carries the
//! element builders. The fixture's own field guide is
//! `fixtures/group-chat/README.md` and the rig's notes are
//! `tools/group-chat-oracle/README.md`.
//!
//! The two elements are built here with the fixture's own ids and group name
//! rather than driven through [`GroupChat`], because the recorded bytes carry
//! the rig's constants and the region's groups seed carries its own. The path
//! that queues them — `OnInstantMessage`'s start arm at 659-682, the gate, the
//! two dictionaries and the bound stops — is witnessed in
//! `crates/ferroan-region/src/group_chat/tests.rs`, which drives
//! `on_instant_message` over the seeded connector and compares the bytes the
//! agent's queue stores against this same fixture, with the rig's constants
//! replaced by the seed's.

use std::path::PathBuf;

use base64::Engine;
use ferroan_config::Config;
use ferroan_llsd::{to_xml_builder, to_xml_inner_string};
use ferroan_region::group_chat::{Gate, MESSAGING_MODULE, agent_list_updates, start_reply};
use serde_json::Value;
use uuid::Uuid;

/// The pin the fixture records, and the one this row's citations are made at.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The one key on which the pin's builder family and [`ferroan_llsd`]'s writer
/// part. 253's `AddEmptyMap("updates", sb)` wrote the self-closing form, and
/// this writer holds no marker for which C# call produced an empty map, so it
/// writes the open form for every one. The substitution below is asserted to
/// match exactly once, so it cannot carry a second difference.
const PIN_EMPTY_MAP: &str = "<key>updates</key><map />";
const FERROAN_EMPTY_MAP: &str = "<key>updates</key><map></map>";

/// The `MessagingModule` value the `other messaging module` row set. The row
/// records only whether the section named this module, so the literal here is
/// the Flotsam module's own `Name` — the value `RegionServerDefaults.ini` 2733
/// comments — and not a transcription of the rig's.
const OTHER_MODULE: &str = "GroupsMessagingModule";

fn fixture() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/group-chat/session.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}. Run `cargo xtask group-chat generate`.",
            path.display()
        )
    });
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("the fixture parses: {error}"))
}

fn case<'a>(fixture: &'a Value, label: &str) -> &'a Value {
    fixture["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("the fixture's cases are an array"))
        .iter()
        .find(|row| row["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the fixture records no case {label:?}"))
}

/// One recorded element's bytes, as the text the pin wrote.
fn element<'a>(queued: &'a Value, message: &str) -> &'a Value {
    queued
        .as_array()
        .unwrap_or_else(|| panic!("the case's queued elements are an array"))
        .iter()
        .find(|row| row["message"].as_str() == Some(message))
        .unwrap_or_else(|| panic!("the pin queued no {message}"))
}

fn decoded(recorded: &Value) -> String {
    let text = recorded["bytes_base64"]
        .as_str()
        .unwrap_or_else(|| panic!("the row carries bytes_base64"));
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap_or_else(|error| panic!("the recorded bytes decode: {error}"));
    String::from_utf8(bytes).unwrap_or_else(|error| panic!("the recorded bytes are UTF-8: {error}"))
}

/// The `[Groups]` section one gate row ran, rebuilt from the shape it records.
fn section(row: &Value) -> String {
    if row["section"].as_bool() == Some(false) {
        return String::new();
    }
    let mut text = String::from("[Groups]\n");
    for (key, field) in [
        ("Enabled", "enabled"),
        ("MessagingEnabled", "messaging_enabled"),
        ("DebugMessagingEnabled", "debug_messaging_enabled"),
        ("MessagingDebugEnabled", "messaging_debug_enabled"),
    ] {
        if let Some(value) = row[field].as_bool() {
            text.push_str(&format!("{key} = {value}\n"));
        }
    }
    if let Some(named) = row["messaging_module"].as_bool() {
        let value = if named {
            MESSAGING_MODULE
        } else {
            OTHER_MODULE
        };
        text.push_str(&format!("MessagingModule = {value}\n"));
    }
    text
}

/// The fixture is the pin's record and not a later one: 749's `BuildEvent`
/// wrote the reply and 253-255's `LLSDxmlEncode2` calls wrote the list, and
/// the module's own `Name` (227) is the key the gate reads.
#[test]
fn the_fixture_is_the_pins_record() {
    let fixture = fixture();
    assert_eq!(fixture["pin"].as_str(), Some(PIN), "the fixture moved pins");
    assert_eq!(
        fixture["module_name"].as_str(),
        Some(MESSAGING_MODULE),
        "the module's own Name is not the key the gate reads"
    );
}

/// `ChatterBoxSessionStartReplyViaCaps` (729-750) builds an `OSDMap` and hands
/// it to `BuildEvent` (583-590), which serializes with
/// `OSDParser.SerializeLLSDInnerXmlString` at 589 and stores the document
/// without the `<llsd>` wrapper through `Enqueue(byte[], UUID)`
/// (`EventQueueGetModule.cs` 231-256). The recorded bytes are that document,
/// and Ferroan's is byte for byte the same: 739's `OSD.FromInteger(0)` is
/// `<integer>0</integer>` here and not the builder family's `<integer />`,
/// which is why the reply does not go through the queue's own encoder.
#[test]
fn the_start_reply_is_the_bytes_the_pin_enqueued() {
    let fixture = fixture();
    let start = case(&fixture, "start, member may chat");
    let queued = start["queued"]
        .as_array()
        .expect("the case queued elements");
    assert_eq!(
        queued.len(),
        2,
        "672 and 679 queue two elements, and the pin queued {queued:?}"
    );
    // 672's reply first, then 679's list, both to `remoteClient.AgentId`.
    assert_eq!(
        queued[0]["message"].as_str(),
        Some("ChatterBoxSessionStartReply")
    );
    assert_eq!(
        queued[1]["message"].as_str(),
        Some("ChatterBoxSessionAgentListUpdates")
    );

    let group = Uuid::parse_str(start["group"].as_str().expect("the group")).expect("the group id");
    let name = start["group_name"].as_str().expect("the group name");
    let recorded = decoded(element(&start["queued"], "ChatterBoxSessionStartReply"));
    let actual = to_xml_inner_string(&start_reply(group, name));
    assert_eq!(
        actual, recorded,
        "729-750 through BuildEvent (583-590) wrote something else"
    );
}

/// `ChatterBoxSessionAgentListUpdates` (232-257), built by the queue module's
/// own handler with the `LLSDxmlEncode2` Add* family and stored through
/// `EndEventToBytes` (68-73). Ferroan's document is the same apart from the one
/// key 253's `AddEmptyMap` wrote self-closed, and the count assertion is what
/// keeps that exception from carrying a second difference.
#[test]
fn the_agent_list_is_the_bytes_the_pin_enqueued() {
    let fixture = fixture();
    let start = case(&fixture, "start, member may chat");
    let group = Uuid::parse_str(start["group"].as_str().expect("the group")).expect("the group id");
    let agent =
        Uuid::parse_str(start["from_agent"].as_str().expect("the agent")).expect("the agent id");
    let recorded = decoded(element(
        &start["queued"],
        "ChatterBoxSessionAgentListUpdates",
    ));
    assert_eq!(
        recorded.matches(PIN_EMPTY_MAP).count(),
        1,
        "253 wrote the empty updates map once: {recorded}"
    );
    let expected = recorded.replace(PIN_EMPTY_MAP, FERROAN_EMPTY_MAP);

    let encoded = to_xml_builder(&agent_list_updates(group, &[(agent, true)]));
    // The wrapper the pin's `StartEvent` (48-56) does not write and this
    // encoder does; the queue strips it as it strips `to_xml`'s.
    let actual = &encoded[6..encoded.len() - 7];
    assert_eq!(
        String::from_utf8(actual.to_vec()).expect("the builder writes UTF-8"),
        expected,
        "232-257 wrote something else"
    );
}

/// `Initialise` (83-127) over the nine shapes the rig recorded. The gate reads
/// `Enabled` (93-98), `MessagingModule` (94, against the module's `Name` at
/// 227), `MessagingEnabled` (100-103, defaulting true) and the two debug keys
/// (122), where an outer `MessagingDebugEnabled` that is present wins whatever
/// the inner `DebugMessagingEnabled` says.
///
/// The rows' third recorded field, `online_only`, has no Ferroan counterpart in
/// this row: `m_messageOnlineAgentsOnly` is assigned true unconditionally at
/// 108, the `else` at 114-119 that would disable the module is dead at this
/// pin, and the presence cache at 112 and the online-only filter at 309-319
/// belong to P5.23g.
#[test]
fn the_gate_reads_the_nine_recorded_shapes() {
    let fixture = fixture();
    let rows = fixture["gate"]
        .as_array()
        .expect("the fixture's gate rows are an array");
    assert_eq!(rows.len(), 9, "the rig recorded nine shapes");
    let mut reached = 0;
    for row in rows {
        let label = row["label"].as_str().expect("the row is labelled");
        let text = section(row);
        let config = Config::parse(&text)
            .unwrap_or_else(|error| panic!("{label}: the section parses: {error}\n{text}"));
        let gate = Gate::from_config(&config)
            .unwrap_or_else(|error| panic!("{label}: the gate reads: {error}"));
        assert_eq!(
            gate.enabled(),
            row["module_enabled"].as_bool().expect("module_enabled"),
            "{label}: m_groupMessagingEnabled"
        );
        assert_eq!(
            gate.debug(),
            row["debug_enabled"].as_bool().expect("debug_enabled"),
            "{label}: m_debugEnabled"
        );
        // The three fields the pin leaves are all false on a shape that
        // returns early, and the module is on only where every one is.
        if row["module_enabled"].as_bool() == Some(false) {
            assert_eq!(
                row["online_only"].as_bool(),
                Some(false),
                "{label} returned early, so 108 never ran"
            );
        } else {
            reached += 1;
            assert_eq!(
                row["online_only"].as_bool(),
                Some(true),
                "{label} reached 108, which assigns true"
            );
        }
    }
    assert_eq!(reached, 4, "the rig recorded four shapes that reach 108");
}
