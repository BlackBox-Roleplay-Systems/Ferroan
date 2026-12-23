// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q735's unit battery over [`crate::xfer`]: the packet layout, the burst
//! rule, the ack walk, the resend and the expiry gate, each read against the
//! pin's lines in the module's header. Every clock reading is a parameter, so
//! no test waits and none reads the wall clock.
//!
//! The fixture replay against the pinned C# lives in
//! `crates/ferroan-scene/tests/xfer_fixture.rs`; the wire bytes these chunks
//! become ride the circuit's own tests in `crates/ferroan-client`.

use std::sync::{Arc, Mutex};

use super::{
    LAST_PACKET_BIT, MAX_FILE_BYTES, MAX_FILES, MAX_NAME_BYTES, MAX_TRANSFERS, PACKET_PAYLOAD,
    XferChunk, XferModule, clamp_ping, i64_to_i32, send_xfer_packet,
};
use uuid::Uuid;

/// The region-open reading every case starts from.
const T0: i64 = 1_000_000;

fn agent(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A file of `len` patterned bytes, so a wrong slice is a wrong byte and not
/// a length alone.
fn file_bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

/// The diag counters are process-global, so the bound tests take this lock in
/// turn and read the refuse counter as a delta, as the descendents bound's
/// test does. A test that panics under the lock must not poison its siblings.
static LIMIT_METRICS: Mutex<()> = Mutex::new(());

fn refuse_count(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// Runs `f` between two readings of one refuse counter and returns the
/// delta and whatever `f` answered.
fn bound<T>(limit: &str, f: impl FnOnce() -> T) -> (T, u64) {
    let _guard = LIMIT_METRICS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let before = refuse_count(limit);
    let out = f();
    let after = refuse_count(limit);
    (out, after.saturating_sub(before))
}

fn initialised_module() -> XferModule {
    let mut module = XferModule::new();
    module.initialise(T0);
    module
}

/// A module with one `len`-byte file registered under `name` at `T0`.
fn module_with(name: &str, len: usize) -> XferModule {
    let mut module = initialised_module();
    assert!(module.add_new_file(name, file_bytes(len), T0));
    module
}

/// The pin's default circuit readings: `ThrottleRates.cs` 49 gives the task
/// bucket 18500 bytes per second, and `LLUDPClient` starts its ping at 20 ms.
/// Together they shift the burst to zero — strict stop-and-wait.
const DEFAULT_THROTTLE: i64 = 18_500;
const DEFAULT_PING: i64 = 20;

fn request(
    module: &mut XferModule,
    id: u64,
    name: &str,
    throttle: i64,
    ping: i64,
    now: i64,
) -> super::RequestOutcome {
    module.request_xfer(agent(1), id, name, throttle, ping, now)
}

#[test]
fn an_empty_file_is_one_packet_carrying_four_zero_bytes() {
    // 369-374: an empty file is LastPacket 0, lastBytes 0 and a zero burst,
    // and `SendPacket` (413-417) still gives packet 0 the high bit. The
    // framing (`LLClientView.cs` 3011-3027) writes the four total-length
    // bytes alone, so the chunk carries them with a zero length.
    let mut module = module_with("empty", 0);
    let out = request(
        &mut module,
        7,
        "empty",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0 + 1,
    );
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started, got {out:?}");
    };
    assert_eq!(chunks.len(), 1, "one packet, never an empty trailing one");
    let chunk = &chunks[0];
    assert_eq!(chunk.packet, LAST_PACKET_BIT, "packet 0 with the high bit");
    assert_eq!(chunk.len, 0);
    assert_eq!(chunk.offset, 0);
    assert_eq!(chunk.total_len, 0);
    assert_eq!(chunk.xfer_id, 7);
    assert_eq!(chunk.agent, agent(1));
    assert!(chunk.data.is_empty());
    assert_eq!(chunk.payload(), vec![0, 0, 0, 0], "the total length alone");
    assert!(
        module.refs_of("empty").is_none(),
        "281: the single-use file leaves with its first request"
    );
}

#[test]
fn a_whole_payload_file_has_one_packet_and_completes_on_the_repeat_ack() {
    // 377-383: 1000 bytes is LastPacket 1 with a zero remainder, so the
    // remainder becomes a whole payload and the last packet steps back to 0 —
    // one packet, no empty trailing one.
    let data = file_bytes(PACKET_PAYLOAD as usize);
    let mut module = initialised_module();
    assert!(module.add_new_file("full", data.clone(), T0));
    let out = request(
        &mut module,
        3,
        "full",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0 + 1,
    );
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started");
    };
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].packet, LAST_PACKET_BIT);
    assert_eq!(chunks[0].len, PACKET_PAYLOAD as usize);
    assert_eq!(chunks[0].total_len, PACKET_PAYLOAD as i32);
    let mut payload = (PACKET_PAYLOAD as i32).to_le_bytes().to_vec();
    payload.extend_from_slice(&data);
    assert_eq!(chunks[0].payload(), payload, "the total length leads");

    // The first ack of the only packet advances `lastAckPacket` to it and asks
    // for packet 1, which 408-409 clamps away: nothing goes out and the
    // transfer lives. The repeat ack finds `lastAckPacket == LastPacket` (444)
    // and completes it.
    let acked = module.ack_packet(3, LAST_PACKET_BIT, T0 + 2);
    assert!(
        matches!(&acked, super::AckOutcome::Sent { chunks } if chunks.is_empty()),
        "the first ack sends nothing past the last packet, got {acked:?}"
    );
    assert!(module.is_transferring(3), "the transfer is still live");
    let acked = module.ack_packet(3, LAST_PACKET_BIT, T0 + 3);
    assert_eq!(
        acked,
        super::AckOutcome::Complete,
        "the repeat ack completes"
    );
    assert!(
        !module.is_transferring(3),
        "296-297: removed with the answer"
    );
    assert_eq!(
        module.ack_packet(3, LAST_PACKET_BIT, T0 + 4),
        super::AckOutcome::Unknown,
        "294: an ack for a removed id does nothing"
    );
}

