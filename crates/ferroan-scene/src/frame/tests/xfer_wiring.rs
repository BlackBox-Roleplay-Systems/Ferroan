// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Xfer machine through the frame thread (P5.18j, Q735).
//!
//! Every test here drives the public frame API — the posts the circuit's
//! `SceneCall` arms reach — and reads the viewer's own feed, so what is
//! checked is the chunk the viewer would be sent, not a counter. The pin's
//! numbers live in the module's unit tests beside `xfer.rs` and in the
//! oracle recording under `fixtures/xfer`; what is added here is the wiring
//! they cannot see: that the request's chunks and the ack's chunks ride the
//! transfer owner's feed even when another viewer acks (`AckPacket` ignores
//! the client; docs/found/Q735.md records it), and that the frame tick
//! itself drives the resend the
//! way the pin's heartbeat subscription does (`XferModule.cs` 79, 111-144).
//! The frame-tick test shifts the module's tick clock forward through the
//! test-only seam, so the pin's wall-clock waits — the 30.75 s first tick
//! (70), the 750 ms gate (119) and the resend's two seconds (403, 457-486) —
//! land on the next frame instead of racing the host's clock.

use super::*;
use crate::xfer::XferChunk;
use std::sync::atomic::{AtomicBool, Ordering};

const AGENT: Uuid = Uuid::from_u128(0x7335_0000_0000_0000_0000_0000_0000_0001);
const OTHER: Uuid = Uuid::from_u128(0x7335_0000_0000_0000_0000_0000_0000_0002);

const DEFAULT_THROTTLE: i64 = 18_500;
const DEFAULT_PING: i64 = 20;
const LAST_PACKET_BIT: u32 = 0x8000_0000;

/// The pattern both the fixture oracle and these tests fill files with, so
/// the replay can compare a slice by its bytes alone (the module's unit
/// tests use the same pattern).
fn file_bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

/// The `AvatarPacket::Xfer` chunks the feed holds, in queue order.
fn xfer_chunks(feed: &ViewerFeed) -> Vec<XferChunk> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Xfer(chunk) => Some(chunk),
            _ => None,
        })
        .collect()
}

/// Attach, log in and arrive, so the viewer's feed is the one the scene
/// sends to — the same rooted view the health tests use.
fn rooted(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of(&agent.as_u128().to_string()),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    seeds.store(true, Ordering::Release);
    frame.handshake_reply(agent, 0x7).unwrap();
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    reuse(frame, agent);
    wait_frames(frame, 2);
    feed
}

/// One op plus the frames it takes to land: the posts are applied on the
/// frame thread, so a read after this sees the module's answer.
fn settle(frame: &TerrainFrame) {
    wait_frames(frame, 2);
}

#[test]
fn the_request_walks_the_whole_file_out_through_the_feed() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = rooted(&frame, AGENT);
    frame.xfer_initialise().unwrap();
    let bytes = file_bytes(2_500);
    frame
        .xfer_add_file("terrain-ish".to_owned(), bytes.clone())
        .unwrap();
    settle(&frame);

    // The request itself: the default readings (task drip 18500, ping 20)
    // size the burst to one packet, so packet 0 goes out and nothing else
    // until the ack (269-273, the module's `StartSend`).
    frame
        .xfer_request(
            AGENT,
            100,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&feed);
    assert_eq!(chunks.len(), 1, "the start burst is one packet");
    let chunk = &chunks[0];
    assert_eq!(chunk.agent, AGENT);
    assert_eq!(chunk.xfer_id, 100);
    assert_eq!(chunk.packet, 0);
    assert_eq!(chunk.offset, 0);
    assert_eq!(chunk.len, 1_000);
    assert_eq!(chunk.total_len, 2_500);
    assert_eq!(chunk.data.as_ref(), bytes.as_slice());
    assert_eq!(
        chunk.payload(),
        [&2_500_u32.to_le_bytes(), &bytes[0..1_000]].concat(),
        "the first packet carries the total length"
    );

    // The ack walk: each ack sends the next packet, the last one carries
    // the high bit, and the repeat ack of it completes the transfer
    // (`AckPacket` 290-300, `SendPacket` 411-425).
    frame.xfer_confirm(100, 0).unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&feed);
    assert_eq!(chunks.len(), 1);
    assert_eq!(
        (chunks[0].packet, chunks[0].offset, chunks[0].len),
        (1, 1_000, 1_000)
    );
    assert_eq!(chunks[0].payload(), bytes[1_000..2_000].to_vec());

    frame.xfer_confirm(100, 1).unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&feed);
    assert_eq!(chunks.len(), 1);
    assert_eq!(
        (chunks[0].packet, chunks[0].offset, chunks[0].len),
        (2 | LAST_PACKET_BIT, 2_000, 500),
        "the last packet number carries the high bit"
    );
    assert_eq!(chunks[0].payload(), bytes[2_000..2_500].to_vec());

    // The repeat ack completes: `done()` runs, the transfer leaves the
    // table, and nothing goes out (444-448).
    frame.xfer_confirm(100, 2 | LAST_PACKET_BIT).unwrap();
    settle(&frame);
    assert!(xfer_chunks(&feed).is_empty(), "completion sends nothing");

    // And the next ack finds no transfer (294).
    frame.xfer_confirm(100, 2 | LAST_PACKET_BIT).unwrap();
    settle(&frame);
    assert!(
        xfer_chunks(&feed).is_empty(),
        "a gone transfer acks to nothing"
    );
}

