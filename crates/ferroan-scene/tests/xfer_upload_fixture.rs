// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Xfer upload recording replayed (Q736, P5.18q).
//!
//! `fixtures/xfer-upload/observations.json` is recorded from the pinned
//! `EstateTerrainXferHandler` on the pin's own client stack by
//! `tools/xfer-upload-oracle`; that tool's header says what runs where and why
//! the datagrams are read out of `LLUDPClient`'s outboxes. This test puts the
//! same inputs through `ferroan_scene::xfer_upload` and compares what the
//! recording holds, per step:
//!
//! * the branch the pin took — `asked`, `taken`, `reconfirmed`, `awaited`,
//!   `foreign`, `refused` or `gone` — so a port that confirmed a repeat it
//!   should have appended, or appended a packet that should have waited, fails
//!   here rather than in a byte count;
//! * every datagram the pin put on the wire, field by field — the slot and
//!   category, the flag, sequence, extra and message bytes, the xfer id and
//!   the packet number or abort reason — and then the whole datagram as hex
//!   against what Ferroan frames for the same message, so a byte anywhere that
//!   moved fails the case;
//! * the handler's whole state after every step: the number of the packet
//!   expected next, whether it is over, how many bytes it holds and the id it
//!   was started with, so a port that sent the same packets but kept different
//!   counters fails;
//! * the file `TerrainUploadDone` carried, name and bytes together, and the
//!   reason text `TerrainUploadFailed` carried, word for word;
//! * the inbound direction at the wire: the `SendXferPacket` datagram
//!   `fixtures/oracle/packet/SendXferPacket.bin`, which `cargo xtask oracle`
//!   wrote from the pinned OpenMetaverse, decodes through
//!   `ferroan_protocol`'s own reader into the three values this machine reads.
//!
//! The caller's place is modelled here, not in the module: the pin's region
//! holds one upload (`EstateManagementModule.TerrainUploader` 63) and
//! `AbortTerrainXferHandler` releases it on the upload's own id (1721-1730),
//! so a step after that release reaches nothing and the recording says `gone`.
//! The refusal text, the one-upload-at-a-time alert and the idle drop are
//! P5.18g's (Q738) and are not replayed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_protocol::msgs::{AbortXfer, ConfirmXferPacket, RequestXfer, SendXferPacket};
use ferroan_protocol::packet::{self, PacketFlags, build_raw};
use ferroan_protocol::{Msg, build_packet};
use ferroan_scene::xfer_upload::{
    Refusal, UploadedFile, XferIdSource, XferUpload, XferUploadReply,
};
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../fixtures/xfer-upload/observations.json");

/// The pin the recording was taken at (docs/REFERENCES.md, D157): the row's
/// cited revision. `EstateTerrainXferHandler.cs` is the same file at Pin9
/// `41f18f983b`, which [docs/found/Q736.md](../../../docs/found/Q736.md)
/// records with both digests.
const REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The number of cases the recording holds. A truncated document fails here
/// instead of replaying nothing.
const CASE_COUNT: usize = 19;

/// The throttle category the pin's three senders all pass
/// (`LLClientView.cs` 6056, 6065, 3058): `ThrottleOutPacketType.Asset`, which
/// is 6 (`Source/OpenSim.Framework/ThrottleOutPacketType.cs` 30-48). The
/// outbox slot the packet lands in is that same index.
const CATEGORY_ASSET: i64 = 6;

