// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q753's closing evidence and Q754's invitation: this row's three
//! event-queue elements and its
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
//! The three elements are built here with the fixture's own ids and group name
//! rather than driven through [`GroupChat`], because the recorded bytes carry
//! the rig's constants and the region's groups seed carries its own. The path
//! that queues them — `OnInstantMessage`'s start arm at 659-682, the gate, the
//! two dictionaries and the bound stops — is witnessed in
//! `crates/ferroan-region/src/group_chat/tests.rs`, which drives
//! `on_instant_message` over the seeded connector and compares the bytes the
//! agent's queue stores against this same fixture, with the rig's constants
//! replaced by the seed's. The invitation's row is the one that drives
//! `ProcessMessageFromGroupSession` at 550 rather than the start arm, and the
//! line it was given is recorded beside its bytes so the builder here is driven
//! with what the pin was given.

use std::path::PathBuf;

use base64::Engine;
use ferroan_client::GroupChatPacket;
use ferroan_config::Config;
use ferroan_llsd::{to_xml_builder, to_xml_inner_string};
use ferroan_protocol::msgs::ImprovedInstantMessage;
use ferroan_protocol::{Reader, build_packet, parse_packet};
use ferroan_region::group_chat::{
    Gate, MESSAGING_MODULE, Stamp, agent_list_updates, invitation, start_reply,
};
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

/// `ChatterBoxInvitation` (`EventQueueGetHandlers.cs` 214-230), the element
/// 619-635 enqueues to the member the fan-out reached at 579 who has not opened
/// the session — for that member the invitation is the line's only carrier, and
/// 623's `msg.message` rides it at 192.
///
/// This one needs no substitution, unlike the list above: the key the two writers
/// part on (47-48) is an empty map and the invitation has none, so Ferroan's
/// document is the pin's byte for byte. The three shapes it carries that neither
/// of the other two do are the nil uuid at 184, the two `<integer />` at 186 and
/// 206, and the `uint` at 195 written as four big-endian bytes inside
/// `<binary>` — `SZYC0g==` is 1234567890, the rig's own `LineTimestamp`.
#[test]
fn the_invitation_is_the_bytes_the_pin_enqueued() {
    let fixture = fixture();
    let row = case(
        &fixture,
        "first line to a member who has not opened the session",
    );
    let queued = row["queued"].as_array().expect("the case queued elements");
    assert_eq!(
        queued.len(),
        2,
        "619-635 and 637-639 queue two elements, and the pin queued {queued:?}"
    );
    // The order the row records, and the reason it is recorded: the invitation
    // carrying the text first, then the member list saying who is now in the
    // session. Both name the recipient — 229 enqueues to `toAgent` and 639 reads
    // `msg.toAgentID`, the one id 582 passed.
    assert_eq!(queued[0]["message"].as_str(), Some("ChatterBoxInvitation"));
    assert_eq!(
        queued[1]["message"].as_str(),
        Some("ChatterBoxSessionAgentListUpdates")
    );
    assert_eq!(
        queued[0]["to_agent"].as_str(),
        Some(row["to_agent"].as_str().expect("the recipient")),
        "229 enqueued to anyone but the member 624 named"
    );

    let group = Uuid::parse_str(row["group"].as_str().expect("the group")).expect("the group id");
    let name = row["group_name"].as_str().expect("the group name");
    let line = &row["line"];
    let packet = line_packet(line);
    let stamp = Stamp {
        parent_estate_id: line["parent_estate_id"].as_u64().expect("the estate") as u32,
        timestamp: line["timestamp"].as_u64().expect("the timestamp") as u32,
    };

    let recorded = decoded(element(&row["queued"], "ChatterBoxInvitation"));
    let encoded = to_xml_builder(&invitation(&packet, &stamp, group, name));
    let actual = &encoded[6..encoded.len() - 7];
    assert_eq!(
        String::from_utf8(actual.to_vec()).expect("the builder writes UTF-8"),
        recorded,
        "214-230 through InstantMessageBody (174-212) wrote something else"
    );
}