#[test]
fn a_partial_file_walks_packet_by_packet_under_acks() {
    // 2500 bytes: LastPacket 2 with 500 remainder bytes. Stop-and-wait at the
    // default readings, one packet per ack, and the offsets are
    // `pkt * PacketPayload` (424).
    let data = file_bytes(2500);
    let mut module = module_with("partial", 2500);
    let out = request(
        &mut module,
        11,
        "partial",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0,
    );
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started");
    };
    assert_eq!(chunks.len(), 1, "the burst is zero at the default readings");
    assert_eq!(chunks[0].packet, 0);
    assert_eq!(chunks[0].offset, 0);
    assert_eq!(chunks[0].len, 1000);
    assert_eq!(chunks[0].total_len, 2500);
    assert_eq!(chunks[0].payload()[..4], 2500i32.to_le_bytes());
    assert_eq!(chunks[0].payload()[4..], data[..1000]);

    let acked = module.ack_packet(11, 0, T0 + 1);
    let super::AckOutcome::Sent { chunks } = acked else {
        panic!("ack 0 should send the next packet, got {acked:?}");
    };
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].packet, 1, "450-453: one packet past the ack");
    assert_eq!(chunks[0].offset, 1000);
    assert_eq!(chunks[0].len, 1000);
    assert_eq!(chunks[0].payload(), data[1000..2000].to_vec(), "no total");

    let acked = module.ack_packet(11, 1, T0 + 2);
    let super::AckOutcome::Sent { chunks } = acked else {
        panic!("ack 1 should send the next packet");
    };
    assert_eq!(
        chunks[0].packet,
        2 | LAST_PACKET_BIT,
        "413-417: the last bit"
    );
    assert_eq!(chunks[0].offset, 2000);
    assert_eq!(chunks[0].len, 500, "327: the remainder");
    assert_eq!(chunks[0].payload(), data[2000..2500].to_vec());

    // The ack of the last packet advances `lastAckPacket` to it and asks for
    // packet 3, which 408 clamps: nothing goes out. The repeat completes.
    let acked = module.ack_packet(11, 2 | LAST_PACKET_BIT, T0 + 3);
    assert!(
        matches!(&acked, super::AckOutcome::Sent { chunks } if chunks.is_empty()),
        "got {acked:?}"
    );
    let acked = module.ack_packet(11, 2 | LAST_PACKET_BIT, T0 + 4);
    assert_eq!(acked, super::AckOutcome::Complete);
    assert_eq!(module.transfer_count(), 0);
    assert!(
        module.file_name_of(11).is_none(),
        "the readout leaves with it"
    );
}

#[test]
fn the_burst_is_the_throttle_times_the_ping_shifted_and_capped() {
    // 269-273: `(throttle >> 10) * ping >> 10`, capped at 32, and
    // `SendBurst` (397-401) sends from packet 0 through `burstSize` — so the
    // first burst is the cap plus the first packet. A 40-packet file keeps
    // every case below the last packet, where the clamp cannot hide a wrong
    // burst.
    let cases: [(i64, i64, usize); 6] = [
        // The pin's default readings: 18 * 20 = 360, shifted to 0.
        (DEFAULT_THROTTLE, DEFAULT_PING, 1),
        // The cap: 18 * 2000 = 36000 >> 10 = 35, capped at 32.
        (DEFAULT_THROTTLE, 2_000, 33),
        // 64 * 100 = 6400 >> 10 = 6.
        (65_536, 100, 7),
        // A drip under one kibibyte shifts to zero whatever the ping.
        (1_000, 2_000, 1),
        // The ping clamps to [10, 2000] (`LLUDPClient.cs` 170-183): 18 * 10.
        (DEFAULT_THROTTLE, 1, 1),
        // A negative drip clamps to zero at 269's `max`, not below.
        (-5, 2_000, 1),
    ];
    for (index, (throttle, ping, packets)) in cases.iter().enumerate() {
        let name = format!("burst{index}");
        let mut module = module_with(&name, 40 * PACKET_PAYLOAD as usize);
        let out = request(&mut module, 100 + index as u64, &name, *throttle, *ping, T0);
        let super::RequestOutcome::Started { chunks } = out else {
            panic!("case {index}: the request should have started");
        };
        assert_eq!(
            chunks.len(),
            *packets,
            "throttle {throttle} ping {ping}: the burst is the shifted product"
        );
        for (position, chunk) in chunks.iter().enumerate() {
            assert_eq!(
                chunk.packet, position as u32,
                "case {index}: packets go out in order, none with the high bit"
            );
            assert_eq!(chunk.offset, position * PACKET_PAYLOAD as usize);
            assert_eq!(chunk.len, PACKET_PAYLOAD as usize);
        }
    }
}