#[test]
fn an_unknown_name_yields_no_chunks() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = rooted(&frame, AGENT);
    frame.xfer_initialise().unwrap();
    frame
        .xfer_add_file("terrain-ish".to_owned(), file_bytes(10))
        .unwrap();
    settle(&frame);

    // The warning path (286): nothing goes out, and the registered file is
    // untouched — a later request for the real name still walks.
    frame
        .xfer_request(
            AGENT,
            101,
            "ghost".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    assert!(xfer_chunks(&feed).is_empty(), "not found sends nothing");

    frame
        .xfer_request(
            AGENT,
            102,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&feed);
    assert_eq!(chunks.len(), 1, "the real name still walks");
    assert_eq!(chunks[0].xfer_id, 102);
}

#[test]
fn abort_ends_the_transfer_and_later_acks_are_unknown() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = rooted(&frame, AGENT);
    frame.xfer_initialise().unwrap();
    frame
        .xfer_add_file("terrain-ish".to_owned(), file_bytes(2_500))
        .unwrap();
    settle(&frame);
    frame
        .xfer_request(
            AGENT,
            110,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    assert_eq!(xfer_chunks(&feed).len(), 1, "the start packet");

    // `AbortXfer` (302-306) ends the transfer: nothing goes out, and the
    // ack that would have sent packet 1 finds no transfer.
    frame.xfer_abort(AGENT, 110).unwrap();
    settle(&frame);
    assert!(xfer_chunks(&feed).is_empty(), "abort sends nothing");

    frame.xfer_confirm(110, 0).unwrap();
    settle(&frame);
    assert!(
        xfer_chunks(&feed).is_empty(),
        "the aborted transfer acks to nothing"
    );
}