/// One recorded line, rebuilt as the packet 619-635 reads. Every value comes out
/// of the fixture's own `line` snapshot, which the rig took from the
/// `GridInstantMessage` before it handed it to `ProcessMessageFromGroupSession`,
/// so the builder is driven with what the pin was given and not with constants
/// this file chose.
fn line_packet(line: &Value) -> GroupChatPacket {
    let axes = line["position"].as_array().expect("the position");
    let mut position = [0f32; 3];
    for (slot, axis) in position.iter_mut().zip(axes) {
        *slot = axis.as_f64().expect("the axis is a number") as f32;
    }
    GroupChatPacket {
        dialog: line["dialog"].as_u64().expect("the dialog") as u8,
        from_agent: uuid(line, "from_agent"),
        to_agent: uuid(line, "to_agent"),
        session: uuid(line, "im_session_id"),
        from_agent_name: line["from_agent_name"]
            .as_str()
            .expect("the sender's name")
            .to_owned(),
        from_group: line["from_group"].as_bool().expect("from_group is a bool"),
        message: line["message"].as_str().expect("the message").to_owned(),
        offline: line["offline"].as_u64().expect("the offline byte") as u8,
        position,
        bucket: base64::engine::general_purpose::STANDARD
            .decode(line["binary_bucket_base64"].as_str().expect("the bucket"))
            .expect("the recorded bucket decodes"),
    }
}