#[test]
fn a_burst_never_reaches_past_the_last_packet() {
    // 399-400 clamps the burst's end at `LastPacket`: a 2-packet file with the
    // maximum burst sends its two packets and not thirty-three.
    let mut module = module_with("short", 1500);
    let out = request(&mut module, 5, "short", DEFAULT_THROTTLE, 2_000, T0);
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started");
    };
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].packet, 0);
    assert_eq!(
        chunks[1].packet,
        1 | LAST_PACKET_BIT,
        "the last packet of a two-packet file carries the bit"
    );
    assert_eq!(chunks[1].len, 500);
}

#[test]
fn an_ack_that_does_not_advance_falls_through_to_the_next_unsent_packet() {
    // 442-453: a stale ack — one that does not raise `lastAckPacket` and is
    // not the completion branch — falls through and sends
    // `lastSentPacket + 1` anyway. The pin's own quirk: a repeated ack walks
    // the transfer forward one packet.
    let mut module = module_with("stale", 2500);
    request(&mut module, 9, "stale", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    let acked = module.ack_packet(9, 0, T0 + 1);
    let super::AckOutcome::Sent { chunks } = acked else {
        panic!("ack 0 sends packet 1");
    };
    assert_eq!(chunks[0].packet, 1);
    // The same ack again: `lastAckPacket` stays 0, which is not `LastPacket`
    // (2), so the fall-through sends packet 2 — the last one.
    let acked = module.ack_packet(9, 0, T0 + 2);
    let super::AckOutcome::Sent { chunks } = acked else {
        panic!("the stale ack falls through");
    };
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].packet, 2 | LAST_PACKET_BIT);
}

#[test]
fn an_ack_past_the_last_packet_stalls_the_transfer_until_the_abort() {
    // The completion branch needs `lastAckPacket == LastPacket` (444), and an
    // ack above `LastPacket` raises it past every packet the walk can reach:
    // no further ack completes the transfer. It leaves by the resend expiry
    // or by `AbortXfer` (302-312) — the pin's behavior for a viewer that acks
    // numbers it never received, kept as is.
    let mut module = module_with("stalled", 2500);
    request(
        &mut module,
        13,
        "stalled",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0,
    );
    for now in [T0 + 1, T0 + 2, T0 + 3, T0 + 4] {
        let acked = module.ack_packet(13, 5, now);
        let super::AckOutcome::Sent { .. } = acked else {
            panic!("ack 5 never completes: {acked:?}");
        };
    }
    assert!(module.is_transferring(13));
    assert!(module.abort_xfer(13), "the abort ends it");
    assert!(!module.is_transferring(13));
    assert!(
        !module.abort_xfer(13),
        "302-312: an unknown id answers false"
    );
}

#[test]
fn resends_fire_past_five_ping_times_and_the_fifth_expiry_drops() {
    // 457-486: the wait past the last ack exceeds five ping times clamped to
    // 1-10 s; `++retries > 4` drops the transfer, so four resends go out.
    // The resend resets the burst to `lastSentPacket - lastAckPacket` (476)
    // and re-sends from `lastAckPacket + 1` — with no ack ever arriving that
    // grows from the first packet each time.
    let mut module = module_with("resend", 2500);
    request(
        &mut module,
        21,
        "resend",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0,
    );
    // The default readings shift the burst to zero, so the start sent packet
    // 0 alone. The deadline is `T0 + 1000` (the burst's slack) and the
    // timeout is 5 * 20 clamped up to 1000, so the wait must pass
    // `T0 + 2000`.
    let (chunks, dropped) = module.transfers_time_tick(T0 + 2_000);
    assert!(
        chunks.is_empty() && dropped.is_empty(),
        "exactly at the timeout is not past it"
    );
    let (chunks, dropped) = module.transfers_time_tick(T0 + 2_001);
    assert!(dropped.is_empty());
    assert_eq!(
        chunks.iter().map(|c| c.packet).collect::<Vec<_>>(),
        vec![0, 1],
        "the first resend: burst 0 - (-1) = 1, packets 0 through 1"
    );
    let (chunks, _) = module.transfers_time_tick(T0 + 4_002);
    assert_eq!(
        chunks.iter().map(|c| c.packet).collect::<Vec<_>>(),
        vec![0, 1, 2 | LAST_PACKET_BIT],
        "the second resend: burst 1 - (-1) = 2, packets 0 through 2"
    );
    let (chunks, _) = module.transfers_time_tick(T0 + 6_003);
    assert_eq!(chunks.len(), 3, "the burst clamps at the last packet");
    // Every resend moved its deadline out by the sweep's reading plus the
    // second of slack, so the fourth expiry lands at T0 + 8004.
    let (chunks, _) = module.transfers_time_tick(T0 + 8_004);
    assert_eq!(chunks.len(), 3, "the fourth resend still goes out");
    let (chunks, dropped) = module.transfers_time_tick(T0 + 10_005);
    assert!(chunks.is_empty(), "the fifth expiry sends nothing");
    assert_eq!(dropped, vec![21], "240-247: the dropped id is answered");
    assert!(!module.is_transferring(21));
}