#[test]
fn the_xfer_upload_replays_branch_for_branch_datagram_for_datagram_and_state_for_state() {
    let document: Value = serde_json::from_str(FIXTURE).expect("the fixture parses");
    assert_eq!(
        document["tool"].as_str(),
        Some("tools/xfer-upload-oracle"),
        "the recording is the upload oracle's"
    );
    assert_eq!(document["revision"].as_str(), Some(REVISION));
    let cases = document["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), CASE_COUNT, "every case replayed");

    // The pin's process counter and Ferroan's agree on the seed. The recorded
    // id is the authority here, not the constant: `Util.cs` 159 seeds the
    // counter at 5000 and the recording's first ask carries what the pin
    // actually took, so a changed [`XferIdSource`] fails against the pin's own
    // bytes rather than against itself.
    let first_case = &cases[0];
    let first_steps = first_case["steps"]
        .as_array()
        .expect("the first case's steps");
    let first_step = first_steps.first().expect("the first step");
    assert_eq!(
        first_step["op"].as_str(),
        Some("ask"),
        "every case opens with the ask"
    );
    assert_eq!(
        first_step["id"].as_u64(),
        Some(XferIdSource::default().next_xfer_id()),
        "the seed the pin's counter starts at"
    );

    for case in cases {
        let name = case["name"].as_str().expect("a case name");
        let steps = case["steps"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: the case carries no steps"));
        assert!(!steps.is_empty(), "{name}: the case carries no steps");
        replay(name, steps);
    }
}

/// One case: the caller's place holding one upload, each step driving it and
/// comparing what the pin did.
fn replay(name: &str, steps: &[Value]) {
    let mut slot: Option<XferUpload> = None;
    for (index, step) in steps.iter().enumerate() {
        let where_ = format!(
            "{name} step {index} ({})",
            step["op"].as_str().unwrap_or("?")
        );
        match step["op"].as_str().expect("an op") {
            "ask" => {
                let mut upload = XferUpload::begin(
                    step["file"].as_str().expect("the file"),
                    step["max"].as_i64().expect("the maximum"),
                )
                .unwrap_or_else(|error| panic!("{where_}: begin refused {error:?}"));
                let id = step["id"].as_u64().expect("the id");
                let ask = upload.request_start_xfer(id);
                assert_eq!(upload.xfer_id(), id, "{where_}: the id it took");
                assert_eq!(upload.name(), step["file"].as_str().expect("the file"));
                compare_sent(&step["sent"], &[Wire::Request(&ask)], &where_);
                compare_state(&step["state"], Some(&upload), &where_);
                assert_eq!(
                    step["reply"].as_str(),
                    Some("asked"),
                    "{where_}: the ask is not a packet branch"
                );
                assert!(
                    step["completed"].is_null(),
                    "{where_}: an ask completes nothing"
                );
                slot = Some(upload);
            }
            "packet" => {
                let id = step["id"].as_u64().expect("the id");
                let number = step["number"].as_u64().expect("the number") as u32;
                let data = unhex(step["data"].as_str().expect("the data"));
                let recorded = step["reply"].as_str().expect("the reply");
                match slot.as_mut() {
                    // The abort released the upload, so the packet reached
                    // nothing: the handler is no longer subscribed
                    // (EstateManagementModule.cs 1808).
                    None => {
                        assert_eq!(recorded, "gone", "{where_}: {recorded}");
                        assert!(
                            step["sent"].as_array().expect("sent").is_empty(),
                            "{where_}: a released upload sends nothing"
                        );
                    }
                    Some(upload) => {
                        let reply = upload.xfer_receive(id, number, &data);
                        compare_state(&step["state"], Some(upload), &where_);
                        let mut wire = Vec::new();
                        if let Some(confirm) = reply.confirm() {
                            wire.push(Wire::Confirm(confirm));
                        }
                        if let XferUploadReply::Refused { abort, .. } = &reply {
                            wire.push(Wire::Abort(abort));
                        }
                        compare_sent(&step["sent"], &wire, &where_);
                        compare_branch(recorded, &reply, &where_);
                        compare_completion(&step["completed"], upload, &reply, &where_);
                        compare_failure(&step["failed"], &reply, &where_);
                    }
                }
            }
            "abort" => {
                let id = step["id"].as_u64().expect("the id");
                let ended = slot.as_ref().is_some_and(|upload| upload.ends_on_abort(id));
                if ended {
                    slot = None;
                }
                assert_eq!(
                    step["reply"].as_str(),
                    Some(if ended { "ended" } else { "left_running" }),
                    "{where_}: the guard at EstateManagementModule.cs 1725"
                );
                assert!(
                    step["sent"].as_array().expect("sent").is_empty(),
                    "{where_}: an abort puts nothing on the wire"
                );
                if !ended {
                    compare_state(&step["state"], slot.as_ref(), &where_);
                }
            }
            other => panic!("{where_}: unknown op {other}"),
        }
    }
}

/// One message the pin would have framed, named so a mismatch says which.
enum Wire<'a> {
    Request(&'a RequestXfer),
    Confirm(&'a ConfirmXferPacket),
    Abort(&'a AbortXfer),
}

impl Wire<'_> {
    /// The message number and body, encoded the way `build_packet` does it.
    fn payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = ferroan_protocol::Writer::new();
        match self {
            Wire::Request(message) => {
                RequestXfer::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
            Wire::Confirm(message) => {
                ConfirmXferPacket::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
            Wire::Abort(message) => {
                AbortXfer::ID.encode(&mut out);
                message.encode_body(&mut w);
            }
        }
        out.extend_from_slice(&w.buf);
        out
    }

    /// The coding the pin's own sender asked for, which is not always the
    /// template's: `SendConfirmXfer` sets `Header.Zerocoded = true`
    /// (`LLClientView.cs` 6064) on a message the template marks Unencoded.
    /// [docs/found/Q736.md](../../../docs/found/Q736.md) records what the
    /// recording shows.
    fn zerocoded(&self) -> bool {
        match self {
            Wire::Request(_) => true,
            Wire::Confirm(_) => true,
            Wire::Abort(_) => false,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Wire::Request(_) => "RequestXfer",
            Wire::Confirm(_) => "ConfirmXferPacket",
            Wire::Abort(_) => "AbortXfer",
        }
    }

    fn id(&self) -> ferroan_protocol::MsgId {
        match self {
            Wire::Request(_) => ferroan_protocol::MsgId::Low(156),
            Wire::Confirm(_) => ferroan_protocol::MsgId::High(19),
            Wire::Abort(_) => ferroan_protocol::MsgId::Low(157),
        }
    }
}

/// Compare every datagram the recording holds with what Ferroan frames for the
/// same message: the header bytes, then the pin's own bytes decoded into the
/// message Ferroan's machine built, field by field, then the whole datagram
/// re-framed and compared as hex.
fn compare_sent(recorded: &Value, wire: &[Wire<'_>], where_: &str) {
    let sent = recorded
        .as_array()
        .unwrap_or_else(|| panic!("{where_}: sent is not an array"));
    assert_eq!(
        sent.len(),
        wire.len(),
        "{where_}: the pin sent {} datagram(s), Ferroan framed {}",
        sent.len(),
        wire.len()
    );
    for (record, message) in sent.iter().zip(wire) {
        let flags = record["flags"]
            .as_u64()
            .unwrap_or_else(|| panic!("{where_}: flags")) as u8;
        let sequence = record["sequence"]
            .as_u64()
            .unwrap_or_else(|| panic!("{where_}: seq")) as u32;
        let datagram = unhex(record["datagram"].as_str().expect("{where_}: datagram"));

        // The six header bytes, as the outbox held them. The sequence is 0
        // in every recorded datagram: `SendPacketFinal` (LLUDPServer.cs
        // 1119-1124) stamps it when the send loop transmits a queued
        // packet, after the drain the oracle reads.
        assert_eq!(datagram[0], flags, "{where_}: the flag byte");
        assert_eq!(
            u32::from_be_bytes([datagram[1], datagram[2], datagram[3], datagram[4]]),
            sequence,
            "{where_}: the sequence"
        );
        assert_eq!(
            datagram[5],
            record["extra"].as_u64().expect("{where_}: extra") as u8,
            "{where_}: the extra length"
        );
        assert_eq!(
            record["length"].as_u64(),
            Some(datagram.len() as u64),
            "{where_}: the recorded length"
        );
        assert_eq!(
            record["slot"].as_i64(),
            Some(CATEGORY_ASSET),
            "{where_}: the outbox slot is the pin's Asset category"
        );
        assert_eq!(
            record["category"].as_i64(),
            Some(CATEGORY_ASSET),
            "{where_}: the send category (LLClientView.cs 6056, 6065, 3058)"
        );

        // The pin's bytes, read back into the message Ferroan built. Every
        // field the pin wrote — the id, the confirmed packet number with its
        // high bit, the abort's reason, the asked name and the four fields
        // `SendXferRequest` leaves at their defaults — is compared whole, so
        // a field in the wrong place or a wrong default fails here.
        let parsed = packet::parse_packet(&datagram).unwrap_or_else(|error| {
            panic!("{where_}: the recorded datagram does not parse: {error}")
        });
        assert_eq!(parsed.id, message.id(), "{where_}: the message number");
        match message {
            Wire::Request(mine) => {
                let theirs: RequestXfer =
                    parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the ask the pin sent");
            }
            Wire::Confirm(mine) => {
                let theirs: ConfirmXferPacket =
                    parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the confirm the pin sent");
            }
            Wire::Abort(mine) => {
                let theirs: AbortXfer = parsed.decode().unwrap_or_else(|e| panic!("{where_}: {e}"));
                assert_eq!(theirs, **mine, "{where_}: the abort the pin sent");
            }
        }

        // The whole datagram, as Ferroan frames it.
        let mut framed = Vec::new();
        build_raw(
            &message.payload(),
            message.zerocoded(),
            sequence,
            flags & PacketFlags::RELIABLE != 0,
            false,
            &[],
            &mut framed,
        );
        assert_eq!(
            hex(&framed),
            record["datagram"].as_str().expect("{where_}: datagram"),
            "{where_}: {} does not frame the pin's datagram",
            message.name()
        );
    }
}

/// The branch the pin took, against the one Ferroan's machine reached.
fn compare_branch(recorded: &str, reply: &XferUploadReply, where_: &str) {
    let got = match reply {
        XferUploadReply::Foreign => "foreign",
        XferUploadReply::Awaited => "awaited",
        XferUploadReply::Reconfirmed { .. } => "reconfirmed",
        XferUploadReply::Taken { .. } => "taken",
        XferUploadReply::Refused { .. } => "refused",
    };
    assert_eq!(got, recorded, "{where_}: the branch the pin took");
}

/// The file `TerrainUploadDone` carried, name and bytes together.
fn compare_completion(
    recorded: &Value,
    upload: &XferUpload,
    reply: &XferUploadReply,
    where_: &str,
) {
    let expected = match reply {
        XferUploadReply::Taken {
            file: Some(UploadedFile { name, data }),
            ..
        } => Some((name.clone(), data.clone())),
        _ => None,
    };
    match expected {
        Some((name, data)) => {
            let done = recorded.as_object().unwrap_or_else(|| {
                panic!("{where_}: the pin completed but the recording carries no file")
            });
            assert_eq!(
                done["name"].as_str(),
                Some(name.as_str()),
                "{where_}: the file's name"
            );
            assert_eq!(
                done["len"].as_u64(),
                Some(data.len() as u64),
                "{where_}: the file's length"
            );
            assert_eq!(
                done["bytes"].as_str(),
                Some(hex(&data).as_str()),
                "{where_}: the bytes assembled"
            );
            assert_eq!(
                upload.assembled(),
                data.as_slice(),
                "{where_}: what the machine holds is what it handed over"
            );
        }
        None => assert!(recorded.is_null(), "{where_}: the pin completed nothing"),
    }
}

/// The reason `TerrainUploadFailed` carried, word for word.
fn compare_failure(recorded: &Value, reply: &XferUploadReply, where_: &str) {
    match reply {
        XferUploadReply::Refused { reason, .. } => {
            let failures = recorded
                .as_array()
                .unwrap_or_else(|| panic!("{where_}: the pin refused but recorded no reason"));
            assert_eq!(failures.len(), 1, "{where_}: one refusal fires once");
            assert_eq!(
                failures[0].as_str(),
                Some(reason.message().as_str()),
                "{where_}: the reason the viewer is told"
            );
        }
        _ => assert!(recorded.is_null(), "{where_}: the pin refused nothing"),
    }
}

/// The handler's whole observable state after a step.
fn compare_state(recorded: &Value, upload: Option<&XferUpload>, where_: &str) {
    let state = recorded
        .as_object()
        .unwrap_or_else(|| panic!("{where_}: no state"));
    match upload {
        Some(upload) => {
            assert_eq!(
                state["next_packet"].as_u64(),
                Some(u64::from(upload.next_packet())),
                "{where_}: the number of the packet expected next"
            );
            assert_eq!(
                state["done"].as_bool(),
                Some(upload.is_done()),
                "{where_}: whether the upload is over"
            );
            assert_eq!(
                state["bytes"].as_u64(),
                Some(upload.assembled().len() as u64),
                "{where_}: the bytes held"
            );
            assert_eq!(
                state["xfer_id"].as_u64(),
                Some(upload.xfer_id()),
                "{where_}: the id the upload was started with"
            );
            assert_eq!(
                state["dropped"].as_bool(),
                Some(false),
                "{where_}: the place is held"
            );
        }
        None => assert_eq!(
            state["dropped"].as_bool(),
            Some(true),
            "{where_}: the abort released the place"
        ),
    }
}

/// The inbound direction at the wire: a `SendXferPacket` datagram the pinned
/// OpenMetaverse wrote (`cargo xtask oracle generate`, re-checked byte for
/// byte by `crates/ferroan-protocol/tests/oracle_fixtures.rs`), read by
/// Ferroan's own parser into the three values `HandleSendXferPacket`
/// (LLClientView.cs 10354-10358) hands the handler, and re-encoded to the
/// same bytes.
#[test]
fn an_inbound_xfer_packet_datagram_decodes_to_the_values_the_handler_reads() {
    let raw: &[u8] = include_bytes!("../../../fixtures/oracle/packet/SendXferPacket.bin");
    let parsed = packet::parse_packet(raw).expect("the recorded datagram parses");
    assert_eq!(parsed.id, ferroan_protocol::MsgId::High(18));
    assert_eq!(parsed.flags & PacketFlags::RELIABLE, PacketFlags::RELIABLE);

    let decoded: SendXferPacket = parsed
        .decode()
        .expect("the recorded datagram decodes as a SendXferPacket");
    // The literal bytes the fixture holds: the id at 7, the packet number at
    // 15 and the payload behind a two-byte length at 19 (`Data Variable 2`).
    assert_eq!(decoded.xfer_id.id, 0x0102_0304_0506_0708);
    assert_eq!(decoded.xfer_id.packet, 0x0102_0304);
    assert_eq!(decoded.data_packet.data, vec![0x11, 0x22, 0x33]);

    // Re-encoding gives the same bytes back, so the field positions this test
    // reads are the ones the pin's writer used.
    let mut framed = Vec::new();
    build_packet(&decoded, 0, true, false, &[], &mut framed).unwrap();
    assert_eq!(
        framed, raw,
        "the recorded datagram re-encodes byte for byte"
    );

    // Those three values drive the machine. The number the fixture carries is
    // far ahead of the one expected, so the pin's handler would wait (108).
    let mut upload = XferUpload::begin("t.raw", 1000).expect("begins");
    upload.request_start_xfer(decoded.xfer_id.id);
    assert_eq!(
        upload.xfer_receive(
            decoded.xfer_id.id,
            decoded.xfer_id.packet,
            &decoded.data_packet.data
        ),
        XferUploadReply::Awaited
    );

    // The same payload as a first packet, with the file's size in front of it,
    // is taken and appended after the offset (112-119, 127).
    let mut first = (decoded.data_packet.data.len() as i32)
        .to_le_bytes()
        .to_vec();
    first.extend_from_slice(&decoded.data_packet.data);
    assert!(matches!(
        upload.xfer_receive(decoded.xfer_id.id, 0, &first),
        XferUploadReply::Taken { file: None, .. }
    ));
    assert_eq!(upload.assembled(), &decoded.data_packet.data[..]);
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "an odd-length hex string");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("a hex pair"))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from_digit(u32::from(byte >> 4), 16).expect("a hex digit"));
        text.push(char::from_digit(u32::from(byte & 0xf), 16).expect("a hex digit"));
    }
    text
}

/// The refusal texts the pin interpolates (116, 118, 123), asserted here so a
/// change to the module's spelling cannot pass unnoticed.
#[test]
fn the_refusal_texts_are_the_pins() {
    assert_eq!(
        Refusal::NotSentCorrectly.message(),
        "The terrain file was not sent correctly."
    );
    assert_eq!(
        Refusal::DeclaredTooLarge {
            declared: 11,
            max: 10
        }
        .message(),
        "The terrain file is too large for this region (11 bytes, 10 at most)."
    );
    assert_eq!(
        Refusal::DeclaredTooLarge {
            declared: -5,
            max: 1000
        }
        .message(),
        "The terrain file is too large for this region (-5 bytes, 1000 at most)."
    );
    assert_eq!(
        Refusal::TooLarge { max: 4 }.message(),
        "The terrain file is too large for this region (4 bytes at most)."
    );
}