fn uuid(row: &Value, field: &str) -> Uuid {
    Uuid::parse_str(
        row[field]
            .as_str()
            .unwrap_or_else(|| panic!("the row carries {field}")),
    )
    .unwrap_or_else(|error| panic!("{field} is a uuid: {error}"))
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

/// Every `<real>` body in a builder output, in the order the writer put them.
///
/// The invitation carries nothing else as a real — `type`, `source`,
/// `timestamp`, `offline`, `parent_estate_id`, `ttl` and `god_level` are
/// integers and `check_estate`, `limited_to_estate` and `from_group` are
/// booleans — so the three this returns are the position and an assertion on
/// them cannot be satisfied by some other element of the same document.
fn real_texts(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("<real>") {
        let after = &rest[open + "<real>".len()..];
        let close = after
            .find("</real>")
            .unwrap_or_else(|| panic!("no closing real in {text}"));
        out.push(&after[..close]);
        rest = &after[close..];
    }
    out
}

/// A non-finite position component, from the packet's bytes to the builder's
/// output.
///
/// Five documents said this shape could not arrive off the wire, and each
/// justified it with the LLSD document readers: `crates/ferroan-llsd/src/dotnet.rs`
/// 60-72 and `crates/ferroan-llsd/src/xml_llsd.rs` 915 read `∞` and `nan` as a
/// real and fall back to `0.0`. Those are the channel a region-info LLSD POST or
/// an inventory arrives on, and the invitation's position never goes through one.
/// It is `MessageBlock.Position`, an `LLVector3` — `ImprovedInstantMessage` at
/// `crates/ferroan-protocol/message_template.msg` 5648, its `MessageBlock` at
/// 5655 and the field at 5660 — and an `LLVector3` is read by `Reader::vec3`
/// (`crates/ferroan-protocol/src/lib.rs` 268-273) as three `f32::from_le_bytes`
/// calls (`Reader::f32`, 253-255), which refuses no bit pattern.
/// `crates/ferroan-client/src/circuit.rs` decodes the packet in its
/// `ImprovedInstantMessage` arm and its `SceneCall::GroupChat` fill then writes
/// `position: block.position.to_array()` from the block, and the pin's own
/// handler does the same pass-through at `LLClientView.cs` 9144 without
/// validating, so a viewer's twelve bytes are the position this tree builds the
/// invitation from. The correction is recorded in `docs/found/Q754.md`.
///
/// Half one below is the reader's contract and not the pair's: the twelve bytes
/// are written out here by hand, so nothing in this tree produced them and
/// Ferroan's own encoder is out of the loop. That is deliberate, because
/// AGENTS.md §6 refuses a round trip through one encoder and decoder as proof of
/// a format, and the claim at issue is about what the reader refuses rather than
/// about what the two agree on. Half two walks the whole path a hostile packet
/// takes, through `build_packet` and `parse_packet`; `parse_packet` zero-decodes
/// before `decode`, so the bytes `Reader::vec3` sees in half one are the bytes
/// half two's reader sees too.
///
/// What each side answers is measured and not guessed. The pin's
/// `LLSDxmlEncode2.AddElem(string, Vector3, osUTF8)` over
/// `OpenMetaverse.StructuredData 1.2.0.0` writes `<real>Infinity</real>`,
/// `<real>-Infinity</real>` and `<real>NaN</real>`, the same three under `de-DE`
/// and `en-US`, and that measurement is recorded with eighteen finite components
/// beside it in `crates/ferroan-region/entries/group-chat-fanout-q754.md`. This
/// tree answers the builder's infinity for the two infinities —
/// `push_ascii_low` (`crates/ferroan-llsd/src/number.rs` 175-181) keeps the low
/// 8 bits of U+221E, so 0x1E, and keeps the `-` of `-∞` — and `NaN` for the NaN.
/// So the NaN agrees and the two infinities diverge, and the assertion below
/// holds the divergence rather than the reachability claim: answering the pin
/// here would change what every builder-form element writes for an infinite
/// real, which AGENTS.md §1 leaves to a separate documented decision, and it
/// belongs to the item carrying the exponent case too.
#[test]
fn a_nonfinite_position_component_arrives_off_the_wire() {
    // Half one: the reader, over bytes written out here and not by an encoder.
    let payload = [
        0x00, 0x00, 0x80, 0x7f, // +Infinity
        0x00, 0x00, 0x80, 0xff, // -Infinity
        0x00, 0x00, 0xc0, 0x7f, // a quiet NaN
    ];
    let read = Reader::new(&payload)
        .vec3()
        .expect("the LLVector3 reader takes the three components");
    assert!(
        read.x.is_infinite() && read.x.is_sign_positive(),
        "+Infinity's bits came back as {}",
        read.x
    );
    assert!(
        read.y.is_infinite() && read.y.is_sign_negative(),
        "-Infinity's bits came back as {}",
        read.y
    );
    assert!(
        read.z.is_nan(),
        "the NaN bits came back as {}, not a NaN",
        read.z
    );

    // Half two: the whole path, from a datagram to the builder's byte.
    let group = Uuid::parse_str("75300001-0000-4000-8000-000000000003").expect("the group");
    let mut message = ImprovedInstantMessage::default();
    message.message_block.dialog = 2;
    message.message_block.to_agent_id = group;
    message.message_block.id = group;
    message.message_block.from_group = true;
    message.message_block.message = b"hold the line".to_vec();
    message.message_block.position.x = f32::INFINITY;
    message.message_block.position.y = f32::NEG_INFINITY;
    message.message_block.position.z = f32::NAN;

    let mut wire = Vec::new();
    build_packet(&message, 7, true, false, &[], &mut wire).expect("the datagram builds");
    let parsed = parse_packet(&wire).expect("the datagram parses");
    let back = parsed
        .decode::<ImprovedInstantMessage>()
        .expect("the block decodes");
    assert!(
        back.message_block.position.x.is_infinite()
            && back.message_block.position.y.is_infinite()
            && back.message_block.position.z.is_nan(),
        "the three components did not survive the wire: {:?}",
        back.message_block.position
    );

    // The packet the fan-out carries, field for field as `circuit.rs`
    // 5324-5337 builds it from the same block.
    let packet = GroupChatPacket {
        dialog: back.message_block.dialog,
        from_agent: Uuid::nil(),
        to_agent: back.message_block.to_agent_id,
        session: back.message_block.id,
        from_agent_name: ferroan_protocol::field_to_string(&back.message_block.from_agent_name),
        from_group: back.message_block.from_group,
        message: String::from_utf8_lossy(&back.message_block.message).into_owned(),
        offline: u8::from(back.message_block.offline != 0),
        position: back.message_block.position.to_array(),
        bucket: back.message_block.binary_bucket.clone(),
    };
    let stamp = Stamp {
        parent_estate_id: 0,
        timestamp: 1_700_000_000,
    };
    let built = to_xml_builder(&invitation(&packet, &stamp, group, "the group"));
    let text = String::from_utf8(built).expect("the builder writes UTF-8");
    assert_eq!(
        real_texts(&text),
        ["\u{1e}", "-\u{1e}", "NaN"],
        "the pin wrote `Infinity`, `-Infinity` and `NaN` for these three components \
         and this builder answered something else"
    );
}