#[test]
fn an_ack_moves_the_deadline_and_the_retry_count() {
    // 450-451: every ack moves `lastACKTimeMS` to now and zeroes `retries`.
    // A tick past the deadline the transfer was built with finds the moved
    // one instead, so the resend that the old deadline owed has not come due.
    let mut module = module_with("patient", 2500);
    request(&mut module, 31, "patient", DEFAULT_THROTTLE, 2_000, T0);
    // The 2000 ms ping caps the burst at 32, so the start sent the whole
    // 3-packet file and the deadline is T0 + 1000 with the 10 s ceiling.
    // Without the ack the resend fires past T0 + 11000.
    let acked = module.ack_packet(31, 0, T0 + 5_001);
    assert!(
        matches!(acked, super::AckOutcome::Sent { .. }),
        "the walk advances: {acked:?}"
    );
    let (chunks, dropped) = module.transfers_time_tick(T0 + 11_002);
    assert!(
        chunks.is_empty() && dropped.is_empty(),
        "the ack moved the deadline to T0 + 5001, and 6001 is inside the timeout"
    );
    // The moved deadline fires past T0 + 15001, and the retry count started
    // from zero at the ack: this is the first resend, not the fifth.
    let (chunks, dropped) = module.transfers_time_tick(T0 + 15_002);
    assert!(dropped.is_empty(), "the first expiry resends");
    assert_eq!(
        chunks.iter().map(|c| c.packet).collect::<Vec<_>>(),
        vec![1, 2 | LAST_PACKET_BIT],
        "the resend walks from lastAckPacket + 1: burst 2 - 0 = 2"
    );
    assert!(module.is_transferring(31));
}

#[test]
fn the_resend_timeout_clamps_to_one_to_ten_seconds() {
    // 464-468: five ping times, clamped to [1000, 10000]. A 10 ms ping gives
    // the 1 s floor; a 2000 ms ping gives the 10 s ceiling.
    let mut module = module_with("fast", 2500);
    request(&mut module, 41, "fast", DEFAULT_THROTTLE, 10, T0);
    // Deadline T0 + 1000, floor 1000: the wait must pass T0 + 2000.
    let (chunks, _) = module.transfers_time_tick(T0 + 2_000);
    assert!(chunks.is_empty(), "exactly at the timeout is not past it");
    let (chunks, _) = module.transfers_time_tick(T0 + 2_001);
    assert_eq!(chunks.len(), 2, "one millisecond past, the resend fires");

    // The ceiling: a 2000 ms ping would ask for a 10 s timeout. Its start
    // burst is capped at 32, so this 3-packet file went out whole; nothing
    // fires before T0 + 11000 and the whole walk again just past it.
    let mut module = module_with("slow", 2500);
    request(&mut module, 42, "slow", DEFAULT_THROTTLE, 2_000, T0);
    let (chunks, _) = module.transfers_time_tick(T0 + 11_000);
    assert!(chunks.is_empty(), "the 10 s ceiling holds the resend");
    let (chunks, _) = module.transfers_time_tick(T0 + 11_001);
    assert_eq!(
        chunks.iter().map(|c| c.packet).collect::<Vec<_>>(),
        vec![0, 1, 2 | LAST_PACKET_BIT],
        "the resend walks the whole file again"
    );
}

#[test]
fn the_resend_uses_the_ping_the_request_arrived_with() {
    // The module cannot read the circuit's live ping from the frame thread,
    // so a transfer carries the reading its `RequestXfer` arrived with for its
    // whole life (the module note's second departure). A request at ping 10
    // keeps the 1 s floor even though a later reading would differ.
    let mut module = module_with("fixed", 2500);
    request(&mut module, 51, "fixed", DEFAULT_THROTTLE, 10, T0);
    let (chunks, _) = module.transfers_time_tick(T0 + 2_001);
    assert_eq!(chunks.len(), 2, "the 1 s floor comes from the arrival ping");
}

#[test]
fn expire_files_gates_at_120_seconds_and_no_reference_reaches_zero() {
    // 184-195: the sweep runs at most every 120 s and removes a file whose
    // references are zero and which is older than 120 s. `AddNewFile` (162,
    // 169) starts a file at one reference and `RemoveOrDecrementFile` (219-222)
    // removes it at one, so the pin's zero-reference condition is unreachable
    // through its own API and the sweep removes nothing. The port keeps the
    // dead branch as the pin has it; the found doc records it.
    let mut module = module_with("old", 10);
    // `Initialise` (70-71) put the sweep gate at T0 + 210 s, and the gate
    // needs more than 120 s past it before the sweep runs at all.
    assert!(
        module.expire_files(T0 + 330_000).is_empty(),
        "gate exactly shut"
    );
    assert!(
        module.expire_files(T0 + 330_001).is_empty(),
        "the sweep runs"
    );
    // The sweep ran at T0 + 330_001: the next gate opens past T0 + 450_001.
    assert!(
        module.expire_files(T0 + 450_001).is_empty(),
        "gate shut again"
    );
    assert!(module.expire_files(T0 + 450_002).is_empty());
    assert_eq!(module.file_count(), 1, "the file survived every sweep");
}

#[test]
fn on_time_tick_gates_at_750_ms_and_skips_an_idle_region() {
    // 111-144: nothing runs before `Initialise`; the gate is 750 ms since the
    // last tick; both dictionaries empty advances the gate alone.
    let mut bare = XferModule::new();
    let out = bare.on_time_tick(T0 + 10_000_000);
    assert!(
        !out.ran && !out.idle,
        "an uninitialised module does nothing"
    );

    let mut module = initialised_module();
    let out = module.on_time_tick(T0 + 30_750);
    assert!(
        !out.ran,
        "30.75 s is the first tick's floor and not past it"
    );
    let out = module.on_time_tick(T0 + 30_751);
    assert!(
        out.ran && out.idle,
        "the first tick past the floor runs idle"
    );
    let out = module.on_time_tick(T0 + 31_000);
    assert!(!out.ran, "the gate moved to T0 + 30751 and 750 is not past");

    // A registered file ends the idle skip; the resend and expiry halves run
    // with the reading taken before the work (131-132).
    assert!(module.add_new_file("f", vec![1, 2, 3], T0 + 31_001));
    let out = module.on_time_tick(T0 + 32_000);
    assert!(out.ran && !out.idle);
    assert!(out.expired.is_empty(), "the sweep gate is still shut");
    assert!(out.chunks.is_empty(), "no transfer is live");
    assert!(module.expire_files(T0 + 32_000).is_empty());
}