#[test]
fn the_frame_tick_resends_a_stalled_transfer_through_the_feed() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = rooted(&frame, AGENT);
    frame.xfer_initialise().unwrap();
    frame
        .xfer_add_file("terrain-ish".to_owned(), file_bytes(2_500))
        .unwrap();
    settle(&frame);
    frame
        .xfer_request(
            AGENT,
            120,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    // Drain the request's own start packet, so what arrives next can only
    // be the resend. Until the seam below, no sweep can run at all: the
    // pin's `Initialise` (70) holds the tick gate 30 s out, so every frame
    // so far found the module shut.
    let start = xfer_chunks(&feed);
    assert_eq!(start.len(), 1);

    // The resend is the pin's wall-clock work, and a test that waited it out
    // on the wall clock raced the host — the timing shape past reviews
    // rejected, and the loaded-host flake class this branch's found doc
    // records: the sweep needs the 750 ms tick gate (119) and the transfer's
    // own two seconds (`SendBurst`'s slack at 403 plus the clamped
    // five-ping timeout, 464-468) to pass while the frame thread runs. The
    // test-only seam shifts the reading the frame tick hands the module 60 s
    // forward instead — past the tick gate, past the 30 s first tick and
    // past the transfer's deadline at once, and short of the expiry sweep's
    // 330 s (71, 184) — so the very next frame runs the sweep and delivers
    // the resend. The two frames of `settle` are the whole wait; there is no
    // wall-clock budget to lose and no poll to race.
    frame.xfer_clock_shift(60_000).unwrap();
    settle(&frame);
    let resent = xfer_chunks(&feed);
    assert!(!resent.is_empty(), "the frame tick never drove the resend");

    // The seam makes the resend deterministic, so the frame path pins the
    // exact chunk list the pin's `checkTime`/`SendBurst` produce instead of a
    // floor a longer walk would also clear: `StartSend` leaves both walk
    // counters at -1 (386-387) and the request's burst is one packet, so
    // nothing has acked; `checkTime` re-bases the burst to the un-acked span
    // (476-477) and `SendBurst` (395-404) walks from `lastAckPacket + 1`
    // (397) — packet 0 first, carrying the total length, then packet 1. The
    // second `settle` frame adds nothing: a second sweep needs the 750 ms tick
    // gate (119) and the transfer's own deadline (403's slack plus the clamped
    // five-ping timeout, 464-468) to pass between the two frames, and the
    // frame interval is far shorter than either, so one sweep is the drain.
    let packets: Vec<(u32, usize)> = resent
        .iter()
        .map(|chunk| (chunk.packet & !LAST_PACKET_BIT, chunk.offset))
        .collect();
    assert_eq!(
        packets,
        vec![(0, 0), (1, 1_000)],
        "the frame tick's resend is exactly the un-acked span, packets 0 and 1"
    );

    // Every chunk rides the transfer's own id and agent and carries the file's
    // bytes at its offset, packet 0 prefixed with the total length.
    let bytes = file_bytes(2_500);
    for chunk in &resent {
        assert_eq!(chunk.xfer_id, 120, "the resend rides the transfer's own id");
        assert_eq!(chunk.agent, AGENT);
        let expected = if chunk.offset == 0 {
            [&2_500_u32.to_le_bytes(), &bytes[0..chunk.len]].concat()
        } else {
            bytes[chunk.offset..chunk.offset + chunk.len].to_vec()
        };
        assert_eq!(
            chunk.payload(),
            expected,
            "the resend carries the file's bytes at the chunk's offset"
        );
    }
}

#[test]
fn a_replaced_file_serves_the_new_bytes_through_the_feed() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = rooted(&frame, AGENT);
    frame.xfer_initialise().unwrap();
    let first = file_bytes(1_000);
    let second: Vec<u8> = (0..2_000).map(|i| (i % 199) as u8).collect();
    frame
        .xfer_add_file("terrain-ish".to_owned(), first)
        .unwrap();
    settle(&frame);
    // The same name again: the references go to 2 and the data is replaced
    // (160-165), so the viewer gets the new bytes under the old name.
    frame
        .xfer_add_file("terrain-ish".to_owned(), second.clone())
        .unwrap();
    settle(&frame);

    frame
        .xfer_request(
            AGENT,
            130,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&feed);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].total_len, 2_000, "the replacement's length");
    assert_eq!(chunks[0].len, 1_000);
    assert_eq!(chunks[0].data.as_ref(), second.as_slice());
    assert_eq!(
        chunks[0].payload(),
        [&2_000_u32.to_le_bytes(), &second[0..1_000]].concat(),
        "the replacement's bytes, not the first file's"
    );
}

#[test]
fn the_ack_of_one_viewer_feeds_the_transfer_owner_not_the_acker() {
    let frame = TerrainFrame::start_without_map().unwrap();
    let owner = rooted(&frame, AGENT);
    let acker = rooted(&frame, OTHER);
    frame.xfer_initialise().unwrap();
    frame
        .xfer_add_file("terrain-ish".to_owned(), file_bytes(2_500))
        .unwrap();
    settle(&frame);
    frame
        .xfer_request(
            AGENT,
            140,
            "terrain-ish".to_owned(),
            DEFAULT_THROTTLE,
            DEFAULT_PING,
        )
        .unwrap();
    settle(&frame);
    assert_eq!(xfer_chunks(&owner).len(), 1, "the owner's start packet");
    assert!(xfer_chunks(&acker).is_empty(), "the acker gets nothing");

    // `AckPacket` (290-300) takes the xfer id and the packet number and no
    // client at all: the ack of any viewer advances the transfer, and the
    // chunks ride the transfer's own `remoteClient` (318) — the owner's
    // feed, never the acker's.
    frame.xfer_confirm(140, 0).unwrap();
    settle(&frame);
    let chunks = xfer_chunks(&owner);
    assert_eq!(chunks.len(), 1, "the owner's feed carries the next packet");
    assert_eq!(chunks[0].packet, 1);
    assert_eq!(chunks[0].agent, AGENT);
    assert!(
        xfer_chunks(&acker).is_empty(),
        "the acker's feed stays empty"
    );
}
