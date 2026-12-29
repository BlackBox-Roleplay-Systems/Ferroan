// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Xfer download recording replayed (Q735, P5.18j).
//!
//! `fixtures/xfer/observations.json` is recorded from the pinned
//! `XferModule` on the pin's own client stack by `tools/xfer-oracle`; that
//! tool's header says what runs where and why the datagrams are read out of
//! `LLUDPClient`'s outboxes. This test puts the same inputs through
//! `ferroan_scene::xfer` and compares what the recording holds, per step:
//!
//! * every datagram, field by field — the slot and category, the flag,
//!   sequence, extra and message bytes of the pin's hand-built header, the
//!   xfer id, the packet number with its high bit, the declared length, the
//!   first packet's total — and then the whole datagram as hex against what
//!   `send_xfer_packet` plus `build_packet` frame, so a byte anywhere that
//!   moved fails the case;
//! * the module's state after every step: the files by name with their
//!   references and data lengths, and the transfers by id with the whole
//!   walk state (`last_ack`, `last_sent`, `retries`, `last_packet`,
//!   `last_bytes`, `burst`), so a port that sent the same packets but kept
//!   different counters fails;
//! * the `AddNewFile` return the recording carries.
//!
//! The recording's clock is the pin's wall clock plus an `ahead_ms` the
//! cases choose; the replay makes the arithmetic explicit from `T0`: every
//! step's reading is `T0`, a tick's is `T0 + ahead_ms * tick_index` and an
//! expire's is `T0 + ahead_ms`. What that stands in for is the pin's own
//! re-basing — `SendBurst` sets the deadline to its reading plus a second's
//! slack (XferModule.cs 403) — and with the twenty-second aheadings the
//! cases use, the timeout fires on every tick either way, so the recorded
//! chunks and counters are the same facts. The pin's `(int)` casts of the
//! millisecond clock (70, 118, 159, 403 and 450; `docs/found/Q735.md`
//! records the first of these) have no counterpart here: the replay's clock
//! is `i64` throughout and the fixture never approaches the wrap.
//!
//! What the recording cannot compare, and why, is in that found entry: the
//! event wiring and the `JobEngine` queueing layer the oracle bypasses, and
//! the deadline itself, which no step reads back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_protocol::build_packet;
use ferroan_scene::xfer::{
    AckOutcome, RequestOutcome, THROTTLE_TASK, XferChunk, XferModule, send_xfer_packet,
};
use serde_json::Value;
use uuid::Uuid;

const FIXTURE: &str = include_str!("../../../fixtures/xfer/observations.json");

/// The replay's clock base. `T0` is what every non-tick step reads and what
/// `initialise` was given, standing in for the pin's `Initialise(null)`
/// reading at world build time.
const T0: i64 = 1_000_000;

/// The number of cases the recording holds. A truncated document fails here
/// instead of replaying nothing.
const CASE_COUNT: usize = 17;