#[test]
fn on_time_tick_carries_the_resend_chunks_and_the_dropped_ids() {
    // One tick runs both halves in the pin's order: the resends out, then the
    // expiry sweep, then the gate moves (131-134).
    let mut module = module_with("tick", 2500);
    request(&mut module, 61, "tick", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    // The first tick past the floor is already past the resend timeout: the
    // transfer's deadline was T0 + 1000 and the timeout floors at 1 s, so
    // the tick at T0 + 30751 owes the first resend — packets 0 and 1.
    let out = module.on_time_tick(T0 + 30_751);
    assert!(out.ran && !out.idle, "a live transfer ends the idle skip");
    assert_eq!(
        out.chunks.iter().map(|c| c.packet).collect::<Vec<_>>(),
        vec![0, 1],
        "the tick's chunks are the resends"
    );
    assert!(out.dropped.is_empty());
    // The resend moved the deadline to T0 + 31751: a tick inside its timeout
    // carries nothing, and the gate still moves (134).
    let out = module.on_time_tick(T0 + 32_000);
    assert!(out.ran && out.chunks.is_empty() && out.dropped.is_empty());
    // Past the moved deadline: the second resend, and this time the walk
    // reaches the last packet.
    let out = module.on_time_tick(T0 + 42_000);
    assert_eq!(out.chunks.len(), 3, "packets 0 through 2");
    assert!(out.dropped.is_empty());
}

#[test]
fn add_new_file_increments_replaces_and_lets_two_requests_share_one_name() {
    // 160-173: an existing name has its references incremented, its data
    // replaced and its timestamp refreshed. 281 makes each request spend one
    // reference, so two requests walk the file out and both transfers carry
    // the replaced buffer.
    let mut module = initialised_module();
    assert!(module.add_new_file("shared", vec![0xAA], T0));
    assert_eq!(module.refs_of("shared"), Some(1));
    assert!(module.add_new_file("shared", vec![0xBB, 0xCC], T0 + 5));
    assert_eq!(module.refs_of("shared"), Some(2), "162: the increment");
    let out = request(
        &mut module,
        71,
        "shared",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0 + 6,
    );
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the first request starts");
    };
    assert_eq!(
        chunks[0].payload(),
        vec![2, 0, 0, 0, 0xBB, 0xCC],
        "the new data"
    );
    assert_eq!(module.refs_of("shared"), Some(1), "219-222: the decrement");
    let out = request(
        &mut module,
        72,
        "shared",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0 + 7,
    );
    assert!(matches!(out, super::RequestOutcome::Started { .. }));
    assert!(
        module.refs_of("shared").is_none(),
        "220-221: the file at one reference is removed"
    );
    assert_eq!(module.transfer_count(), 2, "both transfers are live");
    assert_eq!(module.file_name_of(71), Some("shared"));
    assert_eq!(module.file_name_of(72), Some("shared"));
}

