// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit against a local socket standing in for the region.

use super::*;
use ferroan_protocol::msgs::{ChatFromViewer, UseCircuitCode};
use ferroan_protocol::{IncomingPacket, parse_packet, str_field};

const RELIABLE: u8 = PacketFlags::RELIABLE;
const RESENT: u8 = PacketFlags::RELIABLE | PacketFlags::RESENT;

async fn pair() -> (Circuit, UdpSocket) {
    let region = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let circuit = Circuit::bind(region.local_addr().unwrap()).await.unwrap();
    (circuit, region)
}

/// How long [`next`] waits for a datagram.
///
/// `Circuit::transmit` puts the datagram in the socket's receive buffer before
/// the send or the tick that produced it answers, so a `next` that has to wait
/// is waiting for the test's own turn on the processor, not for a delivery. The
/// bound sits far above any scheduling delay a loaded host produces, so it
/// fires when the circuit sent nothing and not when the host was busy. When a
/// resend is expected is [`due_at`]'s answer, not this bound's.
const DATAGRAM_WAIT: Duration = Duration::from_secs(30);

async fn next(region: &UdpSocket) -> IncomingPacket {
    let mut buf = [0u8; 8192];
    let (len, _) = tokio::time::timeout(DATAGRAM_WAIT, region.recv_from(&mut buf))
        .await
        .expect("no datagram")
        .unwrap();
    parse_packet(&buf[..len]).unwrap()
}

async fn nothing(region: &UdpSocket) {
    let mut buf = [0u8; 8192];
    let waited = tokio::time::timeout(Duration::from_millis(100), region.recv_from(&mut buf)).await;
    assert!(waited.is_err(), "unexpected datagram");
}

/// The instant the window's one unacked packet is next due for a resend, read
/// from the window's own record of when that send was stamped.
///
/// `before` is an instant the caller took before its send, and the wait is read
/// at that instant and not at the moment the caller looks beside the datagram
/// that came back. The window stamps a send with an instant of its own, taken
/// inside the send and after `before`, and `time_until_due` answers the
/// deadline less `before` while the packet still waits and **zero once it is
/// overdue** (`reliability.rs` 335-341, the saturating subtraction at 338). A
/// read taken after the host paused between the send and the datagram therefore
/// answers zero, this returns the observation time, and the tick meant to land
/// just before the deadline lands after it: the resend reaches the wire, the
/// wait for a silent circuit ends with a datagram, and the test reports
/// "unexpected datagram" from a host that was only slow. A 5.2-second pause
/// before the clock read did that to both tests scheduling a tick from here.
/// Read at `before` the arithmetic is exact however the host behaved, because
/// `before + (sent + wait - before)` is `sent + wait`.
///
/// The other half of the reason for reading the window rather than the test's
/// own clock: a send stamps its packet with an instant of its own, taken after
/// the caller's and before the datagram goes out, so a tick scheduled from an
/// instant the test takes beside the send lands before the packet is due
/// whenever the send took longer than the tick's margin — and on a loaded host
/// it does. The resend then never reaches the wire and the wait for it expires,
/// which reads as a missing datagram rather than as a slow host. Scheduling
/// from the window makes the resend the tick finds whichever side of a few
/// milliseconds the send landed on.
fn due_at(circuit: &Circuit, before: Instant) -> Instant {
    assert_eq!(circuit.window.len(), 1, "the window holds one packet");
    let wait = circuit
        .window
        .time_until_due(before, circuit.resend_timeout());
    before + wait
}

#[tokio::test]
async fn every_send_takes_the_next_sequence() {
    let (mut circuit, region) = pair().await;
    let first = circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    let second = circuit
        .send(&UseCircuitCode::default(), false)
        .await
        .unwrap();
    assert_eq!((first, second), (1, 2));
    let packet = next(&region).await;
    assert_eq!((packet.sequence, packet.flags & RESENT), (1, RELIABLE));
    assert_eq!(packet.id, UseCircuitCode::ID);
    let packet = next(&region).await;
    assert_eq!((packet.sequence, packet.flags & RESENT), (2, 0));
    assert!(circuit.is_unacked(1));
    assert!(!circuit.is_unacked(2));
    assert_eq!(circuit.sent_datagram()[1..5], 2u32.to_be_bytes());
}