#[test]
fn the_xfer_download_replays_datagram_for_datagram_and_state_for_state() {
    let doc: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");

    // The document is the oracle's own: its tool, its sources and the pin
    // the revision ties it to.
    assert_eq!(doc["tool"].as_str(), Some("tools/xfer-oracle"));
    assert!(doc["sources"].as_array().is_some_and(|s| !s.is_empty()));
    let revision = doc["revision"].as_str().expect("the revision");
    assert_eq!(revision.len(), 40, "the revision is a full sha");
    assert!(
        revision.chars().all(|c| c.is_ascii_hexdigit()),
        "the revision is hex"
    );
    let agent = Uuid::parse_str(doc["agent"].as_str().expect("the agent"))
        .expect("the recording's agent parses");
    assert!(Uuid::parse_str(doc["session"].as_str().expect("the session")).is_ok());

    let cases = doc["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), CASE_COUNT, "every recorded case replays");

    for case in cases {
        let name = case["name"].as_str().expect("the case name");
        let mut module = XferModule::new();
        module.initialise(T0);

        // The readings the case set on the real client, as the module read
        // them: the effective task drip and the effective ping. The ping the
        // recording carries is `PingTimeMS`' clamp of `m_pingMS`
        // (LLUDPClient.cs 173-183); the replay passes the clamped reading
        // and checks the clamp here, so a case whose two fields disagree
        // fails before any packet does.
        let drip = case["drip"].as_i64().expect("the case drip");
        let ping_set = case["ping_set"].as_i64().expect("the case ping_set");
        let ping = case["ping"].as_i64().expect("the case ping");
        assert_eq!(
            ping,
            ping_set.clamp(10, 2000),
            "{name}: the recorded ping is not the clamp of the set ping"
        );

        let steps = case["steps"].as_array().expect("the steps");
        assert!(!steps.is_empty(), "{name}: the case has steps");
        let mut tick_index: i64 = 0;
        for (index, step) in steps.iter().enumerate() {
            let op = step["op"].as_str().expect("the step op");
            let where_ = format!("{name} step {index} ({op})");
            let chunks: Vec<XferChunk> = match op {
                "add" => {
                    let file = step["file"].as_str().expect("the file");
                    let bytes = step["bytes"].as_u64().expect("the bytes") as usize;
                    let pattern = step["pattern"].as_str().expect("the pattern");
                    let modulus: usize = pattern
                        .strip_prefix("mod")
                        .expect("the mod pattern")
                        .parse()
                        .expect("the modulus");
                    let data = (0..bytes).map(|i| (i % modulus) as u8).collect::<Vec<u8>>();
                    let returned = module.add_new_file(file, data, T0);
                    assert_eq!(
                        returned,
                        step["returned"].as_bool().expect("the returned"),
                        "{where_}: AddNewFile returned"
                    );
                    vec![]
                }
                "request" => {
                    let id = step["id"].as_u64().expect("the id");
                    let file = step["file"].as_str().expect("the file");
                    match module.request_xfer(agent, id, file, drip, ping, T0) {
                        RequestOutcome::Started { chunks } => chunks,
                        // The recording's sent and state say what the pin
                        // did: a repeat id finds the transfer already there
                        // (264-266) and a name nothing holds warns (284-287);
                        // both send nothing, and the comparisons below hold
                        // the port to exactly that — a port that started where
                        // the pin did not would leave an extra transfer here.
                        RequestOutcome::AlreadyTransferring | RequestOutcome::NotFound { .. } => {
                            vec![]
                        }
                        RequestOutcome::RefusedTransfers => {
                            panic!("{where_}: the bound refused a transfer the recording started")
                        }
                        RequestOutcome::RefusedTransferBytes => {
                            panic!(
                                "{where_}: the byte bound refused a transfer the recording started"
                            )
                        }
                    }
                }
                "confirm" => {
                    let id = step["id"].as_u64().expect("the id");
                    let packet = step["packet"].as_u64().expect("the packet") as u32;
                    match module.ack_packet(id, packet, T0) {
                        AckOutcome::Sent { chunks } => chunks,
                        // Unknown and Complete both send nothing; the state
                        // below says which of the two happened.
                        AckOutcome::Unknown | AckOutcome::Complete => vec![],
                    }
                }
                "abort" => {
                    let id = step["id"].as_u64().expect("the id");
                    assert!(
                        module.abort_xfer(id),
                        "{where_}: the transfer the recording aborted was not live"
                    );
                    vec![]
                }
                "tick" => {
                    tick_index += 1;
                    let ahead = step["ahead_ms"].as_i64().expect("the ahead_ms");
                    let (chunks, dropped) = module.transfers_time_tick(T0 + ahead * tick_index);
                    for id in dropped {
                        assert!(
                            !module.is_transferring(id),
                            "{where_}: a dropped transfer is still live"
                        );
                    }
                    chunks
                }
                "expire" => {
                    let ahead = step["ahead_ms"].as_i64().expect("the ahead_ms");
                    for removed in module.expire_files(T0 + ahead) {
                        assert_eq!(
                            module.refs_of(&removed),
                            None,
                            "{where_}: an expired file is still registered"
                        );
                    }
                    vec![]
                }
                other => panic!("{where_}: unknown op {other}"),
            };
            compare_sent(&step["sent"], &chunks, &where_);
            compare_state(&step["state"], &module, &where_);
        }
    }
}

/// One step's datagrams against the chunks the module produced, in order.
fn compare_sent(sent: &Value, chunks: &[XferChunk], where_: &str) {
    let records = sent.as_array().expect("the sent array");
    assert_eq!(
        records.len(),
        chunks.len(),
        "{where_}: the recording holds {} datagrams, the port produced {}",
        records.len(),
        chunks.len()
    );
    for (record, chunk) in records.iter().zip(chunks) {
        let what = format!("{where_}, xfer {} packet {}", chunk.xfer_id, chunk.packet);
        assert_eq!(
            record["slot"].as_u64(),
            Some(THROTTLE_TASK as u64),
            "{what}: the datagram did not go out on the task slot"
        );
        assert_eq!(
            record["category"], record["slot"],
            "{what}: the outbox slot and the category disagree"
        );
        // The pin's hand-built header (LLClientView.cs 2991-2996): flag 0,
        // sequence 0, extra 0, message 18. The circuit stamps a real sequence
        // at send time; the recording is of the module's own bytes, and so is
        // the replay's framing here.
        assert_eq!(record["flags"].as_u64(), Some(0), "{what}: the flags moved");
        assert_eq!(
            record["sequence"].as_u64(),
            Some(0),
            "{what}: the sequence moved"
        );
        assert_eq!(record["extra"].as_u64(), Some(0), "{what}: the extra moved");
        assert_eq!(
            record["message"].as_u64(),
            Some(18),
            "{what}: the message id moved"
        );
        assert_eq!(
            record["xfer_id"].as_u64(),
            Some(chunk.xfer_id),
            "{what}: the xfer id moved"
        );
        assert_eq!(
            record["packet"].as_u64(),
            Some(u64::from(chunk.packet)),
            "{what}: the packet number moved"
        );
        assert_eq!(
            record["varlen"].as_u64(),
            Some(chunk.payload().len() as u64),
            "{what}: the declared length moved"
        );
        if chunk.offset == 0 {
            assert_eq!(
                record["total_len"].as_i64(),
                Some(i64::from(chunk.total_len)),
                "{what}: the first packet's total moved"
            );
        } else {
            assert!(
                record["total_len"].is_null(),
                "{what}: a later packet carries a total"
            );
        }
        // The whole datagram, byte for byte: the header, the id, the packet
        // number, the length and the chunk as Ferroan frames them against
        // what the socket would have seen.
        let mut built = Vec::new();
        build_packet(&send_xfer_packet(chunk), 0, false, false, &[], &mut built).unwrap();
        assert_eq!(
            built,
            unhex(record["datagram"].as_str().expect("the datagram hex")),
            "{what}: the datagram differs"
        );
    }
}

/// The module's whole state against the recording's dump: the files by name
/// with their refs and lengths, the transfers by id with their walk state.
fn compare_state(state: &Value, module: &XferModule, where_: &str) {
    let files = state["files"].as_array().expect("the files array");
    let readout = module.files_readout();
    assert_eq!(
        files.len(),
        readout.len(),
        "{where_}: the recording holds {} files, the port holds {}",
        files.len(),
        readout.len()
    );
    for (record, file) in files.iter().zip(&readout) {
        assert_eq!(
            record["name"].as_str(),
            Some(file.name.as_str()),
            "{where_}: the file names differ"
        );
        assert_eq!(
            record["refs"].as_u64(),
            Some(u64::from(file.refs)),
            "{}: the references differ",
            where_
        );
        assert_eq!(
            record["data_len"].as_u64(),
            Some(file.data_len as u64),
            "{}: the data length differs",
            where_
        );
    }

    let transfers = state["transfers"].as_array().expect("the transfers array");
    assert_eq!(
        transfers.len(),
        module.transfer_count(),
        "{where_}: the recording holds {} transfers, the port holds {}",
        transfers.len(),
        module.transfer_count()
    );
    for record in transfers {
        let id = record["id"].as_u64().expect("the transfer id");
        let live = module
            .transfer_readout(id)
            .unwrap_or_else(|| panic!("{where_}: transfer {id} is not live in the port"));
        let what = format!("{where_}, transfer {id}");
        assert_eq!(
            record["file"].as_str(),
            Some(live.file_name.as_str()),
            "{what}: the file moved"
        );
        assert_eq!(
            record["deleted"].as_bool(),
            Some(live.is_deleted),
            "{what}: isDeleted moved"
        );
        assert_eq!(
            record["last_ack"].as_i64(),
            Some(live.last_ack_packet),
            "{what}: lastAckPacket moved"
        );
        assert_eq!(
            record["last_sent"].as_i64(),
            Some(live.last_sent_packet),
            "{what}: lastSentPacket moved"
        );
        assert_eq!(
            record["retries"].as_i64(),
            Some(live.retries),
            "{what}: retries moved"
        );
        assert_eq!(
            record["last_packet"].as_i64(),
            Some(live.last_packet),
            "{what}: LastPacket moved"
        );
        assert_eq!(
            record["last_bytes"].as_i64(),
            Some(live.last_bytes),
            "{what}: lastBytes moved"
        );
        assert_eq!(
            record["burst"].as_i64(),
            Some(live.burst_size),
            "{what}: burstSize moved"
        );
    }
}

fn unhex(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(bytes.len().is_multiple_of(2), "the hex has a half byte");
    (0..bytes.len() / 2)
        .map(|i| {
            let hi = (bytes[2 * i] as char).to_digit(16);
            let lo = (bytes[2 * i + 1] as char).to_digit(16);
            let (Some(hi), Some(lo)) = (hi, lo) else {
                panic!("the hex holds a non-digit");
            };
            (hi * 16 + lo) as u8
        })
        .collect()
}