#[test]
fn a_request_for_a_missing_name_reports_not_found_with_the_cut_name() {
    // 286: the warning names the requested file. A name past the Ferroan
    // bound is cut to it on a character boundary, so a long or multi-byte
    // name cannot flood the log.
    let mut module = initialised_module();
    let out = request(&mut module, 81, "nope", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    assert_eq!(
        out,
        super::RequestOutcome::NotFound {
            name: "nope".to_owned()
        }
    );
    let long = "x".repeat(MAX_NAME_BYTES + 45);
    let out = request(&mut module, 82, &long, DEFAULT_THROTTLE, DEFAULT_PING, T0);
    assert_eq!(
        out,
        super::RequestOutcome::NotFound {
            name: "x".repeat(MAX_NAME_BYTES)
        },
        "the cut lands on the bound"
    );
    let mut edge = "a".repeat(MAX_NAME_BYTES - 1);
    edge.push('é');
    let out = request(&mut module, 83, &edge, DEFAULT_THROTTLE, DEFAULT_PING, T0);
    let super::RequestOutcome::NotFound { name } = out else {
        panic!("not found");
    };
    assert_eq!(
        name.len(),
        MAX_NAME_BYTES - 1,
        "the cut backs off the boundary"
    );
    assert!(name.as_bytes().iter().all(|b| *b == b'a'));
    assert_eq!(module.transfer_count(), 0);
}

#[test]
fn a_duplicate_id_is_already_transferring_only_while_the_file_still_exists() {
    // 260-266: the file lookup comes first. A single-reference file is spent
    // by its first request, so a repeat id finds no file and answers not
    // found; `AlreadyTransferring` needs a second reference still standing.
    let mut module = initialised_module();
    assert!(module.add_new_file("once", vec![1], T0));
    assert!(matches!(
        request(&mut module, 91, "once", DEFAULT_THROTTLE, DEFAULT_PING, T0),
        super::RequestOutcome::Started { .. }
    ));
    assert_eq!(
        request(&mut module, 91, "once", DEFAULT_THROTTLE, DEFAULT_PING, T0),
        super::RequestOutcome::NotFound {
            name: "once".to_owned()
        },
        "the spent file is gone before the transfer table is read"
    );
    assert!(module.add_new_file("twice", vec![2], T0));
    assert!(module.add_new_file("twice", vec![2], T0));
    assert!(matches!(
        request(&mut module, 92, "twice", DEFAULT_THROTTLE, DEFAULT_PING, T0),
        super::RequestOutcome::Started { .. }
    ));
    assert_eq!(
        request(&mut module, 92, "twice", DEFAULT_THROTTLE, DEFAULT_PING, T0),
        super::RequestOutcome::AlreadyTransferring,
        "266: the id is already in the table"
    );
    assert_eq!(module.transfer_count(), 2);
}

#[test]
fn the_registered_file_bounds_refuse_and_report() {
    // The pin bounds none of these; Ferroan refuses past its five and reports
    // each refusal (the module note's fourth departure). The name bound is
    // 255 — the wire's own `Variable 1` ceiling — and the byte bounds are the
    // module's constants.
    let (ok, delta) = bound("xfer.name-bytes", || {
        let mut module = initialised_module();
        let long = "n".repeat(MAX_NAME_BYTES + 1);
        let refused = !module.add_new_file(&long, vec![1], T0);
        (refused, module.file_count())
    });
    assert!(ok.0, "a name past the bound is refused");
    assert_eq!(ok.1, 0, "and stored nowhere");
    assert_eq!(delta, 1, "the refusal is reported once");

    let (ok, delta) = bound("xfer.file-bytes", || {
        let mut module = initialised_module();
        let refused = !module.add_new_file("big", vec![0; MAX_FILE_BYTES + 1], T0);
        (refused, module.file_count())
    });
    assert!(ok.0 && ok.1 == 0);
    assert_eq!(delta, 1);

    let (ok, _) = bound("xfer.files", || {
        let mut module = initialised_module();
        for index in 0..MAX_FILES {
            assert!(
                module.add_new_file(&format!("f{index}"), vec![index as u8], T0),
                "file {index} is inside the bound"
            );
        }
        let refused = !module.add_new_file("one-too-many", vec![0], T0);
        (refused, module.file_count())
    });
    assert!(ok.0, "the 257th file is refused");
    assert_eq!(ok.1, MAX_FILES);

    // The replacement swaps one buffer for another, so the held total moves
    // by the difference: four 16 MiB files fill the 64 MiB bound, and a
    // replacement frees exactly the old buffer — a 15 MiB file fits in the
    // freed space where it did not before.
    let (ok, delta) = bound("xfer.files-bytes", || {
        let mut module = initialised_module();
        for index in 0..4 {
            assert!(
                module.add_new_file(&format!("m{index}"), vec![0; MAX_FILE_BYTES], T0),
                "file {index} fills the total to the bound"
            );
        }
        let refused = !module.add_new_file("m5", vec![1], T0);
        // Replace the first with one byte: the held total drops by its
        // 16 MiB, and 15 MiB more fits under the bound.
        assert!(module.add_new_file("m0", vec![7], T0 + 1));
        let fits = module.add_new_file("m6", vec![0; 15 * 1024 * 1024], T0 + 2);
        (refused, fits)
    });
    assert!(ok.0, "the 64 MiB bound refuses the fifth file's first byte");
    assert!(ok.1, "the replacement frees the held total again");
    assert_eq!(delta, 1, "one refusal is reported");
}

#[test]
fn the_transfer_bound_refuses_and_leaves_the_file_alone() {
    // 258 starts one transfer per id the table does not hold, and the pin caps
    // neither count nor bytes; Ferroan's `xfer.transfers` backstop answers a
    // producer that registers more. The refusal comes before the file is
    // spent, so the registered file survives for a later request.
    let ((out, refs), delta) = bound("xfer.transfers", || {
        let mut module = initialised_module();
        for index in 0..MAX_TRANSFERS {
            assert!(module.add_new_file(&format!("t{index}"), vec![index as u8], T0));
        }
        for index in 0..MAX_TRANSFERS {
            let out = request(
                &mut module,
                1_000 + index as u64,
                &format!("t{index}"),
                18_500,
                20,
                T0,
            );
            assert!(
                matches!(out, super::RequestOutcome::Started { .. }),
                "transfer {index}"
            );
        }
        assert_eq!(module.transfer_count(), MAX_TRANSFERS);
        // Every registered file was spent by its request, so the table is
        // full while the files dictionary is empty.
        assert_eq!(module.file_count(), 0);
        assert!(module.add_new_file("one-more", vec![9], T0 + 1));
        let out = request(&mut module, 9_999, "one-more", 18_500, 20, T0 + 2);
        (out, module.refs_of("one-more"))
    });
    assert_eq!(out, super::RequestOutcome::RefusedTransfers);
    assert_eq!(
        refs,
        Some(1),
        "the refusal comes before the file is spent, so it survives"
    );
    assert_eq!(delta, 1, "the refusal is reported once");
}

#[test]
fn the_transfer_bytes_bound_refuses_and_leaves_the_file_alone() {
    // `xfer.transfers-bytes`: a request spends its registered file at refs 1
    // (`RemoveOrDecrementFile` 213-224, called at 281), so the buffer leaves
    // the total `xfer.files-bytes` measures while the transfer still owns it
    // and the registered bound charges nothing for it. `xfer.transfers` counts
    // four of its 256 here and sees nothing wrong, which is the hole this bound
    // closes: without it the four 16 MiB buffers stay held and a fifth request
    // is admitted.
    let ((out, refs, counts), delta) = bound("xfer.transfers-bytes", || {
        let mut module = initialised_module();
        for index in 0..4 {
            assert!(
                module.add_new_file(&format!("m{index}"), vec![0; MAX_FILE_BYTES], T0),
                "file {index} is inside the registered bound"
            );
        }
        for index in 0..4 {
            let started = request(
                &mut module,
                500 + index as u64,
                &format!("m{index}"),
                DEFAULT_THROTTLE,
                DEFAULT_PING,
                T0,
            );
            assert!(
                matches!(started, super::RequestOutcome::Started { .. }),
                "transfer {index} is inside the bound"
            );
        }
        // Every registered file was spent, so the four buffers are held by the
        // transfers alone and the registered total is empty.
        assert_eq!(module.file_count(), 0);
        assert_eq!(module.transfer_count(), 4);
        assert!(
            module.add_new_file("m5", vec![0; MAX_FILE_BYTES], T0 + 1),
            "the fifth registration is inside the registered bound"
        );
        let refused = request(
            &mut module,
            504,
            "m5",
            DEFAULT_THROTTLE,
            DEFAULT_PING,
            T0 + 2,
        );
        (
            refused,
            module.refs_of("m5"),
            (module.file_count(), module.transfer_count()),
        )
    });
    assert_eq!(out, super::RequestOutcome::RefusedTransferBytes);
    assert_eq!(
        refs,
        Some(1),
        "the refusal comes before the file is spent, so it survives"
    );
    assert_eq!(counts, (1, 4), "the refused request changed nothing");
    assert_eq!(delta, 1, "the refusal is reported once");
}

#[test]
fn abort_xfer_ends_a_live_transfer_and_misses_an_unknown_id() {
    // 302-312: `done()` runs and the transfer leaves the table.
    let mut module = module_with("abort", 2500);
    request(
        &mut module,
        111,
        "abort",
        DEFAULT_THROTTLE,
        DEFAULT_PING,
        T0,
    );
    assert!(module.is_transferring(111));
    assert!(module.abort_xfer(111));
    assert!(!module.is_transferring(111));
    assert!(module.file_name_of(111).is_none());
    assert!(!module.abort_xfer(111));
    // A transfer whose ack already completed it is gone; the abort misses.
    let mut module = module_with("done", 0);
    request(&mut module, 112, "done", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    assert_eq!(
        module.ack_packet(112, LAST_PACKET_BIT, T0 + 1),
        super::AckOutcome::Sent { chunks: Vec::new() },
        "the empty file's first ack sends nothing past packet 0"
    );
    assert_eq!(
        module.ack_packet(112, LAST_PACKET_BIT, T0 + 2),
        super::AckOutcome::Complete
    );
    assert!(!module.abort_xfer(112));
}

#[test]
fn the_chunks_of_one_burst_share_one_buffer_and_walk_the_offsets() {
    // 424 hands `remoteClient.SendXferPacket` the whole buffer with
    // `pkt * PacketPayload` as the offset, so a burst holds references and not
    // copies, and packet N's slice is the file's bytes at N * 1000.
    let data = file_bytes(40 * PACKET_PAYLOAD as usize);
    let mut module = initialised_module();
    assert!(module.add_new_file("big", data.clone(), T0));
    let out = request(&mut module, 121, "big", 65_536, 100, T0);
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started");
    };
    assert_eq!(chunks.len(), 7, "the burst of six plus the first packet");
    let first_ptr = Arc::as_ptr(&chunks[0].data);
    for (position, chunk) in chunks.iter().enumerate() {
        assert!(Arc::ptr_eq(&chunk.data, &chunks[0].data), "one buffer");
        assert_eq!(Arc::as_ptr(&chunk.data), first_ptr);
        assert_eq!(chunk.offset, position * PACKET_PAYLOAD as usize);
        assert_eq!(chunk.total_len, 40_000);
        let start = chunk.offset;
        let expected: Vec<u8> = if position == 0 {
            let mut head = (40_000i32).to_le_bytes().to_vec();
            head.extend_from_slice(&data[start..start + chunk.len]);
            head
        } else {
            data[start..start + chunk.len].to_vec()
        };
        assert_eq!(chunk.payload(), expected, "packet {position}'s bytes");
    }
}

#[test]
fn send_xfer_packet_maps_the_chunk_onto_the_message() {
    // `SendXferPacket` (LLClientView.cs 2999-3038) carries the xfer id, the
    // packet number with its high bit, and the payload — the total length
    // first on packet 0. The framing helper writes those three.
    let chunk = XferChunk {
        agent: agent(2),
        xfer_id: 0x0102_0304_0506_0708,
        packet: 4 | LAST_PACKET_BIT,
        offset: 4_000,
        len: 250,
        data: Arc::from(file_bytes(4_250).as_slice()),
        total_len: 4_250,
    };
    let message = send_xfer_packet(&chunk);
    assert_eq!(message.xfer_id.id, 0x0102_0304_0506_0708);
    assert_eq!(message.xfer_id.packet, 4 | LAST_PACKET_BIT);
    // Packet 4 is not packet 0, so its payload is the slice alone: the total
    // length leads on the first packet only (`LLClientView.cs` 3013-3014,
    // `XferDataOffset == 0`).
    assert_eq!(message.data_packet.data, chunk.payload());
    assert_eq!(
        message.data_packet.data,
        file_bytes(4_250)[4_000..4_250].to_vec()
    );
}

#[test]
fn the_chunk_payload_clips_at_the_buffer_end() {
    // The offset and length come from the packet layout and cannot pass the
    // buffer, but the payload clips anyway so a wrong layout answers a short
    // chunk and not a panic.
    let chunk = XferChunk {
        agent: agent(3),
        xfer_id: 1,
        packet: 1,
        offset: 8,
        len: 100,
        data: Arc::from(&b"0123456789"[..]),
        total_len: 10,
    };
    assert_eq!(
        chunk.payload(),
        b"89".to_vec(),
        "the slice clips at the end"
    );
    let clipped = XferChunk {
        offset: 12,
        ..chunk
    };
    assert!(clipped.payload().is_empty(), "an offset past the end clips");
}

#[test]
fn the_ping_clamps_to_ten_through_two_thousand() {
    // `LLUDPClient.PingTimeMS` (170-183).
    assert_eq!(clamp_ping(-100), 10);
    assert_eq!(clamp_ping(0), 10);
    assert_eq!(clamp_ping(9), 10);
    assert_eq!(clamp_ping(10), 10);
    assert_eq!(clamp_ping(1_234), 1_234);
    assert_eq!(clamp_ping(2_000), 2_000);
    assert_eq!(clamp_ping(2_001), 2_000);
    assert_eq!(clamp_ping(i64::MAX), 2_000);
}

#[test]
fn the_millisecond_cast_saturates_rather_than_wraps() {
    // The C# `int` casts at 159, 403, 450 and 118 truncate a millisecond
    // reading to 32 bits. A Ferroan reading is an `i64` that cannot overflow,
    // so the cast only matters where a value crosses into a field the pin
    // types as `int`, and it saturates: no clock reading in a region's life
    // reaches it (the helper's doc).
    assert_eq!(i64_to_i32(0), 0);
    assert_eq!(i64_to_i32(-1), -1);
    assert_eq!(i64_to_i32(i32::MAX as i64), i32::MAX);
    assert_eq!(i64_to_i32(i32::MAX as i64 + 1), i32::MAX);
    assert_eq!(i64_to_i32(i64::MIN), i32::MAX, "the documented saturation");
}

#[test]
fn transfers_time_tick_walks_the_ids_in_order_and_removes_the_dropped() {
    // 226-250: the sweep snapshots the transfers and removes the ones
    // `checkTime` deleted, re-checking the id. `BTreeMap` iterates in xfer-id
    // order, so a tick's resends go out in a fixed order — the fixture's
    // multi-transfer case depends on it.
    let mut module = initialised_module();
    assert!(module.add_new_file("a", file_bytes(2500), T0));
    assert!(module.add_new_file("b", file_bytes(2500), T0));
    request(&mut module, 300, "a", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    request(&mut module, 200, "b", DEFAULT_THROTTLE, DEFAULT_PING, T0);
    // Both deadlines are T0 + 1000 with the 1 s floor: the first expiry
    // resends both, and the lower xfer id goes out first — `BTreeMap` order.
    let (chunks, dropped) = module.transfers_time_tick(T0 + 2_001);
    assert!(dropped.is_empty(), "the first expiry resends");
    assert_eq!(chunks.len(), 4, "two packets per transfer");
    let ids: Vec<u64> = chunks.iter().map(|c| c.xfer_id).collect();
    assert_eq!(ids, vec![200, 200, 300, 300], "the lower id walks first");
    // Both walk to their fifth expiry and drop; the dropped ids come back in
    // the table's order. Each resend moved its deadline out by the sweep's
    // reading plus the second of slack.
    for now in [T0 + 4_002, T0 + 6_003, T0 + 8_004] {
        let (_, dropped) = module.transfers_time_tick(now);
        assert!(dropped.is_empty(), "the resend at {now} is not the fifth");
    }
    let (_, dropped) = module.transfers_time_tick(T0 + 10_005);
    assert_eq!(dropped, vec![200, 300], "245-246: removed in id order");
    assert_eq!(module.transfer_count(), 0);
}

#[test]
fn an_empty_file_still_acks_and_the_zero_length_chunk_carries_the_total() {
    // The empty file's packet is the four zero bytes alone (369-374 with
    // `LLClientView.SendXferPacket` 3011-3027): `pktsize` 0 at 411, the high
    // bit at 413-417, and the framing writes the length the chunk's payload
    // already holds.
    let mut module = module_with("zero", 0);
    let out = request(&mut module, 400, "zero", 65_536, 100, T0);
    let super::RequestOutcome::Started { chunks } = out else {
        panic!("the request should have started");
    };
    assert_eq!(chunks.len(), 1, "the empty file zeroes the burst at 372");
    assert_eq!(chunks[0].len, 0);
    assert_eq!(chunks[0].packet, LAST_PACKET_BIT);
    assert_eq!(chunks[0].payload(), vec![0, 0, 0, 0]);
    // The resend's burst reset reads `lastSentPacket - lastAckPacket` = 0 -
    // (-1) = 1, and `SendBurst` clamps at `LastPacket` 0: one packet again.
    let (chunks, _) = module.transfers_time_tick(T0 + 11_002);
    assert_eq!(chunks.len(), 1, "the resend re-sends packet 0");
    assert_eq!(chunks[0].packet, LAST_PACKET_BIT);
}