#[tokio::test]
async fn a_reliable_packet_is_resent_with_its_sequence_after_four_seconds() {
    let (mut circuit, region) = pair().await;
    // Before the send, so the deadline both ticks below come from is measured
    // from a moment at or before the window's own stamp (`due_at`).
    let start = Instant::now();
    let sequence = circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    next(&region).await;
    // The floor is the shortest resend wait a packet gets: a tick inside it
    // resends nothing, and the tick at it resends with the packet's own
    // sequence. Both instants come from the window, so neither is a margin the
    // host's scheduling has to fit inside. A tick scheduled from the window
    // moves with the window, so the wait this test is named for is asserted and
    // not only derived: `RESEND_FLOOR` is `OpenMetaverse/Settings.cs`'s
    // `RESEND_TIMEOUT`, the source `circuit.rs`'s notice records.
    assert_eq!(circuit.resend_timeout(), Duration::from_millis(4_000));
    // The packet's deadline is the floor and nothing else, because an ordinary
    // send attaches no timeout of its own — and both halves are asserted
    // because the two ticks below are derived from the packet rather than from
    // the floor. Attaching one was tried: a two-second timeout on the ordinary
    // send with its retry count kept moved the deadline and both ticks with it
    // and left all seventeen circuit tests green, this one on a wait half as
    // long as the one its name is about. The first assertion is the shape the
    // pin has, one interval for a whole collection and no per-packet timeout
    // (`Settings.cs` 113 against `Simulator.cs` 1241, and the pin's server
    // with the one `timeoutMS` it takes for a collection,
    // `UnackedPacketCollection.cs` 147 and 177); the second is the deadline
    // itself, anchored on the moment before the send and on the floor the
    // canary above pins, so no policy the packet carries can move it.
    assert!(
        Resend::DEFAULT.timeout.is_none(),
        "the ordinary policy carries no timeout of its own"
    );
    let due = due_at(&circuit, start);
    assert!(
        due >= start + circuit.resend_timeout(),
        "the deadline is {:?} after the moment before the send and the floor is \
         {:?}, so a timeout attached to the packet moved it",
        due - start,
        circuit.resend_timeout()
    );
    circuit.tick_at(due - Duration::from_millis(100)).await;
    nothing(&region).await;
    circuit.tick_at(due).await;
    let resend = next(&region).await;
    assert_eq!(resend.sequence, sequence);
    assert_eq!(resend.flags & RESENT, RESENT);
    // A resend does not take a new sequence.
    assert_eq!(
        circuit
            .send(&UseCircuitCode::default(), false)
            .await
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn an_ack_in_a_received_header_or_packet_ack_clears_the_window() {
    let (mut circuit, _region) = pair().await;
    let a = circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    let b = circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    assert_eq!(circuit.unacked_count(), 2);
    assert!(circuit.on_receive(0, 50, &[a]));
    assert_eq!(circuit.unacked_count(), 1);
    circuit.ack_received([b]);
    assert_eq!(circuit.unacked_count(), 0);
}

#[tokio::test]
async fn a_processed_reliable_packet_is_acked_again_and_not_processed_twice() {
    let (mut circuit, region) = pair().await;
    assert!(circuit.on_receive(RELIABLE, 9, &[]));
    circuit.accept(RELIABLE, 9);
    assert!(!circuit.on_receive(RESENT, 9, &[]));
    circuit.flush_acks().await;
    let ack: PacketAck = next(&region).await.decode().unwrap();
    let ids: Vec<u32> = ack.packets.iter().map(|block| block.id).collect();
    assert_eq!(ids, [9, 9]);
}

#[tokio::test]
async fn an_undecoded_packet_is_not_acked_and_its_resend_is_processed() {
    let (mut circuit, region) = pair().await;
    assert!(circuit.on_receive(RELIABLE, 4, &[]));
    circuit.flush_acks().await;
    nothing(&region).await;
    assert!(circuit.on_receive(RESENT, 4, &[]));
    circuit.accept(RESENT, 4);
    circuit.flush_acks().await;
    let ack: PacketAck = next(&region).await.decode().unwrap();
    assert_eq!(ack.packets.len(), 1);
}

#[tokio::test]
async fn an_unreliable_packet_is_not_acked() {
    let (mut circuit, region) = pair().await;
    assert!(circuit.on_receive(0, 3, &[]));
    circuit.accept(0, 3);
    assert!(circuit.on_receive(0, 3, &[]));
    circuit.flush_acks().await;
    nothing(&region).await;
}

#[tokio::test]
async fn waiting_acks_ride_on_the_next_datagram() {
    let (mut circuit, region) = pair().await;
    circuit.accept(RELIABLE, 7);
    circuit.accept(RELIABLE, 8);
    circuit
        .send(&UseCircuitCode::default(), false)
        .await
        .unwrap();
    let packet = next(&region).await;
    assert_eq!(packet.acks, [7, 8]);
    assert_ne!(packet.flags & PacketFlags::ACK, 0);
    circuit.flush_acks().await;
    nothing(&region).await;
}

#[tokio::test]
async fn acks_leave_in_a_packet_ack_within_a_hundred_milliseconds() {
    let (mut circuit, region) = pair().await;
    circuit.accept(RELIABLE, 11);
    let queued = Instant::now();
    circuit.tick_at(queued).await;
    nothing(&region).await;
    circuit.tick_at(queued + ACK_DELAY).await;
    let packet = next(&region).await;
    assert_eq!(packet.id, PacketAck::ID);
    assert_eq!(packet.flags & RESENT, 0);
    // The ack took a sequence of its own.
    assert_eq!(packet.sequence, 1);
    let ack: PacketAck = packet.decode().unwrap();
    assert_eq!(ack.packets[0].id, 11);
}

#[tokio::test]
async fn ten_waiting_acks_are_flushed_at_once() {
    let (mut circuit, region) = pair().await;
    for sequence in 0..ACK_BATCH as u32 {
        circuit.accept(RELIABLE, 100 + sequence);
    }
    circuit.tick().await;
    let ack: PacketAck = next(&region).await.decode().unwrap();
    assert_eq!(ack.packets.len(), ACK_BATCH);
}

#[tokio::test]
async fn one_packet_ack_lists_at_most_255_ids_and_carries_the_rest() {
    let (mut circuit, region) = pair().await;
    for sequence in 0..300 {
        circuit.accept(RELIABLE, 1_000 + sequence);
    }
    circuit.flush_acks().await;
    // The rest ride on that datagram as appended acks, as on any other.
    let packet = next(&region).await;
    let ack: PacketAck = packet.decode().unwrap();
    assert_eq!((ack.packets.len(), packet.acks.len()), (255, 45));
    assert_eq!(ack.packets[0].id, 1_000);
    assert_eq!(packet.acks[44], 1_299);
    nothing(&region).await;
}

#[tokio::test]
async fn past_4096_waiting_acks_the_oldest_are_dropped_and_the_rest_still_go() {
    let (mut circuit, region) = pair().await;
    let over = 10u32;
    let first = 1_000u32;
    let last = first + PENDING_ACK_LIMIT as u32 + over - 1;
    for sequence in first..=last {
        circuit.accept(RELIABLE, sequence);
    }
    assert_eq!(circuit.acks.len(), PENDING_ACK_LIMIT);
    assert_eq!(circuit.acks.front(), Some(&(first + over)));
    assert_eq!(circuit.acks.back(), Some(&last));
    assert!(ferroan_diag::metrics().contains(&format!("limit=\"{BOT_PENDING_ACKS}\"")));

    circuit.flush_acks().await;
    assert!(circuit.acks.is_empty());
    let mut sent = Vec::new();
    while sent.len() < PENDING_ACK_LIMIT {
        let packet = next(&region).await;
        let ack: PacketAck = packet.decode().unwrap();
        sent.extend(ack.packets.iter().map(|block| block.id));
        sent.extend_from_slice(&packet.acks);
    }
    nothing(&region).await;
    sent.sort_unstable();
    assert_eq!(sent, (first + over..=last).collect::<Vec<_>>());
}

#[tokio::test]
async fn use_circuit_code_keeps_its_own_policy_then_is_dropped() {
    let (mut circuit, region) = pair().await;
    // Taken before the send to give the first due something to be measured
    // against: the window stamps the packet with an instant of its own inside
    // the send, so a moment before the send is at or before that stamp and the
    // assertion below asks no margin of the host.
    let start = Instant::now();
    let sequence = circuit
        .send_reliable(&UseCircuitCode::default(), Resend::LOGIN_USE_CIRCUIT_CODE)
        .await
        .unwrap();
    next(&region).await;
    // The policy carries a timeout of its own, and the window stamps each resend
    // with the instant it was resent at, so every resend is due one policy
    // timeout after the one before it. A tick inside the timeout resends
    // nothing; past the third retry the packet is exhausted and the tick drops
    // it instead of resending.
    let policy = Resend::LOGIN_USE_CIRCUIT_CODE
        .timeout
        .expect("the login policy carries a timeout");
    // Asserted for the same reason as the floor's: the resends below are spaced
    // by the policy's own timeout, and a policy that moved would move every tick
    // with it and leave this test green. It is a canary, and unlike the floor's
    // it holds a value no C# carries: 4 000 ms is `OpenMetaverse/Settings.cs`'s
    // `RESEND_TIMEOUT` (:113, compared against every packet at
    // `Simulator.cs:1241`), and that library gives one interval to a whole
    // collection and no per-packet timeout at all, the pin's server doing the
    // same with the one `timeoutMS` it takes for a collection
    // (`UnackedPacketCollection.GetExpiredPackets`, :147, comparing at :177).
    // A packet carrying its own timeout is therefore Ferroan's `Resend`, and
    // five seconds is the bot's own value. The three resends are the count
    // `Settings.MAX_RESEND_COUNT` (:311) carries, though the bot's ordinary
    // policy asks four.
    assert_eq!(policy, Duration::from_secs(5));
    let mut due = due_at(&circuit, start);
    // The first due is the window's own, and it answered the policy and not the
    // floor: `due_at` hands `time_until_due` `resend_timeout()` as the window's
    // *fallback*, and a packet whose policy carries a timeout never reaches it.
    // Nothing else here witnesses which of the two answered — every later tick
    // is stepped by `policy` and every one lands past whatever the first due was,
    // so a window that read the fallback would move this packet's whole schedule
    // a second earlier and leave the test green. The two answers are a second
    // apart measured from the moment before the send, and `due_at` reads the
    // wait at that same instant, so the deadline and the assertion below read
    // the send from one place.
    assert!(
        due >= start + policy,
        "the first due is {:?} after the moment before the send; the policy is \
         {:?} and the floor {:?}, which would have put it a second earlier",
        due - start,
        policy,
        circuit.resend_timeout()
    );
    circuit.tick_at(due - Duration::from_millis(1)).await;
    nothing(&region).await;
    for _ in 1..=3 {
        circuit.tick_at(due).await;
        let packet = next(&region).await;
        assert_eq!((packet.sequence, packet.flags & RESENT), (sequence, RESENT));
        due += policy;
    }
    circuit.tick_at(due).await;
    nothing(&region).await;
    assert_eq!(circuit.take_dropped(), [sequence]);
    assert_eq!(circuit.unacked_count(), 0);
    assert!(circuit.take_dropped().is_empty());
}

#[tokio::test]
async fn total_ack_loss_keeps_at_most_4096_notices_and_keeps_sending() {
    let (mut circuit, _region) = pair().await;
    let mut clock = Instant::now();
    let mut last = 0;
    for _window in 0..64 {
        for _ in 0..MAX_UNACKED {
            last = circuit
                .send(&UseCircuitCode::default(), true)
                .await
                .unwrap();
        }
        clock = clock.max(Instant::now());
        // Four resends, then the fifth timeout drops the packet.
        for _ in 0..5 {
            clock += Duration::from_millis(4_001);
            circuit.tick_at(clock).await;
        }
        assert_eq!(circuit.unacked_count(), 0);
    }
    let dropped = circuit.take_dropped();
    assert_eq!(dropped.len(), DROPPED_NOTICE_LIMIT);
    assert_eq!(dropped.last(), Some(&last));
    assert_eq!(dropped[0], last - DROPPED_NOTICE_LIMIT as u32 + 1);
    assert!(circuit.send(&UseCircuitCode::default(), true).await.is_ok());
}

#[tokio::test]
async fn a_full_window_refuses_without_taking_a_sequence() {
    let (mut circuit, _region) = pair().await;
    for _ in 0..MAX_UNACKED {
        circuit
            .send(&UseCircuitCode::default(), true)
            .await
            .unwrap();
    }
    assert!(matches!(
        circuit.send(&UseCircuitCode::default(), true).await,
        Err(CircuitError::TooManyUnacked(count)) if count == MAX_UNACKED
    ));
    let unreliable = circuit
        .send(&UseCircuitCode::default(), false)
        .await
        .unwrap();
    assert_eq!(unreliable, MAX_UNACKED as u32 + 1);
}

#[tokio::test]
async fn a_message_past_the_receive_buffer_is_refused() {
    let (mut circuit, region) = pair().await;
    let mut chat = ChatFromViewer::default();
    chat.chat_data.message = str_field(&"x".repeat(MAX_DATAGRAM));
    assert!(matches!(
        circuit.send(&chat, true).await,
        Err(CircuitError::TooLarge { limit, .. }) if limit == MAX_DATAGRAM
    ));
    assert_eq!(circuit.unacked_count(), 0);
    nothing(&region).await;
}

#[tokio::test]
async fn pings_carry_the_oldest_unacked_and_measure_the_round_trip() {
    let (mut circuit, _region) = pair().await;
    assert_eq!(circuit.next_ping(), (0, 0));
    let sequence = circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    circuit
        .send(&UseCircuitCode::default(), true)
        .await
        .unwrap();
    let (id, oldest) = circuit.next_ping();
    assert_eq!((id, oldest), (1, sequence));
    assert_eq!(circuit.on_ping_reply(0), None);
    assert!(circuit.on_ping_reply(1).is_some());
    assert_eq!(circuit.on_ping_reply(1), None);
}

#[tokio::test]
async fn a_slow_round_trip_lengthens_the_resend_wait() {
    let (mut circuit, _region) = pair().await;
    assert_eq!(circuit.resend_timeout(), RESEND_FLOOR);
    circuit.rtt = Some(Duration::from_millis(100));
    assert_eq!(circuit.resend_timeout(), RESEND_FLOOR);
    circuit.rtt = Some(Duration::from_millis(1_000));
    assert_eq!(circuit.resend_timeout(), Duration::from_millis(5_000));
}
