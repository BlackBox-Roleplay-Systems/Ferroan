// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Circuit send-path regressions against the pinned C# socket capture.

use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

use ferroan_protocol::{build_packet, parse_packet};

const IMMEDIATE_ACK: &[u8] = include_bytes!("../../../fixtures/circuit/packet-ack.bin");
const ESTABLISHED_ACK: &[u8] =
    include_bytes!("../../../fixtures/circuit/packet-ack-established.bin");
const HANDSHAKE: &[u8] = include_bytes!("../../../fixtures/circuit/region-handshake.bin");
const LOGOUT: &[u8] = include_bytes!("../../../fixtures/circuit/logout-reply.bin");
const ARRIVAL: &[u8] = include_bytes!("../../../fixtures/arrival/agent-movement-complete.bin");

fn movement(expect: CircuitExpect, sequence: u32, acks: &[u32]) -> Vec<u8> {
    let mut message = CompleteAgentMovement::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.circuit_code = expect.circuit_code;
    wire(&message, sequence, acks)
}

#[tokio::test]
async fn land_packets_drain_while_the_reliable_window_has_room() {
    let config = ArrivalConfig {
        land: vec![
            crate::LandLayer {
                kind: 0x4c,
                data: b"patch-a".to_vec(),
            },
            crate::LandLayer {
                kind: 0x4c,
                data: b"patch-b".to_vec(),
            },
        ],
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    assert!(
        state.pending_land.is_empty(),
        "terrain waits for CompleteAgentMovement"
    );
    let expect = identity(Uuid::from_u128(1));
    let request = movement(expect, 1, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let bodies: Vec<(u8, Vec<u8>)> = sent
        .iter()
        .filter_map(|bytes| {
            let packet = parse_packet(bytes).ok()?;
            if packet.id != ferroan_protocol::msgs::LayerData::ID {
                return None;
            }
            let message = packet.decode::<ferroan_protocol::msgs::LayerData>().ok()?;
            Some((message.layer_id.type_, message.layer_data.data))
        })
        .collect();
    assert_eq!(
        bodies,
        vec![(0x4c, b"patch-a".to_vec()), (0x4c, b"patch-b".to_vec()),]
    );
    assert!(state.pending_land.is_empty());
}

fn overlay_chunk(sequence_id: i32, byte: u8) -> crate::ParcelOverlayChunk {
    crate::ParcelOverlayChunk {
        sequence_id,
        data: vec![byte; 8],
    }
}

fn overlay_message(sequence_id: i32, byte: u8) -> ferroan_protocol::msgs::ParcelOverlay {
    let mut message = ferroan_protocol::msgs::ParcelOverlay::default();
    message.parcel_data.sequence_id = sequence_id;
    message.parcel_data.data = vec![byte; 8];
    message
}

fn sample_land() -> ArrivalConfig {
    ArrivalConfig {
        overlay: vec![overlay_chunk(0, 0x11), overlay_chunk(1, 0x22)],
        land: vec![crate::LandLayer {
            kind: 0x4c,
            data: b"patch".to_vec(),
        }],
        ..ArrivalConfig::default()
    }
}

fn land_ids(bytes: &[Vec<u8>]) -> Vec<ferroan_protocol::MsgId> {
    bytes
        .iter()
        .filter_map(|packet| {
            let parsed = parse_packet(packet).ok()?;
            matches!(
                parsed.id,
                ferroan_protocol::msgs::ParcelOverlay::ID | ferroan_protocol::msgs::LayerData::ID
            )
            .then_some(parsed.id)
        })
        .collect()
}

async fn complete(state: &mut State, io: &FakeIo, expect: &CircuitExpect, sequence: u32) {
    let request = movement(*expect, sequence, &[]);
    state
        .handle(
            io,
            peer(),
            expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
}

/// Eligible completion queues the overlay ahead of staged terrain and drains
/// both on Land while the reliable window has room.
#[tokio::test]
async fn overlay_precedes_land_and_drains_through_the_reliable_window() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), sample_land());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    assert!(land_ids(&io.sent.lock().unwrap()).is_empty());
    assert!(state.pending_land.is_empty());
    complete(&mut state, &io, &expect, 1).await;
    let mut layer = ferroan_protocol::msgs::LayerData::default();
    layer.layer_id.type_ = 0x4c;
    layer.layer_data.data = b"patch".to_vec();
    let queued = [
        encode_payload(&overlay_message(0, 0x11)).unwrap().bytes,
        encode_payload(&overlay_message(1, 0x22)).unwrap().bytes,
        encode_payload(&layer).unwrap().bytes,
    ];
    let pending: Vec<_> = state
        .pending_land
        .iter()
        .map(|payload| payload.bytes.clone())
        .collect();
    assert_eq!(pending, queued);
    release_throttled(&mut state, &io).await;
    assert_eq!(
        land_ids(&io.sent.lock().unwrap()),
        vec![
            ferroan_protocol::msgs::ParcelOverlay::ID,
            ferroan_protocol::msgs::ParcelOverlay::ID,
            ferroan_protocol::msgs::LayerData::ID,
        ]
    );
    let sent = io.sent.lock().unwrap();
    let sequences: Vec<i32> = sent
        .iter()
        .filter_map(|bytes| {
            let packet = parse_packet(bytes).ok()?;
            if packet.id != ferroan_protocol::msgs::ParcelOverlay::ID {
                return None;
            }
            Some(
                packet
                    .decode::<ferroan_protocol::msgs::ParcelOverlay>()
                    .unwrap()
                    .parcel_data
                    .sequence_id,
            )
        })
        .collect();
    assert_eq!(sequences, vec![0, 1]);
}

/// A crossing update that teleport flags did not clear suppresses terrain and
/// the overlay. AgentMovementComplete still goes out.
#[tokio::test]
async fn a_crossing_update_suppresses_the_overlay() {
    let expect = identity(Uuid::from_u128(1));
    let mut config = sample_land();
    config.teleport_flags = 0;
    config.crossing_flags = 4;
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    assert!(state.pending_land.is_empty());
    assert!(land_ids(&io.sent.lock().unwrap()).is_empty());
    assert!(message_ids(&io).contains(&ferroan_protocol::msgs::AgentMovementComplete::ID));
    state.maintain(&io).await.unwrap();
    assert!(state.pending_land.is_empty());
}

/// Positive teleport flags clear the crossing update, so the pass is sent.
#[tokio::test]
async fn positive_teleport_flags_clear_a_crossing_update() {
    let expect = identity(Uuid::from_u128(1));
    let mut config = sample_land();
    config.crossing_flags = 4;
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    assert_eq!(state.pending_land.len(), 3);
}

/// A second CompleteAgentMovement does not send another arrival or overlay.
#[tokio::test]
async fn a_second_complete_movement_does_not_repeat_the_overlay() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), sample_land());
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    let queued = state.pending_land.len();
    complete(&mut state, &io, &expect, 2).await;
    assert_eq!(state.pending_land.len(), queued);
    let arrivals = message_ids(&io)
        .iter()
        .filter(|id| **id == ferroan_protocol::msgs::AgentMovementComplete::ID)
        .count();
    assert_eq!(arrivals, 1);
}

#[derive(Default)]
struct LandPass {
    flag: std::sync::atomic::AtomicBool,
}

impl crate::EntityUpdates for LandPass {
    fn has_updates(&self) -> bool {
        false
    }

    fn take_updates(&self, _: &mut crate::TaskBatch) {}

    fn take_avatar_packets(&self, _: usize) -> Vec<AvatarPacket> {
        Vec::new()
    }

    fn take_land_pass(&self) -> bool {
        self.flag.swap(false, Ordering::AcqRel)
    }
}

fn with_pass(flags: u32, pass: Arc<LandPass>) -> ArrivalConfig {
    ArrivalConfig {
        teleport_flags: flags,
        updates: Some(crate::EntityFeed {
            updates: pass,
            wake: Arc::new(Notify::new()),
        }),
        ..sample_land()
    }
}

/// Zero teleport flags append another copy when SendInitialData asks.
/// ViaLogin ignores that signal.
#[tokio::test]
async fn the_initial_data_gate_repeats_land_only_for_zero_teleport_flags() {
    let expect = identity(Uuid::from_u128(1));
    let pass = Arc::new(LandPass::default());
    let mut state = State::new(captured_config(), with_pass(0, Arc::clone(&pass)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;
    assert_eq!(land_ids(&io.sent.lock().unwrap()).len(), 3);
    pass.flag.store(true, Ordering::Release);
    state.advance_throttle(std::time::Duration::from_secs(1));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(land_ids(&io.sent.lock().unwrap()).len(), 6);

    let login = Arc::new(LandPass::default());
    let mut state = State::new(
        captured_config(),
        with_pass(crate::VIA_LOGIN, Arc::clone(&login)),
    );
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;
    login.flag.store(true, Ordering::Release);
    state.advance_throttle(std::time::Duration::from_secs(1));
    state.maintain(&io).await.unwrap();
    assert!(state.pending_land.is_empty());
    assert_eq!(land_ids(&io.sent.lock().unwrap()).len(), 3);
}

/// A feed that hands out one wind packet at a time, as the frame's wind
/// update does.
#[derive(Default)]
struct WindSource {
    packet: Mutex<Option<ferroan_scene::wind::WindPacket>>,
}

impl crate::EntityUpdates for WindSource {
    fn has_updates(&self) -> bool {
        false
    }

    fn take_updates(&self, _: &mut crate::TaskBatch) {}

    fn take_avatar_packets(&self, _: usize) -> Vec<AvatarPacket> {
        Vec::new()
    }

    fn take_wind(&self) -> Option<ferroan_scene::wind::WindPacket> {
        self.packet.lock().unwrap().take()
    }
}

fn wind_arrival(source: Arc<WindSource>) -> ArrivalConfig {
    ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..sample_land()
    }
}

/// The sent wind `LayerData`, decoded, in send order.
fn wind_layers(sent: &[Vec<u8>]) -> Vec<ferroan_protocol::IncomingPacket> {
    sent.iter()
        .filter_map(|packet| parse_packet(packet).ok())
        .filter(|packet| packet.id == ferroan_protocol::msgs::LayerData::ID)
        .filter(|packet| {
            packet
                .decode::<ferroan_protocol::msgs::LayerData>()
                .is_ok_and(|layer| layer.layer_id.type_ == 0x37)
        })
        .collect()
}

/// `SendWindData`'s packet: LayerData type 0x37, reliable and zero-coded,
/// on the wind bucket, and left in the retry window.
#[tokio::test]
async fn the_wind_packet_leaves_reliable_and_zero_coded() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(WindSource::default());
    let mut state = State::new(captured_config(), wind_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;

    // A body with zero runs, so zero-encoding is smaller and the flag stays.
    let mut data = vec![0x08u8, 0x01, 16, 0x37];
    data.extend_from_slice(&[0u8; 64]);
    source
        .packet
        .lock()
        .unwrap()
        .replace(ferroan_scene::wind::WindPacket {
            kind: 0x37,
            data: data.clone(),
        });
    state.maintain(&io).await.unwrap();
    for _ in 0..40 {
        if state.pending_wind.is_none() {
            break;
        }
        state.advance_throttle(std::time::Duration::from_millis(200));
        state.maintain(&io).await.unwrap();
    }
    assert!(
        state.pending_wind.is_none(),
        "the wind packet did not drain"
    );
    let wind = wind_layers(&io.sent.lock().unwrap());
    assert_eq!(wind.len(), 1);
    // The pin constructs the `LayerDataPacket` with a header carrying
    // `Reliable = true` (TerrainCompressor.cs 69) and `SendWindData` sets only
    // `Header.Zerocoded` (LLClientView.cs 1937), so the datagram leaves with
    // both flags and enters the retry window.
    assert!(wind[0].reliable());
    assert_ne!(wind[0].flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
    // It waits for its ack among the handshake's own reliable packets.
    assert!(
        state.unacked.payload(wind[0].sequence).is_some(),
        "a reliable wind packet waits for its ack"
    );
    let layer = wind[0]
        .decode::<ferroan_protocol::msgs::LayerData>()
        .unwrap();
    assert_eq!(layer.layer_data.data, data);
}

/// A wind update the viewer never acknowledges is resent, as the pin's
/// reliable wind packet is (`LLUDPServer.cs` 820–821 installs
/// `ResendUnacked` from the flag byte). An unreliable wind packet would leave
/// once and be gone.
#[tokio::test(start_paused = true)]
async fn a_lost_wind_update_is_resent_until_the_viewer_acks() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(WindSource::default());
    let mut state = State::new(captured_config(), wind_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    state.advance_throttle(Duration::from_secs(1));
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;

    let mut data = vec![0x08u8, 0x01, 16, 0x37];
    data.extend_from_slice(&[0u8; 64]);
    source
        .packet
        .lock()
        .unwrap()
        .replace(ferroan_scene::wind::WindPacket {
            kind: 0x37,
            data: data.clone(),
        });
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap().clone();
    let first = wind_layers(&sent);
    assert_eq!(first.len(), 1, "the wind packet did not leave");
    assert!(first[0].reliable());
    let sequence = first[0].sequence;
    assert!(
        state.unacked.payload(sequence).is_some(),
        "a reliable wind packet waits for its ack"
    );

    // The viewer acknowledges the handshake's own reliable packets and loses
    // the wind update, so the wind packet is the only one the resend pass can
    // take: the resend bucket carries one packet's credit under this config,
    // and the pass spends it on the lowest due sequence first.
    let acknowledged: Vec<u32> = sent
        .iter()
        .map(|bytes| parse_packet(bytes).unwrap())
        .filter(|packet| packet.reliable() && packet.sequence != sequence)
        .map(|packet| packet.sequence)
        .collect();
    assert!(
        !acknowledged.is_empty(),
        "the handshake left nothing to ack"
    );
    let ack = PacketAck {
        omitted_trailing_blocks: 0,
        packets: acknowledged
            .iter()
            .map(|id| packet_ack::Packets { id: *id })
            .collect(),
    };
    let request = wire(&ack, 99, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        state.unacked.len(),
        1,
        "only the lost wind update is left waiting"
    );
    io.sent.lock().unwrap().clear();

    // Past the resend deadline.
    tokio::time::advance(RESEND_AFTER + Duration::from_millis(20)).await;
    state.advance_throttle(Duration::from_secs(1));
    state.maintain(&io).await.unwrap();

    let resent = wind_layers(&io.sent.lock().unwrap());
    assert_eq!(resent.len(), 1, "the wind packet was not resent");
    assert_eq!(resent[0].sequence, sequence, "a resend keeps its sequence");
    assert_ne!(
        resent[0].flags & ferroan_protocol::PacketFlags::RESENT,
        0,
        "the resend must carry the resent flag"
    );
    assert!(resent[0].reliable());
    assert_ne!(
        resent[0].flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0
    );
    let layer = resent[0]
        .decode::<ferroan_protocol::msgs::LayerData>()
        .unwrap();
    assert_eq!(layer.layer_data.data, data);
}

/// A feed that hands out the terrain patches the frame's check produced for
/// this viewer, as the scene's viewer feed does.
#[derive(Default)]
struct TerrainSource {
    patches: Mutex<Vec<ferroan_scene::TerrainLayer>>,
}

impl crate::EntityUpdates for TerrainSource {
    fn has_updates(&self) -> bool {
        false
    }

    fn take_updates(&self, _: &mut crate::TaskBatch) {}

    fn take_avatar_packets(&self, _: usize) -> Vec<AvatarPacket> {
        Vec::new()
    }

    fn take_terrain_patches(&self, max: usize) -> Vec<ferroan_scene::TerrainLayer> {
        let mut patches = self.patches.lock().unwrap();
        let count = max.min(patches.len());
        patches.drain(..count).collect()
    }
}

fn terrain_arrival(source: Arc<TerrainSource>) -> ArrivalConfig {
    ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        // No arrival terrain: the patches under test are the frame's own.
        land: vec![],
        ..sample_land()
    }
}

/// The sent terrain `LayerData`, decoded, in send order.
fn terrain_layers(sent: &[Vec<u8>]) -> Vec<ferroan_protocol::IncomingPacket> {
    sent.iter()
        .filter_map(|packet| parse_packet(packet).ok())
        .filter(|packet| packet.id == ferroan_protocol::msgs::LayerData::ID)
        .filter(|packet| {
            packet
                .decode::<ferroan_protocol::msgs::LayerData>()
                .is_ok_and(|layer| layer.layer_id.type_ == 0x4c)
        })
        .collect()
}

/// The frame's terrain patches leave as plain reliable `LayerData` on the land
/// bucket (Q624): the legacy `SendToClients` (`TerrainModule.cs` 1126-1165)
/// sends one `SendLayerData` per changed patch, and the pin's terrain header
/// carries `MSG_RELIABLE` with "zero code is not as spec" (`LLClientView.cs`
/// 1783), so the packet waits for its ack like the arrival's own land packets
/// and is not zero-coded.
#[tokio::test]
async fn the_terrain_patches_leave_on_the_land_bucket_as_layer_data() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(TerrainSource::default());
    let mut state = State::new(captured_config(), terrain_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;

    source.patches.lock().unwrap().extend_from_slice(&[
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![0x08, 0x01, 16, 0x4c, 7, 7],
        },
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![1, 2, 3],
        },
    ]);
    state.maintain(&io).await.unwrap();
    for _ in 0..40 {
        if state.pending_land.is_empty() {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
        state.maintain(&io).await.unwrap();
    }
    assert!(
        state.pending_land.is_empty(),
        "the terrain patches did not drain"
    );
    let terrain = terrain_layers(&io.sent.lock().unwrap());
    assert_eq!(terrain.len(), 2, "one LayerData per patch, in order");
    for (index, expected) in [vec![0x08u8, 0x01, 16, 0x4c, 7, 7], vec![1u8, 2, 3]]
        .into_iter()
        .enumerate()
    {
        assert!(
            terrain[index].reliable(),
            "the land packet is reliable, as the pin's header carries"
        );
        assert_eq!(
            terrain[index].flags & ferroan_protocol::PacketFlags::ZEROCODED,
            0,
            "the land path stays plain: zero code is not as spec (1783)"
        );
        let layer = terrain[index]
            .decode::<ferroan_protocol::msgs::LayerData>()
            .unwrap();
        assert_eq!(layer.layer_id.type_, 0x4c);
        assert_eq!(layer.layer_data.data, expected);
    }
}

/// A viewer that stops acknowledging stalls the land bucket at `ACK_STALL`, the
/// same comparison `drain_land` sends on, so the frame's terrain patches stay in
/// the feed and `region.terrain-patches` is the bound that grows: moving them
/// onto `pending_land` now would pile a queue nothing drains. This is the
/// terrain half of the shape `take_avatar_packets` gives the avatar queue, and
/// dropping the transfer gate reddens it, because the patches would move to
/// `pending_land` and the feed would never fill. The window is filled past the
/// stall exactly as `a_full_reliable_window_holds_the_wind_update_to_the_same_bound`
/// fills it. `terrain_arrival` inherits `sample_land`'s two overlay chunks, and
/// the same stall holds them in `pending_land` (`drain_land` gated), so the test
/// reads `pending_land` against the count the arrival staged: the terrain gate
/// holds when that count does not grow and the feed is not drained.
#[tokio::test(start_paused = true)]
async fn a_stalled_window_leaves_terrain_patches_in_the_feed() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(TerrainSource::default());
    let mut state = State::new(captured_config(), terrain_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    for _ in 0..=ACK_STALL {
        state
            .send_payload(
                &io,
                peer(),
                Payload {
                    bytes: vec![0xff, 0xff, 0x00, 0x01, 1],
                    coding: Coding::Plain,
                    reliable: true,
                },
                true,
            )
            .await
            .unwrap();
    }
    io.sent.lock().unwrap().clear();
    complete(&mut state, &io, &expect, 1).await;
    assert!(
        state.unacked.len() > ACK_STALL,
        "the window is past the stall before the patches arrive: {}",
        state.unacked.len()
    );
    // The arrival's own overlay chunks, held in place by the same stall. The
    // terrain gate holds when this count does not grow after the patches arrive.
    let baseline = state.pending_land.len();

    // The frame's terrain patches arrive and the stalled bucket leaves them in
    // the feed: nothing moves onto `pending_land`, so nothing drains it either.
    source.patches.lock().unwrap().extend_from_slice(&[
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![0x08, 0x01, 16, 0x4c, 7, 7],
        },
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![1, 2, 3],
        },
    ]);
    // Mirror the overlay stall test: advance the throttle, then one maintain.
    state.advance_throttle(Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    assert!(
        state.unacked.len() > ACK_STALL,
        "the window is still past the stall after maintain: {}",
        state.unacked.len()
    );
    assert_eq!(
        state.pending_land.len(),
        baseline,
        "the stalled bucket neither sent its own packets nor gained the terrain patches"
    );
    assert_eq!(
        source.patches.lock().unwrap().len(),
        2,
        "the patches wait in the feed, where region.terrain-patches bounds them"
    );
    assert!(
        terrain_layers(&io.sent.lock().unwrap()).is_empty(),
        "a stalled feed sends no terrain patch"
    );
}

/// The land bucket's own window bounds what one pass moves, the cap
/// `take_avatar_packets` computes for the avatar outbox. With `pending_land`
/// already holding the whole reliable window there is no room left, so the
/// frame's terrain patches stay in the feed, where `region.terrain-patches`
/// bounds them, instead of joining a queue `drain_land` empties only as fast as
/// the acknowledgements and the LAND budget allow. Dropping the cap reddens
/// this: the two patches would leave the feed for `pending_land` behind the
/// window's own backlog. The test above is the other half of the same gate —
/// that one stalls the window so nothing moves, this one fills it so the room
/// is zero while the ack gate is still open.
#[tokio::test(start_paused = true)]
async fn a_full_land_window_leaves_terrain_patches_in_the_feed() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(TerrainSource::default());
    let mut state = State::new(captured_config(), terrain_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;
    assert!(
        state.unacked.len() <= ACK_STALL,
        "the ack gate is open, so the stall above is not what holds these: {}",
        state.unacked.len()
    );

    // Fill the window the patches would join. The arrival's own overlay chunks
    // ride in it, so the fill is what is left under `MAX_UNACKED`.
    for _ in state.pending_land.len()..MAX_UNACKED {
        state.pending_land.push_back(Payload {
            bytes: vec![0xff, 0xff, 0x00, 0x01, 1],
            coding: Coding::Plain,
            reliable: true,
        });
    }
    assert_eq!(
        state.pending_land.len(),
        MAX_UNACKED,
        "the land bucket holds the whole reliable window"
    );
    source.patches.lock().unwrap().extend_from_slice(&[
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![0x08, 0x01, 16, 0x4c, 7, 7],
        },
        ferroan_scene::TerrainLayer {
            kind: 0x4c,
            data: vec![1, 2, 3],
        },
    ]);

    state.advance_throttle(Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    assert_eq!(
        source.patches.lock().unwrap().len(),
        2,
        "the pass found no room and left both patches in the feed"
    );
}

/// The wind bucket gates the wind packet, not the land one: a dry wind bucket
/// holds the packet and refilling time lets it leave.
#[tokio::test]
async fn the_wind_bucket_gates_the_wind_packet() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(WindSource::default());
    let mut state = State::new(captured_config(), wind_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;

    // One spend past the credit dries the wind bucket.
    assert!(
        state
            .throttle
            .try_spend(WIND, 100_000, state.throttle_clock.now_secs())
    );
    source
        .packet
        .lock()
        .unwrap()
        .replace(ferroan_scene::wind::WindPacket {
            kind: 0x37,
            data: vec![0x08, 0x01, 16, 0x37],
        });
    state.maintain(&io).await.unwrap();
    assert!(
        state.pending_wind.is_some(),
        "a dry wind bucket must hold the packet"
    );
    for _ in 0..200 {
        if state.pending_wind.is_none() {
            break;
        }
        state.advance_throttle(std::time::Duration::from_secs(1));
        state.maintain(&io).await.unwrap();
    }
    assert!(state.pending_wind.is_none(), "the bucket never refilled");
    assert_eq!(wind_layers(&io.sent.lock().unwrap()).len(), 1);
}

/// The wind update waits on the same reliable-window stall as the overlay, at
/// the same bound. `drain_wind`'s `unacked.len() <= ACK_STALL` is the land loop's
/// comparison (circuit.rs 1433 against 1370), so a `<` there would hold a wind
/// update at exactly the bound where the land path lets its overlay through, and
/// neither wind test would notice: both run with a window the handshake leaves
/// under the stall. This one fills the window past the stall, holds the update,
/// then acknowledges the lowest sequences until the window holds exactly
/// `ACK_STALL` and the update leaves - the boundary the comparison is written
/// with. `a_full_reliable_window_holds_the_overlay` is the land half of the same
/// shape and does not reach the boundary either.
#[tokio::test(start_paused = true)]
async fn a_full_reliable_window_holds_the_wind_update_to_the_same_bound() {
    let expect = identity(Uuid::from_u128(1));
    let source = Arc::new(WindSource::default());
    let mut state = State::new(captured_config(), wind_arrival(Arc::clone(&source)));
    state.peer = Some(peer());
    let io = FakeIo::default();
    for _ in 0..=ACK_STALL {
        state
            .send_payload(
                &io,
                peer(),
                Payload {
                    bytes: vec![0xff, 0xff, 0x00, 0x01, 1],
                    coding: Coding::Plain,
                    reliable: true,
                },
                true,
            )
            .await
            .unwrap();
    }
    io.sent.lock().unwrap().clear();
    complete(&mut state, &io, &expect, 1).await;
    assert!(
        state.unacked.len() > ACK_STALL,
        "the window is past the stall before the update arrives: {}",
        state.unacked.len()
    );

    // The frame's wind update arrives and the stall holds it.
    let mut data = vec![0x08u8, 0x01, 16, 0x37];
    data.extend_from_slice(&[0u8; 64]);
    source
        .packet
        .lock()
        .unwrap()
        .replace(ferroan_scene::wind::WindPacket {
            kind: 0x37,
            data: data.clone(),
        });
    state.maintain(&io).await.unwrap();
    assert!(state.pending_wind.is_some(), "the update is queued");
    state.advance_throttle(Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    assert!(
        state.pending_wind.is_some(),
        "the stall holds a queued wind update"
    );
    assert!(
        wind_layers(&io.sent.lock().unwrap()).is_empty(),
        "a stalled wind update does not leave"
    );

    // Acknowledge the lowest sequences until the window holds exactly the bound.
    // The fillers own the first `ACK_STALL + 1` sequences and the handshake's own
    // reliable packets come after them, so `1..=need` are all in the window; an
    // absent sequence is a no-op in `acknowledge` either way.
    let need = (state.unacked.len() - ACK_STALL) as u32;
    state.unacked.acknowledge(1..=need);
    assert_eq!(
        state.unacked.len(),
        ACK_STALL,
        "the window is at the bound, not past it"
    );

    // At exactly the bound the update leaves. The release is observed at
    // `drain_wind` itself rather than through `maintain`, because `maintain`
    // drains Land before Wind (circuit.rs 1182 ahead of 1184) and the handshake
    // leaves land packets queued: the first of them takes the last slot, the
    // window goes back past the bound, and the wind update is held for reasons
    // that have nothing to do with its own comparison. A `<` in `drain_wind`
    // holds it here, and this assertion is the one that goes red.
    state.advance_throttle(Duration::from_secs(1));
    state.drain_wind(&io, peer()).await.unwrap();
    assert!(
        state.pending_wind.is_none(),
        "the wind update leaves at exactly ACK_STALL, with the window at {}",
        state.unacked.len()
    );
    let wind = wind_layers(&io.sent.lock().unwrap());
    assert_eq!(wind.len(), 1, "one wind update left the circuit");
    assert!(wind[0].reliable(), "it leaves reliable, like the pin's");
    assert!(
        state.unacked.payload(wind[0].sequence).is_some(),
        "and it waits for its ack in the window it just left through"
    );
}

/// The overlay waits on Land with the same reliable-window stall as terrain.
#[tokio::test(start_paused = true)]
async fn a_full_reliable_window_holds_the_overlay() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), sample_land());
    state.peer = Some(peer());
    let io = FakeIo::default();
    for _ in 0..=ACK_STALL {
        state
            .send_payload(
                &io,
                peer(),
                Payload {
                    bytes: vec![0xff, 0xff, 0x00, 0x01, 1],
                    coding: Coding::Plain,
                    reliable: true,
                },
                true,
            )
            .await
            .unwrap();
    }
    io.sent.lock().unwrap().clear();
    complete(&mut state, &io, &expect, 1).await;
    assert_eq!(state.pending_land.len(), 3);
    state.advance_throttle(std::time::Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    assert_eq!(state.pending_land.len(), 3);
    assert!(land_ids(&io.sent.lock().unwrap()).is_empty());
    state.unacked.acknowledge(1..=10);
    release_throttled(&mut state, &io).await;
    assert!(state.pending_land.is_empty());
    assert_eq!(land_ids(&io.sent.lock().unwrap()).len(), 3);
}

fn teleport_request(
    expect: CircuitExpect,
    handle: u64,
    position: [f32; 3],
    sequence: u32,
) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::TeleportLocationRequest::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.info.region_handle = handle;
    message.info.position = position.into();
    message.info.look_at = [1.0, 0.0, 0.0].into();
    wire(&message, sequence, &[])
}

fn seated_teleport(region: crate::teleport::TeleportRegion) -> (State, CircuitExpect, FakeIo) {
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(region),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    (state, expect, FakeIo::default())
}

async fn handle_packet(state: &mut State, io: &FakeIo, expect: &CircuitExpect, request: &[u8]) {
    state
        .handle(
            io,
            peer(),
            expect,
            &parse_packet(request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
}

/// A `TeleportLureRequest` (71) on the wire. The two ids ride because the
/// packet has them and the pin reads them without checking them; no decision
/// here turns on either. `lure_id` and `teleport_flags` are the packet's whole
/// payload beside them, so a caller can name either.
fn lure_request(agent: Uuid, session: Uuid, lure_id: Uuid, flags: u32, sequence: u32) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::TeleportLureRequest::default();
    message.info.agent_id = agent;
    message.info.session_id = session;
    message.info.lure_id = lure_id;
    message.info.teleport_flags = flags;
    wire(&message, sequence, &[])
}

/// The lure the pin's own oracle builds: `fixtures/parcel-id/cases.txt`
/// `lure x=4 y=8 z=2`, `Util.BuildFakeParcelID(ulong, uint, uint, uint)`
/// (`Util.cs` 2497-2507) over the fixture's first region handle.
fn lure_id() -> Uuid {
    Uuid::parse_str("00000100-0000-0100-0400-020008000000").unwrap()
}

/// One recorded post: the agent the circuit's own endpoint holds, and the call
/// the frame's arm made for it. Under a name because `clippy::type_complexity`
/// refuses the nested tuple a helper's return carries, the way
/// `frame/tests/targets_replay.rs` 220-232 does for its own.
type LurePost = (Uuid, SceneCall);

/// A seated state whose every post is recorded with the agent it was posted
/// for, for the lure's two tests. The agent is recorded because the pin's
/// handler reads the caller off the client and not off the packet, so the pair
/// is what the arm decides.
fn lure_recorder() -> (State, FakeIo, Arc<Mutex<Vec<LurePost>>>) {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    (state, FakeIo::default(), seen)
}

/// Q863: the packet reaches the region's post with the lure id and the teleport
/// flags the viewer sent, and nothing else. The pin's
/// `HandleTeleportLureRequest` (`LLClientView.cs` 12280-12287) raises
/// `OnTeleportLureRequest` with those two and returns, and
/// `LureModule.OnTeleportLureRequest` (192-201) parses the id and calls
/// `Scene.RequestTeleportLocation`; the frame owns both halves, so the post is
/// the whole of what the circuit does with the packet.
///
/// The lure id is the pin's own fake parcel id — `fixtures/parcel-id/cases.txt`
/// `lure x=4 y=8 z=2`, built by `Util.BuildFakeParcelID(ulong, uint, uint, uint)`
/// (`Util.cs` 2497-2507) over the fixture's first handle — so the value that
/// crosses this door is the one the luring region packs, and the frame's read
/// of it is `land_id.rs`'s five-argument parse.
#[tokio::test]
async fn a_teleport_lure_request_posts_the_lure_id_and_its_flags() {
    let expect = identity(Uuid::from_u128(1));
    let (mut state, io, seen) = lure_recorder();
    let request = lure_request(
        expect.agent_id,
        expect.session_id,
        lure_id(),
        0x0000_020a,
        7,
    );
    handle_packet(&mut state, &io, &expect, &request).await;
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [
            (
                posted_agent,
                SceneCall::TeleportLureRequest {
                    lure_id: posted,
                    flags,
                },
            ),
        ] => {
            assert_eq!(*posted_agent, expect.agent_id);
            assert_eq!(*posted, lure_id());
            assert_eq!(*flags, 0x0000_020a);
        }
        other => panic!("expected the lure request, got {other:?}"),
    }
}

/// The packet is **not** identity-checked, and the test says so in the pin's
/// direction. `LLUDPServer.cs` 1327-1331 validates a packet only
/// `if (packet.NeedValidateIDs)`, `TeleportLureRequestPacket`'s constructor
/// leaves that false (OpenMetaverse `_Packets_.cs` 10682, confirmed against the
/// 1.2.9 assembly), and `HandleTeleportLureRequest` (12280-12287) compares
/// neither id before it raises the event — so a request whose embedded `Info`
/// ids belong to somebody else still posts, for the agent the circuit's own
/// endpoint holds. The manager ruled this on 28 December 2026: Ferroan drops a
/// packet for a wrong agent or session id only where the pinned packet sets
/// `NeedValidateIDs` or the pin's handler compares the ids itself, and this
/// packet does neither.
///
/// The three cases are the three mismatches, and each asserts the post happens
/// with the circuit's agent and not the packet's: an arm that compares the pair
/// again posts nothing here and reddens, and one that posted the embedded agent
/// would move a presence the packet never named.
#[tokio::test]
async fn a_teleport_lure_request_posts_for_the_circuits_agent_whatever_the_embedded_ids_say() {
    let expect = identity(Uuid::from_u128(1));
    let wrong_agent = Uuid::from_u128(2);
    let wrong_session = Uuid::from_u128(3);
    for (agent, session) in [
        (expect.agent_id, wrong_session),
        (wrong_agent, expect.session_id),
        (wrong_agent, wrong_session),
    ] {
        let (mut state, io, seen) = lure_recorder();
        let request = lure_request(agent, session, lure_id(), 0, 7);
        handle_packet(&mut state, &io, &expect, &request).await;
        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        match seen.as_slice() {
            [
                (
                    posted_agent,
                    SceneCall::TeleportLureRequest {
                        lure_id: posted, ..
                    },
                ),
            ] => {
                assert_eq!(
                    *posted_agent, expect.agent_id,
                    "posted for agent {posted_agent}, not the circuit's, for packet agent {agent}, session {session}"
                );
                assert_eq!(*posted, lure_id());
            }
            other => panic!(
                "expected the lure request for agent {agent}, session {session}, got {other:?}"
            ),
        }
    }
}

fn stored_pose(position: [f32; 3]) -> LoginPose {
    LoginPose {
        position,
        rotation: LOGIN_ROTATION,
        velocity: [0.0, 0.0, 0.0],
        control_flags: 0,
        draw_distance: LOGIN_DRAW_DISTANCE,
    }
}

fn recording_scene(store: Arc<Mutex<HashMap<Uuid, [f32; 3]>>>) -> LoginScene {
    Arc::new(move |agent, call| {
        let mut poses = store.lock().unwrap_or_else(|poison| poison.into_inner());
        let result: crate::circuit::SceneResult = match call {
            SceneCall::Pose(pose, _) => {
                poses.insert(agent, pose.position);
                Ok(SceneReply::Pose(pose))
            }
            SceneCall::Complete(crate::return_hop::ReturnPose { position, .. }) => {
                poses.insert(agent, position);
                Ok(SceneReply::Pose(stored_pose(position)))
            }
            SceneCall::TeleportLureRequest { .. } => Ok(SceneReply::Applied),
            SceneCall::Teleport(request) => {
                poses.insert(agent, request.position);
                Ok(SceneReply::Moved(SceneMove {
                    position: request.position,
                    look_at: request.look_at,
                    flags: request.flags,
                }))
            }
            SceneCall::AgentUpdate(_)
            | SceneCall::InventoryOffer(_)
            | SceneCall::InventoryResponse(_)
            | SceneCall::InventoryMove(_)
            | SceneCall::InventoryRemove(_)
            | SceneCall::AlwaysRun(_)
            | SceneCall::InTransit(_)
            | SceneCall::AgentAnimation(_)
            | SceneCall::SetAppearance(_)
            | SceneCall::HandshakeReply(_)
            | SceneCall::InitialLand
            | SceneCall::ParcelRequest(_)
            | SceneCall::PropertiesFamily { .. }
            | SceneCall::ObjectSelect(_)
            | SceneCall::DeRezDelete { .. }
            | SceneCall::DeRezTake { .. }
            | SceneCall::Objects(_)
            | SceneCall::ObjectAdd(_)
            | SceneCall::RezObject(_)
            | SceneCall::ObjectName(_)
            | SceneCall::ObjectDescription(_)
            | SceneCall::ObjectSaleInfo(_)
            | SceneCall::ObjectBuy { .. }
            | SceneCall::ParcelPropertiesUpdate { .. }
            | SceneCall::ParcelSetOtherCleanTime { .. }
            | SceneCall::ParcelDwellRequest { .. }
            | SceneCall::ParcelDivide { .. }
            | SceneCall::ParcelJoin { .. }
            | SceneCall::ParcelInfoRequest(_)
            | SceneCall::ParcelReturnObjects { .. }
            | SceneCall::ParcelRelease { .. }
            | SceneCall::ParcelReclaim { .. }
            | SceneCall::ParcelDeedToGroup { .. }
            | SceneCall::ParcelAccessRequest { .. }
            | SceneCall::ParcelAccessUpdate { .. }
            | SceneCall::ParcelBuyPass { .. }
            | SceneCall::SetHome { .. }
            | SceneCall::ModifyTerrain(_)
            | SceneCall::ParcelSelectObjects { .. }
            | SceneCall::ParcelGodForceOwner { .. }
            | SceneCall::ParcelGodMark { .. }
            | SceneCall::ParcelObjectOwners { .. }
            | SceneCall::RezSingleAttachmentFromInv(_, _)
            | SceneCall::RezMultipleAttachmentsFromInv(_)
            | SceneCall::ParcelFreeze { .. }
            | SceneCall::ParcelEject { .. }
            | SceneCall::ObjectAttach { .. }
            | SceneCall::ObjectDeselect(_)
            | SceneCall::ObjectDrop(_)
            | SceneCall::ObjectDetach(_)
            | SceneCall::DetachAttachmentIntoInv(_)
            | SceneCall::MultipleObjectUpdate(_)
            | SceneCall::PrimAppearance(_)
            | SceneCall::PrimFlags(_)
            | SceneCall::PrimPermissions(_)
            | SceneCall::ObjectLink { .. }
            | SceneCall::ObjectDelink(_)
            | SceneCall::ObjectGrab { .. }
            | SceneCall::ObjectGrabUpdate { .. }
            | SceneCall::ObjectDeGrab { .. }
            | SceneCall::ObjectSpinStart { .. }
            | SceneCall::ObjectSpinUpdate { .. }
            | SceneCall::ObjectSpinStop { .. }
            | SceneCall::EconomyDataRequest
            | SceneCall::MoneyBalance { .. }
            | SceneCall::RequestPayPrice { .. }
            | SceneCall::SitRequest { .. }
            | SceneCall::AgentSit
            | SceneCall::ObjectDuplicate { .. }
            | SceneCall::ObjectOwner { .. }
            | SceneCall::ParcelBuy(_)
            | SceneCall::SetRegionInfo(_)
            | SceneCall::SetTerrainTextures(_)
            | SceneCall::SetTerrainHeights(_)
            | SceneCall::SetRegionTerrain(_)
            | SceneCall::RefreshMapVisibility
            | SceneCall::ChangeEstateCovenant(_)
            | SceneCall::EstateCovenantRequest
            | SceneCall::RequestRegionInfo
            // Q858's god toggle is a post with no answer too: the pin's
            // delegate returns void and the viewer's reply is the (258)
            // the frame puts on this client's feed.
            | SceneCall::RequestGodlikePowers { .. }
            | SceneCall::SetRegionDebug(_)
            | SceneCall::CommitEstateTerrainTexture
            | SceneCall::EstateAccessDelta(_)
            | SceneCall::EstateExperienceDelta(..)
            | SceneCall::BakeTerrain
            | SceneCall::RequestTerrain(_)
            | SceneCall::UploadTerrain(_)
            | SceneCall::SoundTrigger { .. }
            | SceneCall::EstateInfoRequest { .. }
            | SceneCall::SimulatorBlueBox(_)
            | SceneCall::EstateBlueBox(_)
            | SceneCall::XferRequest { .. }
            | SceneCall::XferConfirm { .. }
            | SceneCall::XferAbort { .. }
            | SceneCall::XferUploadPacket { .. }
            // Q856's task-inventory request is a post with no answer too: the
            // reply is a `ReplyTaskInventory` packet the region sends to the
            // viewer that asked, and it comes back on the feed.
            | SceneCall::RequestTaskInventory { .. }
            // Q897's `RezScript` is a post with no answer too: the pin's
            // delegate returns void (`Scene.Inventory.cs` 2575-2585) and what
            // the viewer sees is the `SendPropertiesToClient` (2584) for the
            // part the script landed on, which the region puts on this
            // client's feed.
            | SceneCall::RezScript(_)
            // Q809's permission answer is a post with no answer, like the five
            // above it.
            | SceneCall::ScriptAnswer { .. }
            // Q753's group chat session dialogs are posts too: the module
            // answers them on the event queue, not with a scene reply.
            | SceneCall::GroupChat(_)
            | SceneCall::EstateChangeInfo(_)
            // Q726's estate commands answer `Applied` too: the restart is the
            // pin's void delegate, and the home and kick raises answer Applied
            // whether the gate refused or the raise ran.
            | SceneCall::EstateRestart(_)
            | SceneCall::EstateTeleportHomeOne { .. }
            | SceneCall::EstateTeleportHomeAll
            // Q743's telehub is a post with no answer either: the (260) word's
            // reply is a `TelehubInfo` packet the region sends to the viewer, and
            // the circuit's answer is `Applied` whatever the command did
            // (`ferroan_region::telehub::estate_telehub`).
            | SceneCall::Telehub(_) => Ok(SceneReply::Applied),
            SceneCall::Departure => Ok(SceneReply::Departure(crate::circuit::SceneDeparture {
                flying: false,
                pose: crate::source_hop::HopPose::default(),
                attachments: Vec::new(),
            })),
            SceneCall::Arrive(pose, _) => {
                let position = *poses.entry(agent).or_insert(pose.position);
                Ok(SceneReply::Pose(stored_pose(position)))
            }
            SceneCall::AgentDataUpdateRequest => Ok(SceneReply::Missing),
            // The four groups-module requests (Q758). This scene records poses
            // and holds no group row, so it answers the way the region's own
            // bridge answers with the groups module off: no record, no reply.
            SceneCall::ActivateGroup(_)
            | SceneCall::GroupNames(_)
            | SceneCall::GroupTitles(_)
            | SceneCall::GroupProfile(_) => Ok(SceneReply::Missing),
            // Q866's five group finance and vote requests answer Missing too:
            // the pin's five handlers invoke events no module subscribes at
            // Pin10, and this stub answers them the way the region's own arm
            // does — no record, no reply.
            SceneCall::GroupAccountSummary(_)
            | SceneCall::GroupAccountDetails { .. }
            | SceneCall::GroupAccountTransactions { .. }
            | SceneCall::GroupActiveProposals { .. }
            | SceneCall::GroupVoteHistory { .. } => Ok(SceneReply::Missing),
            // Q860's (261) generic messages are answered by the profiles module
            // and not by a scene, so this stub answers them the way the region's
            // own bridge answers with the connector unregistered.
            SceneCall::GenericMessage { .. } => Ok(SceneReply::Missing),
            // The circuit posts the title it took off the activate's answer to
            // the frame (Q758), and a post with no answer reads as `Applied`.
            SceneCall::GroupTitle(_) => Ok(SceneReply::Applied),
            // Q862's `GenericMessage` door posts a presence query this stub has no
            // connector for, so it answers with nothing — the shape a region whose
            // presence module is off answers with.
            SceneCall::RequestOnlineNotification(_) => Ok(SceneReply::Missing),
            SceneCall::Read => Ok(poses
                .get(&agent)
                .copied()
                .map_or(SceneReply::Missing, |position| {
                    SceneReply::Pose(stored_pose(position))
                })),
            // Q836's viewer chat answers the poses this stub holds; its listen
            // half is the frame's and not a scene's, so the stub answers the
            // same map either way.
            SceneCall::Places(ids) | SceneCall::ViewerChat(_, ids) => {
                let places = ids
                    .into_iter()
                    .filter_map(|id| poses.get(&id).copied().map(|position| (id, position)))
                    .collect();
                Ok(SceneReply::Places(places))
            }
            // Q846's three script-control calls are one post and no answer, so
            // the stub gives the applied reply the region's own `queued` gives
            // a post that took.
            SceneCall::GetScriptRunning { .. }
            | SceneCall::SetScriptRunning { .. }
            | SceneCall::ScriptReset { .. } => Ok(SceneReply::Applied),
        };
        result.into()
    })
}

async fn release_throttled(state: &mut State, io: &FakeIo) {
    for _ in 0..40 {
        if state.pending_land.is_empty() && state.pending_task.is_empty() {
            return;
        }
        state.advance_throttle(std::time::Duration::from_millis(200));
        state.maintain(io).await.unwrap();
    }
    panic!("queued land or task did not drain");
}

/// `AgentDataUpdateRequest` (386) answers on the task outbox with one
/// reliable, zero-coded `AgentDataUpdate` (387) built from the scene's
/// answer, the way `GroupsModule.SendDataUpdate` copies the membership.
#[tokio::test(start_paused = true)]
async fn an_agent_data_update_request_queues_the_scenes_active_group() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(Arc::new(|_agent, call| {
        let SceneCall::AgentDataUpdateRequest = call else {
            panic!("expected an agent data update request")
        };
        let result: crate::circuit::SceneResult = Ok(SceneReply::AgentDataUpdate(
            crate::circuit::SceneAgentData {
                first_name: "Chat".to_string(),
                last_name: "Bot".to_string(),
                group_title: "Member".to_string(),
                group_name: "East".to_string(),
                active_group_id: Uuid::from_u128(0x0a),
                group_powers: 33554440,
            },
        ));
        result.into()
    }));
    let (tx, mut rx) = mpsc::channel(MAX_GROUP_UPDATES);
    state.group = Some(GroupUpdates {
        tx,
        inflight: Arc::new(AtomicUsize::new(0)),
    });
    let io = FakeIo::default();
    let mut request = AgentDataUpdateRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    handle_packet(&mut state, &io, &expect, &wire(&request, 2, &[])).await;
    // The bridge runs on a spawned task; its answer arrives on the channel the
    // serve loop reads. Under a paused clock `recv` yields to the task, which
    // resolves without touching time.
    let data = rx.recv().await.expect("the bridge answered");
    state.send_agent_data_update(&expect, data).unwrap();
    assert_eq!(state.pending_task.len(), 1);
    state.advance_throttle(Duration::from_secs(600));
    release_throttled(&mut state, &io).await;
    let packets: Vec<_> = io
        .sent
        .lock()
        .unwrap()
        .iter()
        .map(|bytes| parse_packet(bytes).unwrap())
        .filter(|packet| packet.id == AgentDataUpdate::ID)
        .collect();
    assert_eq!(packets.len(), 1, "{:?}", packets.len());
    let packet = &packets[0];
    assert!(packet.reliable());
    assert_ne!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
    let data = &packet.decode::<AgentDataUpdate>().unwrap().agent_data;
    assert_eq!(data.agent_id, expect.agent_id);
    assert_eq!(data.first_name, b"Chat\0");
    assert_eq!(data.last_name, b"Bot\0");
    assert_eq!(data.group_title, b"Member\0");
    assert_eq!(data.group_name, b"East\0");
    assert_eq!(data.active_group_id, Uuid::from_u128(0x0a));
    assert_eq!(data.group_powers, 33554440);
}

/// The same-agent guard of `GroupsModule.cs` 310–321: a request naming
/// another agent is ignored even when it reaches the arm.
#[tokio::test(start_paused = true)]
async fn an_agent_data_update_request_for_another_agent_is_ignored() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(Arc::new(|_agent, _call| {
        let result: crate::circuit::SceneResult = Ok(SceneReply::AgentDataUpdate(
            crate::circuit::SceneAgentData {
                first_name: "Chat".to_string(),
                last_name: "Bot".to_string(),
                group_title: "Member".to_string(),
                group_name: "East".to_string(),
                active_group_id: Uuid::from_u128(0x0a),
                group_powers: 33554440,
            },
        ));
        result.into()
    }));
    let mut request = AgentDataUpdateRequest::default();
    request.agent_data.agent_id = Uuid::from_u128(3);
    request.agent_data.session_id = Uuid::from_u128(4);
    state.request_agent_data_update(&expect, &request).unwrap();
    assert!(state.pending_task.is_empty());
}

/// Past `client.group-updates` bridges in flight a 386 is dropped with a
/// readout: every bridge waits on a scene that never answers, and the ninth
/// request finds the counter at the cap. C#'s async job queue drops past its
/// own bound the same way (`JobEngine.cs` 182–215).
#[tokio::test(start_paused = true)]
async fn agent_data_update_requests_past_the_bound_are_dropped() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(Arc::new(|_agent, _call| {
        SceneAnswer::wait(std::future::pending::<crate::circuit::SceneResult>())
    }));
    let (tx, mut rx) = mpsc::channel(MAX_GROUP_UPDATES);
    state.group = Some(GroupUpdates {
        tx,
        inflight: Arc::new(AtomicUsize::new(0)),
    });
    let io = FakeIo::default();
    let mut request = AgentDataUpdateRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    let before = limit_hits(ferroan_diag::CLIENT_GROUP_UPDATES, "drop");
    for sequence in 2..=2 + MAX_GROUP_UPDATES as u32 {
        // Each request carries a fresh sequence: the serve loop drops a
        // repeated reliable sequence as a resend before dispatch, so a
        // reused sequence would arm only the first bridge.
        handle_packet(&mut state, &io, &expect, &wire(&request, sequence, &[])).await;
    }
    assert_eq!(
        state
            .group
            .as_ref()
            .expect("the test armed the bridge")
            .inflight
            .load(Ordering::Acquire),
        MAX_GROUP_UPDATES,
        "the request past the cap was not dropped"
    );
    assert_eq!(
        limit_hits(ferroan_diag::CLIENT_GROUP_UPDATES, "drop") - before,
        1,
        "the dropped request left no readout"
    );
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    assert!(state.pending_task.is_empty());
}

/// A `login_scene` that records every post and answers applied. Both wear
/// packets get applied because neither answer reaches the viewer: 9385 and 9399
/// each invoke the module's event and drop its return, so the circuit's whole
/// contribution is the post and this records what was posted.
fn wear_recorder(posted: Arc<Mutex<Vec<SceneCall>>>) -> LoginScene {
    Arc::new(move |_agent, call| {
        posted
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        let result: crate::circuit::SceneResult = Ok(SceneReply::Applied);
        result.into()
    })
}

/// One `ObjectData` block of a 396: the item id and the point, which are the
/// only two fields 9396–9397 pairs into the list.
fn wear_block(
    item: Uuid,
    point: u8,
) -> ferroan_protocol::msgs::rez_multiple_attachments_from_inv::ObjectData {
    ferroan_protocol::msgs::rez_multiple_attachments_from_inv::ObjectData {
        item_id: item,
        attachment_pt: point,
        ..Default::default()
    }
}

/// Packet 395 through the shipped arm (Q571e1). The arm decodes and posts the
/// two `ObjectData` fields `HandlerRezSingleAttachmentFromInv` (9382–9387)
/// reads, and the point travels raw: `0x80` is the append bit and 796–797
/// splits it on the frame's side of D39, so an arm that masked it here would
/// hand the module a point the pin's never saw and the frame would split a bit
/// already gone.
#[tokio::test(start_paused = true)]
async fn a_single_rez_attachment_packet_posts_the_item_and_the_raw_point() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    state.login_scene = Some(wear_recorder(Arc::clone(&posted)));

    let item = Uuid::from_u128(0xb2);
    let mut request = ferroan_protocol::msgs::RezSingleAttachmentFromInv::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.object_data.item_id = item;
    // Point 5 with the append bit on. `APPEND_BIT` is `0x80` and `POINT_MASK`
    // `0x7f`, and the split between them is 796–797's and not this arm's.
    request.object_data.attachment_pt = 0x85;

    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &wire(&request, 2, &[])).await;

    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "9385 invokes once and drops, so one post");
    let SceneCall::RezSingleAttachmentFromInv(posted_item, posted_point) = &calls[0] else {
        panic!("expected the single wear post, got {:#?}", calls[0]);
    };
    assert_eq!(*posted_item, item);
    assert_eq!(
        *posted_point, 0x85,
        "the append bit travels raw to the frame"
    );
}

/// Packet 396 through the shipped arm (Q571e1), two blocks and the second
/// carrying the append bit. `HandleRezMultipleAttachmentsFromInv` (9389–9400)
/// loops `rez.ObjectData` into one list and invokes once, so one post carries
/// every pair and not one per block, in the packet's own order. The order is
/// the whole of what this witnesses: the region posts the rezzes in it and the
/// frame arms 815's save behind the loop, so a post that sorted, deduplicated
/// or reversed the pairs would arm a save the pin does not arm.
#[tokio::test(start_paused = true)]
async fn a_multiple_rez_attachment_packet_posts_every_pair_in_the_packet_order() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    state.login_scene = Some(wear_recorder(Arc::clone(&posted)));

    let held = Uuid::from_u128(0xa1);
    let appended = Uuid::from_u128(0xb2);
    let mut request = ferroan_protocol::msgs::RezMultipleAttachmentsFromInv::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.object_data = vec![wear_block(held, 5), wear_block(appended, 0x86)];

    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &wire(&request, 2, &[])).await;

    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        1,
        "9399 invokes once for the whole list, so one post and not two"
    );
    let SceneCall::RezMultipleAttachmentsFromInv(pairs) = &calls[0] else {
        panic!("expected the batch wear post, got {:#?}", calls[0]);
    };
    assert_eq!(
        pairs.as_slice(),
        &[(held, 5u8), (appended, 0x86)],
        "the pairs in the packet's own order, the second still carrying its append bit"
    );
}

#[tokio::test(start_paused = true)]
async fn a_task_flood_stays_within_the_viewer_task_rate() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let rate = f64::from(state.throttle.view().categories[TASK].drip);
    assert!(rate > 100_000.0, "viewer task rate {rate}");
    let body = vec![0_u8; 1_100];
    for _ in 0..200 {
        state.pending_task.push_back(Payload {
            bytes: body.clone(),
            coding: Coding::Plain,
            reliable: true,
        });
    }
    let io = FakeIo::default();
    let step = std::time::Duration::from_millis(5);
    let steps = 100_u32;
    for _ in 0..steps {
        state.advance_throttle(step);
        state.maintain(&io).await.unwrap();
    }
    let sent = io.sent.lock().unwrap();
    assert!(sent.len() > 1);
    assert!(!state.pending_task.is_empty());
    let mut bytes = 0_usize;
    let mut largest = 0_usize;
    for packet in sent.iter() {
        let parsed = parse_packet(packet).unwrap();
        assert!(!parsed.resent());
        assert_ne!(parsed.id, ferroan_protocol::msgs::StartPingCheck::ID);
        bytes += packet.len();
        largest = largest.max(packet.len());
    }
    let window = step.as_secs_f64() * f64::from(steps);
    let budget = rate * window + largest as f64 + 32.0;
    assert!(
        (bytes as f64) <= budget,
        "sent {bytes} bytes, budget {budget}, rate {rate}"
    );
    assert!(
        bytes > 50_000,
        "sent {bytes} bytes, which is inside the default task rate"
    );
}

/// A `SimStats` the region frame puts on the feed leaves through the task
/// outbox unreliable and plain. Its bytes after the sequence are the pinned
/// `SendSimStats` datagram (`fixtures/script-stats`, case `one-frame`).
#[tokio::test(start_paused = true)]
async fn a_fed_sim_stats_is_the_pinned_datagram() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::SimStats;

    let literals: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/script-stats/literals.json")).unwrap();
    let case = literals["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "one-frame")
        .unwrap();
    let text = case["packet"].as_str().unwrap();
    let pinned: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
        .collect();
    let message: SimStats = parse_packet(&pinned).unwrap().decode().unwrap();
    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::SimStats(Box::new(message)));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let stats: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == SimStats::ID)
        .collect();
    assert_eq!(stats.len(), 1);
    let raw = stats[0];
    assert_eq!(raw[0] & PacketFlags::RELIABLE, 0);
    assert_eq!(raw[0] & PacketFlags::ZEROCODED, 0);
    assert_eq!(raw[0], pinned[0]);
    assert_eq!(raw[5..], pinned[5..]);
}

/// The `ParcelInfoReply` the region frame puts on the feed leaves through the
/// Land outbox with the pinned datagram's flags and body
/// (`fixtures/parcel-info/observations.json`, case `own-fakeid`). The same
/// compare `a_fed_sim_stats_is_the_pinned_datagram` makes for SimStats, with
/// the sequence the circuit's own counter assigns excepted. The message is
/// the capture's own, decoded: this test is the transport's half of the wire
/// evidence, the scene suite's `the_reply_encodes_to_the_pinned_datagram` is
/// the field-assembly half.
#[tokio::test(start_paused = true)]
async fn a_fed_parcel_info_reply_is_the_pinned_datagram() {
    use ferroan_protocol::msgs::ParcelInfoReply;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/parcel-info/observations.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let case = fixture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["input"]["id"].as_str() == Some("own-fakeid"))
        .expect("the fixture carries the own-fakeid case");
    let text = case["observed"]["steps"][0]["datagram"]
        .as_str()
        .expect("the case answers");
    let pinned: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
        .collect();
    let message: ParcelInfoReply = parse_packet(&pinned).unwrap().decode().unwrap();

    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::ParcelInfoReply(Box::new(message)));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let replies: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == ParcelInfoReply::ID)
        .collect();
    assert_eq!(replies.len(), 1);
    let raw = replies[0];
    // The flags and everything after the sequence. The capture's fresh client
    // sent its first packet at sequence 1; the circuit's counter assigns its
    // own, so the four sequence bytes are the part not compared.
    assert_eq!(raw[0], pinned[0], "the flags byte");
    assert_eq!(raw[5..], pinned[5..], "the id and body");
}

/// Q724: the `EstateCovenantReply` (204) the region frame puts on the feed
/// leaves with the pinned packet's flags and body. The pinned bytes are the
/// oracle's own `ToBytes()` for the packet class —
/// `fixtures/region-write/cases/covenantreply.txt`, the `covenantreply` rows, the pin's
/// `SendEstateCovenantInformation` (`LLClientView.cs` 6679-6689) over
/// libopenmetaverse `a3596616c`'s `EstateCovenantReplyPacket`
/// (`_Packets_.cs` 36303-36379) — with the sequence zeroed the way the pin's
/// fresh `ToBytes` leaves it. The same compare
/// `a_fed_parcel_info_reply_is_the_pinned_datagram` makes: each row decodes
/// into the message, the circuit re-encodes it, and the flags byte and
/// everything after the four sequence bytes must match.
///
/// Seven of the nine recorded rows round-trip. The two that do not are the
/// pin's own length wrap: `name_255` and `name_300` carry 256 and 301 name
/// bytes under a length byte of 0 and 45 — `(byte)EstateName.Length` at
/// `_Packets_.cs` 36351, TB298's shape at its third call site — which a
/// decoder reads as an empty name with the rest of the text standing in for
/// the owner. Ferroan's `text_field` cut never produces such a datagram, so
/// there is nothing to compare there; the rows stay in the fixture as the
/// pin's recorded form.
#[tokio::test(start_paused = true)]
async fn a_fed_estate_covenant_reply_is_the_pinned_datagram() {
    use ferroan_protocol::msgs::EstateCovenantReply;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/region-write/cases/covenantreply.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let pinned_for = |name: &str| -> Vec<u8> {
        let prefix = format!("covenantreply {name} -> ");
        let line = text
            .lines()
            .find(|line| line.starts_with(&prefix))
            .unwrap_or_else(|| panic!("the fixture carries the {name} row"));
        let hex = line.rsplit(" -> ").next().unwrap();
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    };

    for name in [
        "default",
        "negative_stamp",
        "zero_fields",
        "empty_name",
        "wide_name",
        "name_254",
        "nul_name",
    ] {
        let pinned = pinned_for(name);
        let message: EstateCovenantReply = parse_packet(&pinned).unwrap().decode().unwrap();

        let source = Arc::new(BlockFeed::default());
        source
            .packets
            .lock()
            .unwrap()
            .push(crate::AvatarPacket::EstateCovenantReply(Box::new(message)));
        let arrival = ArrivalConfig {
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(captured_config(), arrival);
        state.peer = Some(peer());
        let blob = ferroan_bot::throttle::initial_throttle_bytes();
        state.throttle.set_throttles(&blob, 1.0);
        let io = FakeIo::default();
        state.maintain(&io).await.unwrap();
        release_throttled(&mut state, &io).await;
        let sent = io.sent.lock().unwrap();
        let replies: Vec<&Vec<u8>> = sent
            .iter()
            .filter(|bytes| parse_packet(bytes).unwrap().id == EstateCovenantReply::ID)
            .collect();
        assert_eq!(replies.len(), 1, "the {name} row leaves once");
        let raw = replies[0];
        assert_eq!(raw[0], pinned[0], "the {name} row's flags byte");
        assert_eq!(raw[5..], pinned[5..], "the {name} row's id and body");
    }
}

/// Q616a: the `RegionInfo` packet leaves with the circuit's own session, through
/// the real `UseCircuitCode` path.
///
/// `SendRegionInfoToEstateMenu` writes `AgentData.AgentID = m_agentId` and
/// `AgentData.SessionID = SessionId` (`LLClientView.cs` 6639-6640), both the
/// client's own, and ends with `OutPacket(rinfopack,
/// ThrottleOutPacketType.Task)` (6676). The frame builds the packet and leaves
/// the session nil, because `ViewerLink` holds no session and the scene never
/// sees one; the circuit's `RegionInfo` arm is what puts it back, from the
/// field `UseCircuitCode` seats (`circuit.rs` 1526-1527).
///
/// Delete that stamp, or the whole arm, and the suite stays green while every
/// viewer receives a nil `SessionID`. This test opens the circuit for real,
/// queues the packet the way the frame does, and reads the datagram back off
/// the fake socket.
#[tokio::test]
async fn the_region_info_packet_carries_the_circuits_own_session() {
    use ferroan_protocol::msgs::{RegionInfo, region_info};
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let expect = identity(Uuid::from_u128(0x51));
    let session = expect.session_id;
    assert_ne!(session, Uuid::nil(), "the fixture's session is not nil");
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    // The login's own replies are not what this test reads.
    io.sent.lock().unwrap().clear();
    let recipient = Uuid::from_u128(0x51);
    let message = RegionInfo {
        agent_data: region_info::AgentData {
            agent_id: recipient,
            // What the frame leaves: the scene holds no session.
            session_id: Uuid::nil(),
        },
        region_info: region_info::RegionInfo {
            sim_name: b"Ferroan Test\0".to_vec(),
            estate_id: 120,
            max_agents: 44,
            region_flags: 1 << 26,
            sim_access: 13,
            ..Default::default()
        },
        region_info2: region_info::RegionInfo2 {
            hard_max_agents: 100,
            hard_max_objects: 15_000,
            max_agents32: 44,
            ..Default::default()
        },
        ..Default::default()
    };
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::RegionInfo(Box::new(message)));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == RegionInfo::ID)
        .collect();
    assert_eq!(found.len(), 1, "one RegionInfo on the wire");
    let packet = parse_packet(found[0]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(142));
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::RELIABLE,
        0,
        "OutPacket on the task category is reliable"
    );
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 142 Zerocoded and encode_payload codes from it"
    );
    let decoded = RegionInfo::decode(&packet.body).unwrap();
    assert_eq!(
        decoded.agent_data.agent_id, recipient,
        "the recipient's own"
    );
    assert_eq!(
        decoded.agent_data.session_id, session,
        "the seated session, not the nil the frame stamped"
    );
    // The region's own values survive the trip, so this is not a shell.
    assert_eq!(decoded.region_info.estate_id, 120);
    assert_eq!(decoded.region_info.max_agents, 44);
    assert_eq!(decoded.region_info.sim_access, 13);
    assert_eq!(decoded.region_info2.hard_max_agents, 100);
    assert_eq!(decoded.region_info2.hard_max_objects, 15_000);
    assert!(
        decoded.region_info3.is_empty(),
        "Array.Empty<RegionInfo3Block>"
    );
}

/// Q569d: the light-share push's `GenericMessage` leaves through the real
/// `UseCircuitCode` path with the circuit's own viewer pair and the pin's
/// hand-built header.
///
/// `SendGenericMessage` (LLClientView.cs 1335-1408) writes the static
/// `GenericMessageHeader` (1258-1263): `MSG_RELIABLE` only — "not doing spec
/// zeroencode on this" — and the low-frequency 261 id, so the template's zero
/// coding does not apply and the arm forces plain, as the `InstantMessage`
/// and `BlueBox` arms do. `AgentData` is `m_agentId` and `m_sessionId`
/// (1344-1345), both the client's own and both nil from the frame's side
/// because the scene holds no session; the circuit's arm puts the seated pair
/// back. The transaction id is the pin's `UUID.Zero` (1346). The pin's own
/// recorded bytes are the oracle's; this pins the circuit's side of the arm —
/// delete the stamp or the coding override and the suite stays green while
/// every viewer receives a nil pair or a zero-coded 261.
#[tokio::test]
async fn the_generic_message_packet_carries_the_circuits_own_viewer_pair() {
    use ferroan_protocol::msgs::{GenericMessage, generic_message::ParamList};

    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let expect = identity(Uuid::from_u128(0x51));
    let session = expect.session_id;
    assert_ne!(session, Uuid::nil(), "the fixture's session is not nil");
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    // The login's own replies are not what this test reads.
    io.sent.lock().unwrap().clear();
    let recipient = Uuid::from_u128(0x51);
    let invoice = Uuid::parse_str("569d0000-0000-4000-8000-000000000009").unwrap();
    let mut message = GenericMessage::default();
    // The field the frame's `send_light_share` now builds, NUL and all: the
    // pin's writer appends the 0 and counts it in the length (1351-1352
    // through `Util.cs` 3063-3067), so a push without it is not what the
    // walk sends.
    message.method_data.method = b"Windlight\0".to_vec();
    message.method_data.invoice = invoice;
    message.param_list.push(ParamList {
        parameter: vec![0xab; 249],
    });
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::GenericMessage(Box::new(message)));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == GenericMessage::ID)
        .collect();
    assert_eq!(found.len(), 1, "one GenericMessage on the wire");
    let packet = parse_packet(found[0]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(261));
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::RELIABLE,
        0,
        "the hand-built header carries the reliable flag"
    );
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "not doing spec zeroencode on this"
    );
    let decoded = GenericMessage::decode(&packet.body).unwrap();
    assert_eq!(
        decoded.agent_data.agent_id, recipient,
        "the recipient's own, stamped over the frame's nil"
    );
    assert_eq!(
        decoded.agent_data.session_id, session,
        "the seated session, not the nil the frame left"
    );
    assert_eq!(
        decoded.agent_data.transaction_id,
        Uuid::nil(),
        "the pin's UUID.Zero at 1346"
    );
    assert_eq!(decoded.method_data.method, b"Windlight\0".to_vec());
    // The wire's own field, not only the decode's: `var1` writes the length
    // the slice carries, so the pin's `Windlight\0` reaches the viewer as a
    // 10 over those ten bytes (1351-1352). The body's first 48 bytes are
    // `AgentData`'s three UUIDs (message_template.msg 5788-5792), which puts
    // the length byte at 48 and the method at 49.
    assert_eq!(packet.body[48], 10, "the pin's method length");
    assert_eq!(&packet.body[49..59], b"Windlight\0");
    assert_eq!(decoded.method_data.invoice, invoice);
    assert_eq!(decoded.param_list.len(), 1);
    assert_eq!(decoded.param_list[0].parameter, vec![0xab; 249]);
    assert_eq!(decoded.omitted_trailing_blocks, 0);
}

/// Q617: the `setaccess` reply leaves with the circuit's own session, the
/// same stamp the `RegionInfo` packet above carries. `SendEstateList` writes
/// `AgentData.SessionID = SessionId` (`LLClientView.cs` 6519) and the frame
/// holds no session, so the circuit's `EstateAccessList` arm puts the seated
/// one back; delete the arm and every viewer receives a nil session. The
/// body rides the template's rules as written: 260 is Zerocoded, and the
/// `OutPacket` on the task category (6562–6563) is reliable.
#[tokio::test]
async fn the_estate_access_list_packet_carries_the_circuits_own_session() {
    use ferroan_protocol::msgs::{EstateOwnerMessage, estate_owner_message};
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let expect = identity(Uuid::from_u128(0x51));
    let session = expect.session_id;
    assert_ne!(session, Uuid::nil(), "the fixture's session is not nil");
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    // The login's own replies are not what this test reads.
    io.sent.lock().unwrap().clear();
    let recipient = Uuid::from_u128(0x51);
    let message = EstateOwnerMessage {
        agent_data: estate_owner_message::AgentData {
            agent_id: recipient,
            // What the frame leaves: the scene holds no session.
            session_id: Uuid::nil(),
            transaction_id: Uuid::from_u128(9),
        },
        method_data: estate_owner_message::MethodData {
            method: b"setaccess\0".to_vec(),
            invoice: Uuid::from_u128(77),
        },
        param_list: [
            &b"120\0"[..],
            &b"8\0"[..],
            &b"0\0"[..],
            &b"0\0"[..],
            &b"0\0"[..],
            &b"2\0"[..],
            &Uuid::from_u128(2).as_bytes()[..],
            &Uuid::from_u128(10).as_bytes()[..],
        ]
        .into_iter()
        .map(|parameter| estate_owner_message::ParamList {
            parameter: parameter.to_vec(),
        })
        .collect(),
        omitted_trailing_blocks: 0,
    };
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::EstateAccessList(Box::new(message)));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == EstateOwnerMessage::ID)
        .collect();
    assert_eq!(found.len(), 1, "one setaccess on the wire");
    let packet = parse_packet(found[0]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(260));
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::RELIABLE,
        0,
        "OutPacket on the task category is reliable"
    );
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 260 Zerocoded and encode_payload codes from it"
    );
    let decoded = EstateOwnerMessage::decode(&packet.body).unwrap();
    assert_eq!(
        decoded.agent_data.agent_id, recipient,
        "the requester's own id"
    );
    assert_eq!(
        decoded.agent_data.session_id, session,
        "the seated session, not the nil the frame stamped"
    );
    assert_eq!(decoded.method_data.method, b"setaccess\0");
    assert_eq!(decoded.method_data.invoice, Uuid::from_u128(77));
    assert_eq!(decoded.param_list.len(), 8);
    assert_eq!(decoded.param_list[0].parameter.as_slice(), b"120\0");
    assert_eq!(decoded.param_list[5].parameter.as_slice(), b"2\0");
    assert_eq!(
        decoded.param_list[6].parameter.as_slice(),
        Uuid::from_u128(2).as_bytes()
    );
    assert_eq!(
        decoded.param_list[7].parameter.as_slice(),
        Uuid::from_u128(10).as_bytes()
    );
}

/// The two blue boxes the buy recording caught: the money module's refusals
/// through `SendBlueBoxMessage` (3406–3412) and `SendInstantMessage` (1167–1256). The
/// hand-built header carries the reliable flag only — "not doing spec
/// zeroencode on this" (1160–1165) — and the low-frequency 254 id, `ff ff`
/// then the big-endian id, so the body starts at ten. The fields are the
/// module's and the constructors' defaults, and the total length is the
/// recorded datagram's: the trailing estate block's four zero bytes ride in
/// the length the recording proves.
#[tokio::test(start_paused = true)]
async fn a_fed_blue_box_is_the_recorded_datagram() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::ImprovedInstantMessage;

    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/object-buy/cases.json")).unwrap();
    let mut recorded: Vec<(String, u64)> = Vec::new();
    for name in ["price-nonzero-refused", "sell-disabled-refused"] {
        let case = cases
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"].as_str() == Some(name))
            .unwrap();
        for client in case["wire"]["clients"].as_array().unwrap() {
            for datagram in client["datagrams"].as_array().unwrap() {
                assert_eq!(datagram["kind"].as_str().unwrap(), "instant_message");
                assert_eq!(
                    datagram["flags"].as_u64().unwrap(),
                    u64::from(PacketFlags::RELIABLE)
                );
                recorded.push((
                    datagram["message"].as_str().unwrap().to_owned(),
                    datagram["total_len"].as_u64().unwrap(),
                ));
            }
        }
    }
    assert_eq!(recorded.len(), 2, "one blue box per refusal");

    let owner = Uuid::parse_str("71110000-0000-4000-8000-0000000000aa").unwrap();
    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        for (message, _) in &recorded {
            // The recorded message carries the NUL `osUTF8Getbytes` appends;
            // the frame's blue box is the text without it.
            packets.push(crate::AvatarPacket::BlueBox(crate::blue_box_message(
                owner,
                message.trim_end_matches('\0'),
            )));
        }
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let boxes: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == ImprovedInstantMessage::ID)
        .collect();
    assert_eq!(boxes.len(), 2);
    for (message, total_len) in &recorded {
        let raw = *boxes
            .iter()
            .find(|raw| raw.len() == *total_len as usize)
            .unwrap_or_else(|| panic!("no recorded-length blue box for {message:?}"));
        // The header: reliable only, then the hand-built low-frequency id.
        assert_eq!(raw[0], PacketFlags::RELIABLE, "{message:?}: the flags byte");
        assert_eq!(&raw[6..10], &[0xff, 0xff, 0, 254], "{message:?}: the id");
        let decoded: ImprovedInstantMessage = parse_packet(raw).unwrap().decode().unwrap();
        // The module's fields and the constructors' defaults, the recorded
        // values field for field; the timestamp is the wall clock the
        // constructor stamps, which only rides as non-zero.
        assert_eq!(
            decoded.agent_data.agent_id,
            Uuid::nil(),
            "{message:?}: from"
        );
        assert_eq!(
            decoded.agent_data.session_id,
            Uuid::nil(),
            "{message:?}: session"
        );
        assert!(!decoded.message_block.from_group, "{message:?}: from group");
        assert_eq!(decoded.message_block.to_agent_id, owner, "{message:?}: to");
        assert_eq!(
            decoded.message_block.parent_estate_id, 0,
            "{message:?}: estate"
        );
        assert_eq!(
            decoded.message_block.region_id,
            Uuid::nil(),
            "{message:?}: region"
        );
        let position = decoded.message_block.position;
        assert_eq!(
            (position.x, position.y, position.z),
            (0.0, 0.0, 0.0),
            "{message:?}: position"
        );
        assert_eq!(decoded.message_block.offline, 0, "{message:?}: offline");
        assert_eq!(decoded.message_block.dialog, 1, "{message:?}: dialog");
        assert_eq!(decoded.message_block.id, owner, "{message:?}: im session");
        assert_ne!(decoded.message_block.timestamp, 0, "{message:?}: timestamp");
        assert!(
            decoded.message_block.from_agent_name.is_empty(),
            "{message:?}: name"
        );
        assert_eq!(
            decoded.message_block.message,
            message.as_bytes(),
            "{message:?}: the message, terminator included"
        );
        assert!(
            decoded.message_block.binary_bucket.is_empty(),
            "{message:?}: bucket"
        );
        assert_eq!(
            decoded.estate_block.estate_id, 0,
            "{message:?}: the estate block"
        );
        assert_eq!(
            raw.len(),
            *total_len as usize,
            "{message:?}: the total length"
        );
    }
}

/// The move's folder updates (`SendInventoryFolderDetails` 2432–2495 through
/// `SendInventoryUpdate`'s `OutPacket`): reliable on the task outbox and
/// zero-coded as the template declares — the default `encode_payload` gives
/// the `AvatarPacket::Descendents` arm, and the recording's packet fields
/// (the buy fixture) are what the same rows decode to in `buy.rs`'s tests.
#[tokio::test(start_paused = true)]
async fn a_fed_descendents_packet_is_reliable_and_zerocoded() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::InventoryDescendents;

    let mut packet = InventoryDescendents::default();
    packet.agent_data.agent_id = Uuid::from_u128(0xCA);
    packet.agent_data.folder_id = Uuid::from_u128(0xF3);
    packet.agent_data.version = 1;
    packet.agent_data.descendents = 3;
    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::Descendents(Box::new(packet)));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let updates: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == InventoryDescendents::ID)
        .collect();
    assert_eq!(updates.len(), 1);
    let raw = updates[0];
    assert_eq!(
        raw[0] & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        PacketFlags::RELIABLE | PacketFlags::ZEROCODED,
        "the OutPacket's reliable flag and the template's zerocoding"
    );
    let decoded: InventoryDescendents = parse_packet(raw).unwrap().decode().unwrap();
    assert_eq!(decoded.agent_data.agent_id, Uuid::from_u128(0xCA));
    assert_eq!(decoded.agent_data.folder_id, Uuid::from_u128(0xF3));
    assert_eq!(decoded.agent_data.version, 1);
    assert_eq!(decoded.agent_data.descendents, 3);
}

#[tokio::test(start_paused = true)]
async fn an_ack_backlog_holds_land_and_task_but_not_resends() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    // `LLUDPClient.DequeueOutgoing` (lines 605-609): resends only past 50.
    for _ in 0..=ACK_STALL {
        let payload = Payload {
            bytes: vec![0xff, 0xff, 0x00, 0x01, 1, 2, 3],
            coding: Coding::Plain,
            reliable: true,
        };
        state
            .send_payload(&io, peer(), payload, true)
            .await
            .unwrap();
    }
    assert_eq!(state.unacked.len(), ACK_STALL + 1);
    io.sent.lock().unwrap().clear();
    state.pending_task.push_back(Payload {
        bytes: vec![0xff, 0xff, 0x00, 0x02, 4],
        coding: Coding::Plain,
        reliable: true,
    });
    state
        .pending_land
        .push_back(encode_payload(&LayerData::default()).unwrap());
    state.advance_throttle(Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    assert_eq!(state.pending_task.len(), 1);
    assert_eq!(state.pending_land.len(), 1);
    assert!(io.sent.lock().unwrap().is_empty());

    tokio::time::advance(RESEND_AFTER + RESEND_INTERVAL).await;
    state.advance_throttle(Duration::from_millis(200));
    state.maintain(&io).await.unwrap();
    let resent = io
        .sent
        .lock()
        .unwrap()
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().resent())
        .count();
    assert!(resent > 0, "resends are not gated by the backlog");
    assert_eq!(state.pending_task.len(), 1);
    assert_eq!(state.pending_land.len(), 1);

    // At 50 waiting the queues move again. Each send adds one more.
    state.unacked.acknowledge(1..=10);
    release_throttled(&mut state, &io).await;
    assert!(state.pending_task.is_empty());
    assert!(state.pending_land.is_empty());
}

#[tokio::test]
async fn a_map_block_reply_is_queued_on_land() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    let (done, answer) = oneshot::channel();
    let message = crate::source_hop::offline_map_block(Uuid::from_u128(3), 1_000);
    state
        .apply_hop(&io, HopCommand::Map { message, done })
        .await
        .unwrap();
    // `SendMapBlock` only queues (`LLClientView.cs` 2209 and 2238).
    assert!(answer.await.unwrap());
    assert!(io.sent.lock().unwrap().is_empty());
    assert_eq!(state.pending_land.len(), 1);
    release_throttled(&mut state, &io).await;
    assert!(
        message_ids(&io).contains(&ferroan_protocol::msgs::MapBlockReply::ID),
        "the land queue sends the map block"
    );
}

/// The grid service's answer to a rectangle query: one region per cell in it.
/// The bounds are metres, as `GetRegionRange` takes them
/// (WorldMapModule.cs 1059-1063), so they are read as cells here.
#[derive(Default)]
struct CellsInRectangle(std::sync::atomic::AtomicUsize);

fn cell(value: i32) -> i32 {
    value / 256
}

impl crate::MapBlockSource for CellsInRectangle {
    fn range(
        &self,
        _scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<crate::MapBlockRow>> + Send + '_>>
    {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let rows = (cell(min_x)..=cell(max_x))
            .flat_map(move |x| (cell(min_y)..=cell(max_y)).map(move |y| (x, y)))
            .map(|(x, y)| crate::MapBlockRow {
                region_name: format!("{x},{y}"),
                loc_x: x * 256,
                loc_y: y * 256,
                size_x: 256,
                size_y: 256,
                access: 13,
                terrain_image: Uuid::from_u128(u128::from(x as u32)),
                parcel_image: Uuid::from_u128(u128::from(y as u32)),
            })
            .collect();
        Box::pin(std::future::ready(rows))
    }
}

/// The grid service's answer to a name search: the rows it answers with, and
/// a record of the search it was asked. `MapSearchModule` asks
/// `GetRegionsByName(m_stupidScope, mapName, 20)` (MapSearchModule.cs 122),
/// and the recording's rows are the pin's own `GridRegion` constructor's
/// answer to the `get_regions_by_name` envelope.
#[derive(Default)]
struct NamedRows {
    rows: std::sync::Mutex<Vec<crate::MapBlockRow>>,
    last: std::sync::Mutex<Option<(Uuid, String, usize)>>,
}

impl NamedRows {
    fn with(rows: Vec<crate::MapBlockRow>) -> Arc<Self> {
        Arc::new(Self {
            rows: std::sync::Mutex::new(rows),
            last: std::sync::Mutex::new(None),
        })
    }
}

impl crate::MapNameSource for NamedRows {
    fn names(
        &self,
        scope: Uuid,
        name: &str,
        max: usize,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<crate::MapBlockRow>> + Send + '_>>
    {
        *self
            .last
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some((scope, name.to_owned(), max));
        let rows = self
            .rows
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        Box::pin(std::future::ready(rows))
    }
}

/// A real `MapBlockRequest` off the wire becomes real `MapBlockReply`
/// datagrams. The circuit queues the request and sends nothing for it; the
/// region's worker answers on its own pass and the replies join `pending_land`
/// behind the arrival's own land packets (`LLClientView.cs` 2209 and 2238).
#[tokio::test]
async fn a_map_block_request_is_answered_by_the_region_worker() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let source = Arc::new(CellsInRectangle::default());
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn crate::MapBlockSource>,
        Arc::new(NamedRows::default()) as Arc<dyn crate::MapNameSource>,
        Uuid::from_u128(3),
        "Region".to_owned(),
    );
    state.map_blocks = Some(CircuitWorldMap::new(world, expect.agent_id));

    let mut request = ferroan_protocol::msgs::MapBlockRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.agent_data.flags = 0x10002;
    request.position_data.min_x = 16;
    request.position_data.max_x = 17;
    request.position_data.min_y = 32;
    request.position_data.max_y = 32;
    let bytes = wire(&request, 1, &[]);
    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &bytes).await;

    // `RequestMapBlocks` only enqueues (WorldMapModule.cs 911-984), so the
    // request itself sends nothing and queues nothing.
    assert!(io.sent.lock().unwrap().is_empty());
    assert!(state.pending_land.is_empty());

    let mut replies = 0;
    for _ in 0..200 {
        state.drain_map_blocks().await.unwrap();
        replies = state.pending_land.len();
        if replies != 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_ne!(replies, 0, "the worker never answered");

    // `pending_land` holds a payload and `io.sent` a whole datagram, so both
    // sides are taken by the message number and compared past the header.
    let mut head = Vec::new();
    ferroan_protocol::msgs::MapBlockReply::ID.encode(&mut head);
    const HEADER: usize = ferroan_protocol::packet::HEADER_SIZE;
    let queued: Vec<Vec<u8>> = state
        .pending_land
        .iter()
        .map(|payload| payload.bytes.clone())
        .filter(|bytes| bytes.starts_with(&head))
        .collect();
    assert_eq!(queued.len(), 1, "one reply for a two-cell rectangle");
    release_throttled(&mut state, &io).await;
    let sent: Vec<Vec<u8>> = io
        .sent
        .lock()
        .unwrap()
        .iter()
        .filter(|bytes| {
            bytes.len() >= HEADER + head.len() && bytes[HEADER..HEADER + head.len()] == head[..]
        })
        .map(|bytes| bytes[HEADER..].to_vec())
        .collect();
    assert_eq!(sent, queued, "the Land queue sends what was encoded");
    let decoded: Vec<_> = sent
        .iter()
        .map(|bytes| ferroan_protocol::msgs::MapBlockReply::decode(&bytes[head.len()..]).unwrap())
        .collect();
    assert_eq!(decoded.len(), 1, "two cells make one reply");
    assert_eq!(decoded[0].agent_data.agent_id, expect.agent_id);
    assert_eq!(
        decoded[0].agent_data.flags, 2,
        "the reply carries the low 16 bits of the request's flag"
    );
    let names: Vec<_> = decoded[0]
        .data
        .iter()
        .map(|block| {
            // The field carries its terminator (LLClientView.cs 2167-2170).
            assert!(
                block.name.last() == Some(&0),
                "the name field ends with a NUL"
            );
            let mut name = block.name.clone();
            name.pop();
            String::from_utf8_lossy(&name).into_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["16,32", "17,32"],
        "one block per region in the rectangle"
    );
    assert!(
        decoded[0].size.is_empty(),
        "every size is within 256, so no Size block"
    );
}

/// The search recording, parsed. `fixtures/world-map/search.json` is the
/// pin's `MapSearchModule` handler over a grid double, with its datagrams
/// captured off a real client as `blocks.json`'s are.
fn search_fixture() -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/world-map/search.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn search_case(recorded: &serde_json::Value, id: &str) -> serde_json::Value {
    recorded["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("the recording carries no {id} case"))
        .clone()
}

/// One recorded grid row, in the shape the worker takes it.
fn recorded_row(value: &serde_json::Value) -> crate::MapBlockRow {
    crate::MapBlockRow {
        region_name: value["region_name"].as_str().expect("a name").to_owned(),
        loc_x: value["loc_x"].as_i64().expect("loc_x") as i32,
        loc_y: value["loc_y"].as_i64().expect("loc_y") as i32,
        size_x: value["size_x"].as_i64().expect("size_x") as i32,
        size_y: value["size_y"].as_i64().expect("size_y") as i32,
        access: value["access"].as_u64().expect("access") as u8,
        terrain_image: Uuid::parse_str(value["terrain_image"].as_str().expect("terrain"))
            .expect("a terrain id"),
        parcel_image: Uuid::parse_str(value["parcel_image"].as_str().expect("parcel"))
            .expect("a parcel id"),
    }
}

/// The recorded datagrams of one category, past the wire header: the payload
/// the circuit's queue must hold for the recording's datagram to be the one
/// this path sends.
fn recorded_payloads(
    case: &serde_json::Value,
    recorded: &serde_json::Value,
    category: &str,
) -> Vec<Vec<u8>> {
    let wanted = recorded[category].as_u64().expect("a category");
    case["datagrams"]
        .as_array()
        .expect("datagrams")
        .iter()
        .filter(|datagram| datagram["category"].as_u64().expect("category") == wanted)
        .map(|datagram| {
            let text = datagram["hex"].as_str().expect("hex");
            let full: Vec<u8> = (0..text.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&text[index..index + 2], 16).unwrap())
                .collect();
            full[ferroan_protocol::packet::HEADER_SIZE..].to_vec()
        })
        .collect()
}

/// A real `MapNameRequest` off the wire becomes the pin's own answer, byte for
/// byte: the search recording's `dot-flags2` case — the name carries the `.`
/// the original-name test looks for (MapSearchModule.cs 118), the flags are
/// the 2 that switch the override on, and one region came back — so the one
/// match's block carries the searched text rather than the region's name,
/// beside the closing block that carries it too. The reply joins
/// `pending_land`, and its payload is the recording's Land-category datagram
/// past the header: the whole path from the packet's bytes to the wire's, the
/// circuit's own framing excepted.
#[tokio::test]
async fn a_map_name_request_is_answered_by_the_region_worker() {
    use ferroan_protocol::msgs::{MapBlockReply, MapNameRequest};

    let recorded = search_fixture();
    let case = search_case(&recorded, "dot-flags2");
    let rows: Vec<crate::MapBlockRow> = case["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(recorded_row)
        .collect();
    assert_eq!(rows.len(), 1, "the case answers one region");

    let expect =
        identity(Uuid::parse_str(recorded["agent"].as_str().expect("an agent")).expect("an agent"));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let world = WorldMap::start(
        Arc::new(CellsInRectangle::default()) as Arc<dyn crate::MapBlockSource>,
        NamedRows::with(rows) as Arc<dyn crate::MapNameSource>,
        Uuid::from_u128(3),
        "Region".to_owned(),
    );
    state.map_blocks = Some(CircuitWorldMap::new(world, expect.agent_id));

    // The field the viewer writes: the terminator goes, and the search is the
    // case's name (LLClientView.cs 10704).
    let mut request = MapNameRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.agent_data.flags = 2;
    request.name_data.name = b"Ho.me\0".to_vec();
    let bytes = wire(&request, 1, &[]);
    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &bytes).await;

    // The request itself sends nothing — the handler answers on the worker's
    // own pass — and the reply joins the Land queue.
    assert!(io.sent.lock().unwrap().is_empty());
    let mut queued: Vec<Vec<u8>> = Vec::new();
    for _ in 0..200 {
        state.drain_map_blocks().await.unwrap();
        queued = state
            .pending_land
            .iter()
            .map(|payload| payload.bytes.clone())
            .collect();
        if !queued.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(
        queued.len(),
        1,
        "one reply for the match and the closing block"
    );

    let pinned = recorded_payloads(&case, &recorded, "land_category");
    assert_eq!(pinned.len(), 1, "the case sent one Land datagram");
    assert_eq!(
        queued, pinned,
        "the reply is the recording's Land datagram past its header"
    );

    // What the byte compare does not give a reading: the flags ride unmasked,
    // both blocks carry the searched text — the override put it on the match
    // (MapSearchModule.cs 140-141) and the closing block was built from it
    // (146-147) — and the two blocks' access, cell and image are the row's
    // and the NonExistent closing block's.
    let mut head = Vec::new();
    MapBlockReply::ID.encode(&mut head);
    let decoded = MapBlockReply::decode(&queued[0][head.len()..]).unwrap();
    assert_eq!(decoded.agent_data.agent_id, expect.agent_id);
    assert_eq!(
        decoded.agent_data.flags, 2,
        "the reply carries the flags the viewer sent, unmasked"
    );
    assert_eq!(decoded.data.len(), 2, "the match and the closing block");
    let names: Vec<String> = decoded
        .data
        .iter()
        .map(|block| {
            // The field carries its terminator (LLClientView.cs 2167-2170).
            assert!(
                block.name.last() == Some(&0),
                "the name field ends with a NUL"
            );
            String::from_utf8_lossy(&block.name[..block.name.len() - 1]).into_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["Ho.me", "Ho.me"],
        "the override put the searched text on the match, and the closing block carries it"
    );
    assert_eq!(
        decoded.data[0].access, 13,
        "the match carries the row's access"
    );
    assert_eq!(
        decoded.data[1].access, 255,
        "the closing block is NonExistent"
    );
    assert_eq!(
        (decoded.data[0].x, decoded.data[0].y),
        (16, 32),
        "the match's cell, as the row's position divides"
    );
    assert_eq!(
        (decoded.data[1].x, decoded.data[1].y),
        (0, 0),
        "the closing block's zero cell"
    );
}

/// The two alerts the handler sends beside its blocks, off the wire and onto
/// `pending_task`: a `flags == 2` search with no match answers the modal agent
/// alert (MapSearchModule.cs 159), and a short name answers
/// `SendAlertMessage` (112). Each queued payload is the recorded case's
/// Task-category datagram past the header, and each Land payload the case's
/// closing-block reply — the alert paths end to end, through the same drain
/// that carries the blocks.
#[tokio::test]
async fn the_search_alerts_ride_the_task_queue_as_the_pin_wrote_them() {
    use ferroan_protocol::msgs::{AgentAlertMessage, AlertMessage, MapNameRequest};

    let recorded = search_fixture();
    let empty = search_case(&recorded, "empty-flags2");
    let short = search_case(&recorded, "short-a");

    let expect =
        identity(Uuid::parse_str(recorded["agent"].as_str().expect("an agent")).expect("an agent"));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    // The grid answers nothing: the empty search's zero matches. The short
    // name never reaches it (MapSearchModule.cs 104-113).
    let world = WorldMap::start(
        Arc::new(CellsInRectangle::default()) as Arc<dyn crate::MapBlockSource>,
        Arc::new(NamedRows::default()) as Arc<dyn crate::MapNameSource>,
        Uuid::from_u128(3),
        "Region".to_owned(),
    );
    state.map_blocks = Some(CircuitWorldMap::new(world, expect.agent_id));

    let io = FakeIo::default();
    // The empty search first, the short name second: the queue is FIFO and
    // the worker answers one search at a time, in order.
    let mut first = MapNameRequest::default();
    first.agent_data.agent_id = expect.agent_id;
    first.agent_data.session_id = expect.session_id;
    first.agent_data.flags = 2;
    first.name_data.name = b"abc\0".to_vec();
    handle_packet(&mut state, &io, &expect, &wire(&first, 1, &[])).await;
    let mut second = MapNameRequest::default();
    second.agent_data.agent_id = expect.agent_id;
    second.agent_data.session_id = expect.session_id;
    second.agent_data.flags = 0;
    second.name_data.name = b"a\0".to_vec();
    // The second reliable packet carries the next sequence: a replayed one is
    // dropped as a duplicate before dispatch.
    handle_packet(&mut state, &io, &expect, &wire(&second, 2, &[])).await;

    assert!(io.sent.lock().unwrap().is_empty());
    let mut land: Vec<Vec<u8>> = Vec::new();
    let mut task: Vec<Vec<u8>> = Vec::new();
    for _ in 0..200 {
        state.drain_map_blocks().await.unwrap();
        land = state
            .pending_land
            .iter()
            .map(|payload| payload.bytes.clone())
            .collect();
        task = state
            .pending_task
            .iter()
            .map(|payload| payload.bytes.clone())
            .collect();
        if land.len() == 2 && task.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(land.len(), 2, "one closing-block reply per search");
    assert_eq!(task.len(), 2, "one alert per search");

    let empty_land = recorded_payloads(&empty, &recorded, "land_category");
    let empty_task = recorded_payloads(&empty, &recorded, "task_category");
    let short_land = recorded_payloads(&short, &recorded, "land_category");
    let short_task = recorded_payloads(&short, &recorded, "task_category");
    assert_eq!(
        vec![land[0].clone(), land[1].clone()],
        [empty_land[0].clone(), short_land[0].clone()],
        "each reply is its case's Land datagram past the header"
    );
    assert_eq!(
        vec![task[0].clone(), task[1].clone()],
        [empty_task[0].clone(), short_task[0].clone()],
        "each alert is its case's Task datagram past the header"
    );

    // What the byte compare does not give a reading: the agent alert is the
    // viewer's own, modal, with the pin's text; the short-name alert is the
    // plain viewer alert with its text.
    let mut alert_head = Vec::new();
    AgentAlertMessage::ID.encode(&mut alert_head);
    let agent_alert = AgentAlertMessage::decode(&task[0][alert_head.len()..]).unwrap();
    assert_eq!(agent_alert.agent_data.agent_id, expect.agent_id);
    assert!(
        agent_alert.alert_data.modal,
        "the empty search's alert is modal"
    );
    assert_eq!(
        ferroan_protocol::field_str(&agent_alert.alert_data.message),
        "No regions found with that name."
    );
    let mut plain_head = Vec::new();
    AlertMessage::ID.encode(&mut plain_head);
    let plain = AlertMessage::decode(&task[1][plain_head.len()..]).unwrap();
    assert_eq!(
        ferroan_protocol::field_str(&plain.alert_data.message),
        "Use a search string with at least 3 characters"
    );
}

#[tokio::test]
async fn a_nan_throttle_blob_keeps_the_circuit_sending() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let before = state.throttle.view();
    let mut blob = ferroan_bot::throttle::initial_throttle_bytes();
    blob[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
    let expect = identity(Uuid::from_u128(1));
    let mut message = AgentThrottle::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.circuit_code = expect.circuit_code;
    message.throttle.throttles = blob;
    let bytes = wire(&message, 1, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(state.throttle.view(), before);
    state.pending_task.push_back(Payload {
        bytes: vec![0xff, 0xff, 0x00, 0x02, 4],
        coding: Coding::Plain,
        reliable: true,
    });
    release_throttled(&mut state, &io).await;
}

fn message_ids(io: &FakeIo) -> Vec<ferroan_protocol::MsgId> {
    io.sent
        .lock()
        .unwrap()
        .iter()
        .map(|bytes| parse_packet(bytes).unwrap().id)
        .collect()
}

impl crate::EntityUpdates for ferroan_scene::terse::ViewerFeed {
    fn has_updates(&self) -> bool {
        self.has_avatar_terse()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        for block in self.take_terse(batch.budget()) {
            batch.push_terse(&block);
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket> {
        // This frame has only the sender, with coarse locations disabled:
        // the only avatar packets are its own animations, which this test
        // does not send.
        assert!(
            self.take_avatar_packets(max)
                .iter()
                .all(|packet| matches!(packet, ferroan_scene::AvatarPacket::Animations { .. }))
        );
        Vec::new()
    }

    fn take_land_pass(&self) -> bool {
        ferroan_scene::terse::ViewerFeed::take_land_pass(self)
    }
}

#[tokio::test]
async fn local_teleport_stays_behind_the_frames_preteleport_terse() {
    use ferroan_protocol::msgs::{ImprovedTerseObjectUpdate, TeleportLocal, TeleportStart};
    use ferroan_scene::{AvatarLook, Presence, TerrainFrame, ViewerLink};

    let start = [128.0, 128.0, ferroan_scene::AVATAR_SIZE_Z];
    let (mut state, expect, io) = seated_teleport(crate::teleport::TeleportRegion::flat(start));
    let frame = TerrainFrame::start_without_map().unwrap();
    let feed = frame.new_feed();
    let wake = feed.wake();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(true.into()),
        // `UseCircuitCode` opened it: an inactive client gets no terse
        // update (`ScenePresence.cs` 4189–4206).
        circuit_open: Arc::new(true.into()),
        look: Arc::new(AvatarLook {
            first_name: "Test".into(),
            last_name: "User".into(),
            title: String::new(),
            visual_params: vec![],
            texture: vec![],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: ferroan_scene::DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    let local_id = frame
        .attach(expect.agent_id, link)
        .unwrap()
        .wait()
        .await
        .unwrap();
    let pose = Presence {
        position: start,
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [0.0; 3],
        control_flags: 0,
        draw_distance: 128.0,
    };
    frame
        .arrive(expect.agent_id, pose, [1.0, 0.0, 0.0])
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame.handshake_reply(expect.agent_id, 0x7).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !feed.has_updates() {
            wake.notified().await;
        }
    })
    .await
    .unwrap();
    state.feed = Some(EntityFeed {
        updates: feed,
        wake,
    });
    state.login_scene = Some(Arc::new(move |agent, call| {
        let SceneCall::Teleport(request) = call else {
            panic!("expected a local teleport")
        };
        let moved = frame
            .teleport_local(
                agent,
                ferroan_scene::LocalTeleport {
                    position: request.position,
                    velocity: [0.0; 3],
                    look_at: request.look_at,
                    flags: request.flags,
                    half_height: request.half_height,
                    default_landing: request.default_landing,
                    size_x: request.size_x,
                    size_y: request.size_y,
                },
            )
            .unwrap();
        SceneAnswer::wait(async move {
            let moved = moved.wait().await.unwrap();
            Ok(SceneReply::Moved(SceneMove {
                position: moved.pose.position,
                look_at: moved.look_at,
                flags: moved.flags,
            }))
        })
    }));
    // Hold Task while the normal send loop picks up and encodes the frame's pose.
    state.advance_throttle(Duration::from_secs(1));
    assert!(
        state
            .throttle
            .try_spend(TASK, 1_000_000, state.throttle_clock.now_secs())
    );
    state.maintain(&io).await.unwrap();
    assert_eq!(state.pending_task.len(), 1);
    let request = teleport_request(expect, 0, [40.0, 200.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    let order = [
        TeleportStart::ID,
        ImprovedTerseObjectUpdate::ID,
        TeleportLocal::ID,
    ];
    let sent = || {
        io.sent
            .lock()
            .unwrap()
            .iter()
            .map(|bytes| parse_packet(bytes).unwrap())
            .filter(|packet| order.contains(&packet.id))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sent().iter().map(|p| p.id).collect::<Vec<_>>(),
        [TeleportStart::ID]
    );
    state.advance_throttle(Duration::from_secs(600));
    release_throttled(&mut state, &io).await;
    let packets = sent();
    assert_eq!(
        packets.iter().take(3).map(|p| p.id).collect::<Vec<_>>(),
        order
    );
    let terse = packets[1].decode::<ImprovedTerseObjectUpdate>().unwrap();
    let block = &terse.object_data[0].data;
    assert_eq!(block[..4], local_id.to_le_bytes());
    assert_eq!(block[22..26], start[0].to_le_bytes());
    assert_eq!(block[26..30], start[1].to_le_bytes());
    assert_eq!(block[30..34], start[2].to_le_bytes());
    assert_eq!(
        packets[2]
            .decode::<TeleportLocal>()
            .unwrap()
            .info
            .position
            .to_array(),
        [40.0, 200.0, 30.0]
    );
    // A later frame may already have offered another terse at the landing.
    for packet in &packets[3..] {
        let update = packet.decode::<ImprovedTerseObjectUpdate>().unwrap();
        for block in &update.object_data {
            assert_eq!(block.data[22..26], 40.0_f32.to_le_bytes());
            assert_eq!(block.data[26..30], 200.0_f32.to_le_bytes());
        }
    }
}

/// The region's feed adapter, narrowed to the money test: it forwards the
/// terse pass and converts the three money shapes the way the region's
/// `SceneFeed` does, and drops the rest — this frame has only the sender, and
/// the test reads only the money answers.
struct MoneyFeed {
    inner: Arc<ferroan_scene::terse::ViewerFeed>,
}

impl crate::EntityUpdates for MoneyFeed {
    fn has_updates(&self) -> bool {
        self.inner.has_avatar_terse()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        for block in self.inner.take_terse(batch.budget()) {
            batch.push_terse(&block);
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket> {
        self.inner
            .take_avatar_packets(max)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::EconomyData(data) => {
                    Some(AvatarPacket::EconomyData(data))
                }
                ferroan_scene::AvatarPacket::MoneyBalanceReply(reply) => {
                    Some(AvatarPacket::MoneyBalanceReply(reply))
                }
                ferroan_scene::AvatarPacket::PayPriceReply(reply) => {
                    Some(AvatarPacket::PayPriceReply(reply))
                }
                ferroan_scene::AvatarPacket::Alert(text) => {
                    Some(AvatarPacket::Alert(crate::alert_message(&text)))
                }
                _ => None,
            })
            .collect()
    }

    fn take_land_pass(&self) -> bool {
        self.inner.take_land_pass()
    }
}

/// The money answers through the real circuit, against the pin's captures in
/// `fixtures/money` (the money oracle records them): the shipped
/// `EconomyData` at the region's default capacity, the matching
/// `MoneyBalanceReply` at the captured ids, the mismatch alert the module's
/// branch sends when the frame is handed those ids directly — the circuit's
/// own gate drops a mismatched request before the module, as `LLUDPServer`
/// 1327–1330 does, and the region harness's mismatch test proves that half —
/// and the customised `EconomyData` carrying the configured prices and a
/// distinctive capacity. Each circuit datagram matches its fixture's number,
/// reliable and zerocoded bits and decoded body; each fixture re-encodes byte
/// for byte from its own decode through Ferroan's writer; each `.sha256`
/// covers the fixture's text and bytes.
#[tokio::test]
async fn the_money_answers_match_the_captured_datagrams() {
    use ferroan_protocol::msgs::{
        AlertMessage, EconomyData, EconomyDataRequest, MoneyBalanceReply, MoneyBalanceRequest,
    };
    use ferroan_scene::{AvatarLook, TerrainFrame, ViewerLink};
    use sha2::{Digest, Sha256};

    let reply_bin = include_bytes!("../../../fixtures/money/reply.bin");
    let reply_txt = include_str!("../../../fixtures/money/reply.txt");
    let reply_sha = include_str!("../../../fixtures/money/reply.sha256");
    let alert_bin = include_bytes!("../../../fixtures/money/alert.bin");
    let alert_txt = include_str!("../../../fixtures/money/alert.txt");
    let alert_sha = include_str!("../../../fixtures/money/alert.sha256");
    let economy_bin = include_bytes!("../../../fixtures/money/economy.bin");
    let economy_txt = include_str!("../../../fixtures/money/economy.txt");
    let economy_sha = include_str!("../../../fixtures/money/economy.sha256");
    let custom_bin = include_bytes!("../../../fixtures/money/economy-custom.bin");
    let custom_txt = include_str!("../../../fixtures/money/economy-custom.txt");
    let custom_sha = include_str!("../../../fixtures/money/economy-custom.sha256");

    // The ids the captures were taken with: the circuit's session is
    // `Uuid::from_u128(2)`, the captured agent `0x1111…` and the captured
    // transaction `0x3333…`.
    let agent = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    let transaction = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
    let stranger = Uuid::from_u128(0x9999_9999_9999_9999_9999_9999_9999_9999);
    let expect = identity(agent);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();

    let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
    let feed = frame.new_feed();
    let wake = feed.wake();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(true.into()),
        circuit_open: Arc::new(true.into()),
        look: Arc::new(AvatarLook {
            first_name: "Test".into(),
            last_name: "User".into(),
            title: String::new(),
            visual_params: vec![],
            texture: vec![],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: ferroan_scene::DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    frame
        .attach(expect.agent_id, link)
        .unwrap()
        .wait()
        .await
        .unwrap();
    state.feed = Some(EntityFeed {
        updates: Arc::new(MoneyFeed {
            inner: Arc::clone(&feed),
        }),
        wake,
    });
    let routed = Arc::clone(&frame);
    state.login_scene = Some(Arc::new(move |agent, call| {
        let result: crate::circuit::SceneResult = match call {
            SceneCall::EconomyDataRequest => {
                routed.economy_data_request(agent).unwrap();
                Ok(SceneReply::Applied)
            }
            SceneCall::MoneyBalance {
                client_session,
                request_agent,
                request_session,
                transaction_id,
            } => {
                routed
                    .money_balance_request(
                        agent,
                        client_session,
                        request_agent,
                        request_session,
                        transaction_id,
                    )
                    .unwrap();
                Ok(SceneReply::Applied)
            }
            other => panic!("unexpected scene call {other:?}"),
        };
        result.into()
    }));

    // The shipped region answers both requests on the open circuit.
    let mut request = MoneyBalanceRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.money_data.transaction_id = transaction;
    handle_packet(&mut state, &io, &expect, &wire(&request, 3, &[])).await;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &wire(&EconomyDataRequest::default(), 4, &[]),
    )
    .await;

    let (reply, _) = pump_for(&mut state, &io, MoneyBalanceReply::ID, 0, None).await;
    let (economy, after_economy) = pump_for(&mut state, &io, EconomyData::ID, 0, None).await;
    same_body(&reply, reply_bin, "reply");
    same_body(&economy, economy_bin, "economy");

    // The mismatch alert: the frame is handed the ids directly, the way the
    // module's handler receives a request the circuit let through.
    frame
        .money_balance_request(
            expect.agent_id,
            expect.session_id,
            stranger,
            expect.session_id,
            transaction,
        )
        .unwrap();
    let (alert, _) = pump_for(&mut state, &io, AlertMessage::ID, 0, None).await;
    same_body(&alert, alert_bin, "alert");

    // The customised section: the configured prices and a distinctive
    // capacity reach the packet.
    let region = ferroan_scene::parcels::ParcelRegion {
        object_capacity: 777,
        ..Default::default()
    };
    frame
        .set_parcel_region(region)
        .unwrap()
        .wait()
        .await
        .unwrap();
    frame
        .set_money_config(ferroan_scene::money::MoneyModuleConfig {
            enabled: true,
            sell_enabled: false,
            price_energy_unit: 1,
            price_group_create: -2,
            price_object_claim: 2,
            price_object_rent: 11.5,
            price_object_scale_factor: 12.0,
            price_parcel_claim: 5,
            price_parcel_claim_factor: 1.5,
            price_parcel_rent: 13,
            price_public_object_decay: 3,
            price_public_object_delete: 4,
            price_rent_light: 8,
            price_upload: 7,
            teleport_min_price: 9,
            teleport_price_exponent: 2.5,
            energy_efficiency: 0.5,
        })
        .unwrap()
        .wait()
        .await
        .unwrap();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &wire(&EconomyDataRequest::default(), 5, &[]),
    )
    .await;
    // The scan skips the shipped economy's datagram: the reliable window
    // resends it byte for byte, and the custom answer is the next one.
    let (custom, _) = pump_for(
        &mut state,
        &io,
        EconomyData::ID,
        after_economy,
        Some(&economy),
    )
    .await;
    same_body(&custom, custom_bin, "economy-custom");

    // Every capture re-encodes byte for byte through Ferroan's writer, and
    // every digest covers its text and bytes.
    reencodes::<MoneyBalanceReply>(reply_bin, "reply");
    reencodes::<EconomyData>(economy_bin, "economy");
    reencodes::<AlertMessage>(alert_bin, "alert");
    reencodes::<EconomyData>(custom_bin, "economy-custom");
    for (name, txt, bytes, sha) in [
        ("reply", reply_txt, &reply_bin[..], reply_sha),
        ("alert", alert_txt, &alert_bin[..], alert_sha),
        ("economy", economy_txt, &economy_bin[..], economy_sha),
        ("economy-custom", custom_txt, &custom_bin[..], custom_sha),
    ] {
        let mut hasher = Sha256::new();
        hasher.update(txt);
        hasher.update(bytes);
        assert_eq!(
            sha.trim(),
            format!("{:x}", hasher.finalize()),
            "{name}'s digest does not cover its text and bytes"
        );
    }
    state.advance_throttle(Duration::from_secs(5));
    release_throttled(&mut state, &io).await;
}

/// Q615: the pay price answers through the real circuit, against the pin's
/// captures in `fixtures/money` (the money oracle records them): the default
/// five −2s a part that never set a price carries, a priced part's values,
/// and a child part's answer with its linkset root's values and the child's
/// id echoed. The frame holds the three groups the captures were seeded
/// with, and the seated agent is a root presence — `LocateSceneClientIn`
/// (615–627) finds no scene for a child or an absent one, and the frame
/// test proves that half. Each circuit datagram matches its fixture's
/// number, reliable and zerocoded bits and decoded body; each fixture
/// re-encodes byte for byte from its own decode through Ferroan's writer;
/// each `.sha256` covers the fixture's text and bytes.
#[tokio::test]
async fn the_pay_price_answers_match_the_captured_datagrams() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::{PayPriceReply, RequestPayPrice};
    use ferroan_scene::{AvatarLook, ObjectGroup, Presence, TerrainFrame, ViewerLink, blank_part};
    use sha2::{Digest, Sha256};

    let payprice_bin = include_bytes!("../../../fixtures/money/payprice.bin");
    let payprice_txt = include_str!("../../../fixtures/money/payprice.txt");
    let payprice_sha = include_str!("../../../fixtures/money/payprice.sha256");
    let custom_bin = include_bytes!("../../../fixtures/money/payprice-custom.bin");
    let custom_txt = include_str!("../../../fixtures/money/payprice-custom.txt");
    let custom_sha = include_str!("../../../fixtures/money/payprice-custom.sha256");
    let child_bin = include_bytes!("../../../fixtures/money/payprice-child.bin");
    let child_txt = include_str!("../../../fixtures/money/payprice-child.txt");
    let child_sha = include_str!("../../../fixtures/money/payprice-child.sha256");

    // The ids and prices the oracle seeded its scene with.
    let default_uuid = Uuid::from_u128(0x6150_0001);
    let custom_uuid = Uuid::from_u128(0x6150_0002);
    let root_uuid = Uuid::from_u128(0x6150_0003);
    let child_uuid = Uuid::from_u128(0x6150_0004);
    let priced = |id: u128, pay: [i32; 5]| {
        let mut part = blank_part();
        part.uuid = Uuid::from_u128(id);
        part.pay_price = pay;
        part.shape.pcode = 9;
        part.shape.scale = [1.0, 1.0, 1.0];
        part
    };
    let root = priced(root_uuid.as_u128(), [10, 20, 30, 40, 50]);
    let mut child = priced(child_uuid.as_u128(), [90, 91, 92, 93, 94]);
    child.link_num = 1;
    let groups = Arc::new(vec![
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, child],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![priced(default_uuid.as_u128(), [-2; 5])],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![priced(custom_uuid.as_u128(), [100, 200, 300, 400, 500])],
        },
    ]);

    let agent = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
    let expect = identity(agent);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();

    let frame = Arc::new(TerrainFrame::with_objects(None, groups, None).unwrap());
    let feed = frame.new_feed();
    let wake = feed.wake();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(true.into()),
        circuit_open: Arc::new(true.into()),
        look: Arc::new(AvatarLook {
            first_name: "Test".into(),
            last_name: "User".into(),
            title: String::new(),
            visual_params: vec![],
            texture: vec![],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: ferroan_scene::DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    frame
        .attach(expect.agent_id, link)
        .unwrap()
        .wait()
        .await
        .unwrap();
    // The seat makes the agent a root presence: `LocateSceneClientIn`
    // finds no scene for a child or an absent one.
    frame
        .arrive(
            expect.agent_id,
            Presence {
                position: [128.0, 128.0, 25.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                control_flags: 0,
                draw_distance: 128.0,
            },
            [1.0, 0.0, 0.0],
        )
        .unwrap()
        .wait()
        .await
        .unwrap();
    state.feed = Some(EntityFeed {
        updates: Arc::new(MoneyFeed {
            inner: Arc::clone(&feed),
        }),
        wake,
    });
    let routed = Arc::clone(&frame);
    state.login_scene = Some(Arc::new(move |agent, call| {
        let result: crate::circuit::SceneResult = match call {
            SceneCall::RequestPayPrice { object_id } => {
                routed.request_pay_price(agent, object_id).unwrap();
                Ok(SceneReply::Applied)
            }
            other => panic!("unexpected scene call {other:?}"),
        };
        result.into()
    }));

    // The three requests, in the captures' order.
    for (sequence, object_id) in [(3, default_uuid), (4, custom_uuid), (5, child_uuid)] {
        let mut request = RequestPayPrice::default();
        request.object_data.object_id = object_id;
        handle_packet(&mut state, &io, &expect, &wire(&request, sequence, &[])).await;
    }

    // Each reply is found by the id it echoes: the reliable window rewrites
    // the earlier ones, and only the object id tells them apart.
    let (default_reply, after_default) = pump_pay_price(&mut state, &io, 0, default_uuid).await;
    let (custom_reply, after_custom) =
        pump_pay_price(&mut state, &io, after_default, custom_uuid).await;
    let (child_reply, _) = pump_pay_price(&mut state, &io, after_custom, child_uuid).await;

    same_body(&default_reply, payprice_bin, "payprice");
    same_body(&custom_reply, custom_bin, "payprice-custom");
    same_body(&child_reply, child_bin, "payprice-child");

    // The captures' header facts on the datagrams the circuit emitted
    // themselves, not only through `same_body`'s comparison with the
    // fixtures: the reliable bit is on and the zerocoded bit is off, as
    // the packet class and the template say. A reply Ferroan wrote
    // unreliable or zero-coded fails here on its own bytes.
    for (name, bytes) in [
        ("payprice", &default_reply),
        ("payprice-custom", &custom_reply),
        ("payprice-child", &child_reply),
    ] {
        let packet = parse_packet(bytes).unwrap();
        assert_ne!(
            packet.flags & PacketFlags::RELIABLE,
            0,
            "{name}: the emitted reply is not reliable"
        );
        assert_eq!(
            packet.flags & PacketFlags::ZEROCODED,
            0,
            "{name}: the emitted reply is zero-coded"
        );
    }

    // The decoded fields, so a fixture swap cannot pass silently: the
    // default answers the five −2s, the priced part its values, and the
    // child the root's with the child's id.
    let decoded = parse_packet(&default_reply).unwrap();
    let reply = decoded.decode::<PayPriceReply>().unwrap();
    assert_eq!(reply.object_data.object_id, default_uuid);
    assert_eq!(reply.object_data.default_pay_price, -2);
    assert_eq!(
        reply
            .button_data
            .iter()
            .map(|b| b.pay_button)
            .collect::<Vec<_>>(),
        [-2, -2, -2, -2]
    );
    let decoded = parse_packet(&custom_reply).unwrap();
    let reply = decoded.decode::<PayPriceReply>().unwrap();
    assert_eq!(reply.object_data.object_id, custom_uuid);
    assert_eq!(reply.object_data.default_pay_price, 100);
    assert_eq!(
        reply
            .button_data
            .iter()
            .map(|b| b.pay_button)
            .collect::<Vec<_>>(),
        [200, 300, 400, 500]
    );
    let decoded = parse_packet(&child_reply).unwrap();
    let reply = decoded.decode::<PayPriceReply>().unwrap();
    assert_eq!(reply.object_data.object_id, child_uuid);
    assert_eq!(reply.object_data.default_pay_price, 10);
    assert_eq!(
        reply
            .button_data
            .iter()
            .map(|b| b.pay_button)
            .collect::<Vec<_>>(),
        [20, 30, 40, 50]
    );

    // The captures' header facts: the number, the reliable bit on and the
    // zerocoded bit off, as the packet class and the template say.
    for (name, bytes) in [
        ("payprice", payprice_bin),
        ("payprice-custom", custom_bin),
        ("payprice-child", child_bin),
    ] {
        let packet = parse_packet(bytes).unwrap();
        assert_eq!(packet.id, PayPriceReply::ID, "{name}: the number moved");
        assert_ne!(
            packet.flags & PacketFlags::RELIABLE,
            0,
            "{name}: the reliable bit moved"
        );
        assert_eq!(
            packet.flags & PacketFlags::ZEROCODED,
            0,
            "{name}: the capture is zero-coded"
        );
    }

    // Every capture re-encodes byte for byte through Ferroan's writer, and
    // every digest covers its text and bytes.
    reencodes::<PayPriceReply>(payprice_bin, "payprice");
    reencodes::<PayPriceReply>(custom_bin, "payprice-custom");
    reencodes::<PayPriceReply>(child_bin, "payprice-child");
    for (name, txt, bytes, sha) in [
        ("payprice", payprice_txt, &payprice_bin[..], payprice_sha),
        ("payprice-custom", custom_txt, &custom_bin[..], custom_sha),
        ("payprice-child", child_txt, &child_bin[..], child_sha),
    ] {
        let mut hasher = Sha256::new();
        hasher.update(txt);
        hasher.update(bytes);
        assert_eq!(
            sha.trim(),
            format!("{:x}", hasher.finalize()),
            "{name}'s digest does not cover its text and bytes"
        );
    }
    state.advance_throttle(Duration::from_secs(5));
    release_throttled(&mut state, &io).await;
}

/// Pumps the circuit until a `PayPriceReply` carrying `object_id` appears
/// at or after `from`, and returns its bytes and the scan point after it.
async fn pump_pay_price(
    state: &mut State,
    io: &FakeIo,
    from: usize,
    object_id: Uuid,
) -> (Vec<u8>, usize) {
    use ferroan_protocol::msgs::PayPriceReply;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        state.advance_throttle(Duration::from_millis(50));
        state.maintain(io).await.unwrap();
        let found = io
            .sent
            .lock()
            .unwrap()
            .iter()
            .enumerate()
            .skip(from)
            .find(|(_, bytes)| {
                parse_packet(bytes).map(|packet| {
                    packet.id == PayPriceReply::ID
                        && packet
                            .decode::<PayPriceReply>()
                            .map(|reply| reply.object_data.object_id == object_id)
                            .unwrap_or(false)
                }) == Ok(true)
            })
            .map(|(index, bytes)| (bytes.clone(), index + 1));
        if let Some((bytes, next)) = found {
            return (bytes, next);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the pay price reply for {object_id} did not arrive"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Pumps the circuit until a datagram with `id` appears at or after `from`
/// and is not the skipped one, and returns its bytes and the scan point
/// after it.
async fn pump_for(
    state: &mut State,
    io: &FakeIo,
    id: ferroan_protocol::MsgId,
    from: usize,
    skip: Option<&[u8]>,
) -> (Vec<u8>, usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        state.advance_throttle(Duration::from_millis(50));
        state.maintain(io).await.unwrap();
        let found = io
            .sent
            .lock()
            .unwrap()
            .iter()
            .enumerate()
            .skip(from)
            .find(|(_, bytes)| {
                skip.map(|skip| bytes.as_slice() != skip).unwrap_or(true)
                    && parse_packet(bytes).map(|packet| packet.id) == Ok(id)
            })
            .map(|(index, bytes)| (bytes.clone(), index + 1));
        if let Some((bytes, next)) = found {
            return (bytes, next);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "packet {id:?} did not arrive"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The circuit's datagram and the pin's capture: the same number, the same
/// reliable and zerocoded bits, the same decoded body. The capture's
/// sequence and any acks the circuit appended are the circuit's own;
/// everything the money path wrote is compared.
fn same_body(sent: &[u8], captured: &[u8], what: &str) {
    use ferroan_protocol::PacketFlags;
    let packet = parse_packet(sent).unwrap();
    let fixture = parse_packet(captured).unwrap();
    assert_eq!(packet.id, fixture.id, "{what}: the number moved");
    assert_eq!(
        packet.flags & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        fixture.flags & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        "{what}: the flag bits moved"
    );
    assert_eq!(packet.body, fixture.body, "{what}: the body moved");
}

/// The capture re-encodes byte for byte through Ferroan's writer: the
/// decoder and the encoder agree with the pin's serializer on every field.
fn reencodes<M: ferroan_protocol::Msg>(captured: &[u8], what: &str) {
    use ferroan_protocol::PacketFlags;
    let packet = parse_packet(captured).unwrap();
    let mut rebuilt = Vec::new();
    build_packet(
        &packet.decode::<M>().unwrap(),
        packet.sequence,
        packet.flags & PacketFlags::RELIABLE != 0,
        packet.flags & PacketFlags::RESENT != 0,
        &packet.acks,
        &mut rebuilt,
    );
    assert_eq!(rebuilt, captured, "{what}: the capture does not re-encode");
}

#[tokio::test(start_paused = true)]
async fn local_teleport_after_arrival_with_land_and_task_backlogs_matches_csharp() {
    use ferroan_protocol::msgs::{
        AgentMovementComplete, TeleportFailed, TeleportLocal, TeleportStart,
    };

    let capture =
        ferroan_capture::read_capture(include_bytes!("../../../fixtures/captures/session.cap"))
            .unwrap();
    let pair: Vec<_> = capture
        .iter()
        .filter(|r| r.kind == ferroan_capture::Kind::UdpOut)
        .filter_map(|r| parse_packet(&r.bytes).ok())
        .filter(|p| !p.resent() && [TeleportStart::ID, TeleportLocal::ID].contains(&p.id))
        .take(2)
        .collect();
    assert_eq!(pair[0].id, TeleportStart::ID);
    let local = pair[1].decode::<TeleportLocal>().unwrap();
    let expect = identity(local.info.agent_id);
    for name_count in [0, MAX_UNACKED] {
        let arrival = ArrivalConfig {
            land: vec![
                crate::LandLayer {
                    kind: 0x4c,
                    data: vec![0x77; 128]
                };
                256
            ],
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(captured_config(), arrival);
        state.peer = Some(peer());
        let io = FakeIo::default();
        state.login_scene = Some(recording_scene(Arc::default()));
        handle_packet(&mut state, &io, &expect, &movement(expect, 1, &[])).await;
        assert!(message_ids(&io).contains(&AgentMovementComplete::ID));
        for _ in 0..256 {
            state.advance_throttle(Duration::from_millis(200));
            state.maintain(&io).await.unwrap();
            if state.unacked.len() > ACK_STALL {
                break;
            }
        }
        assert_eq!(state.unacked.len(), ACK_STALL + 1);
        assert!(!state.pending_land.is_empty());
        for n in 0..name_count {
            state
                .enqueue_name(
                    Uuid::from_u128(n as u128 + 1),
                    &UserName::new("Test", "User"),
                )
                .unwrap();
        }
        let request = teleport_request(expect, 0, local.info.position.to_array(), 2);
        handle_packet(&mut state, &io, &expect, &request).await;
        let ids = message_ids(&io);
        assert!(ids.contains(&TeleportStart::ID));
        assert!(!ids.contains(&TeleportFailed::ID));
        assert!(!ids.contains(&TeleportLocal::ID));
        // Acknowledge only datagrams delivered to this viewer.
        let mut acknowledged = 0;
        for tick in 0..256 {
            let acks = {
                let sent = io.sent.lock().unwrap();
                let acks = sent[acknowledged..]
                    .iter()
                    .map(|b| parse_packet(b).unwrap())
                    .filter(|p| p.reliable())
                    .map(|p| p.sequence)
                    .collect::<Vec<_>>();
                acknowledged = sent.len();
                acks
            };
            let ack = PacketAck {
                packets: acks
                    .into_iter()
                    .map(|id| packet_ack::Packets { id })
                    .collect(),
                omitted_trailing_blocks: 0,
            };
            let mut bytes = Vec::new();
            build_packet(&ack, tick + 3, false, false, &[], &mut bytes);
            handle_packet(&mut state, &io, &expect, &bytes).await;
            state.advance_throttle(Duration::from_millis(200));
            state.maintain(&io).await.unwrap();
            if state.pending_task.is_empty() {
                break;
            }
        }
        let sent = io.sent.lock().unwrap();
        let actual: Vec<_> = sent
            .iter()
            .map(|b| parse_packet(b).unwrap())
            .filter(|p| [TeleportStart::ID, TeleportLocal::ID].contains(&p.id))
            .collect();
        assert_eq!(actual.len(), 2);
        for (packet, reference) in actual.iter().zip(&pair) {
            assert_eq!(packet.id, reference.id);
            assert_eq!(packet.body, reference.body);
            let flags =
                ferroan_protocol::PacketFlags::RELIABLE | ferroan_protocol::PacketFlags::ZEROCODED;
            assert_eq!(packet.flags & flags, reference.flags & flags);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn only_unsent_local_teleports_consume_the_teleport_bound() {
    use ferroan_protocol::msgs::{TeleportFailed, TeleportStart};
    let (mut state, expect, io) =
        seated_teleport(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]));
    let poses = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&poses)));
    let first = [40.0, 200.0, 30.0];
    for n in 0..MAX_PENDING_TELEPORTS {
        let request = teleport_request(expect, 0, first, n as u32 + 1);
        handle_packet(&mut state, &io, &expect, &request).await;
        let start = parse_packet(io.sent.lock().unwrap().last().unwrap()).unwrap();
        assert_eq!(start.id, TeleportStart::ID);
        state.unacked.acknowledge([start.sequence]);
    }
    let next = [41.0, 201.0, 30.0];
    let last = MAX_PENDING_TELEPORTS as u32 + 1;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &teleport_request(expect, 0, next, last),
    )
    .await;
    assert_eq!(message_ids(&io).last(), Some(&TeleportFailed::ID));
    assert_eq!(poses.lock().unwrap()[&expect.agent_id], first);

    state.advance_throttle(Duration::from_secs(1));
    state.maintain(&io).await.unwrap();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &teleport_request(expect, 0, next, last + 1),
    )
    .await;
    assert_eq!(message_ids(&io).last(), Some(&TeleportStart::ID));
    assert_eq!(poses.lock().unwrap()[&expect.agent_id], next);
}

#[tokio::test]
async fn local_teleport_lands_and_moves_the_chat_seat() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let shared = region.position.clone();
    let (mut state, expect, io) = seated_teleport(region);
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let places = Arc::new(Mutex::new(HashMap::<Uuid, [f32; 3]>::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let request = teleport_request(expect, 0, [40.0, 200.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    release_throttled(&mut state, &io).await;
    assert_eq!(
        message_ids(&io),
        vec![
            ferroan_protocol::msgs::TeleportStart::ID,
            ferroan_protocol::msgs::TeleportLocal::ID,
        ]
    );
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let packet = parse_packet(&bytes).unwrap();
    let local = packet
        .decode::<ferroan_protocol::msgs::TeleportLocal>()
        .unwrap();
    assert!(packet.reliable());
    assert_eq!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
    assert_eq!(local.info.agent_id, expect.agent_id);
    assert_eq!(local.info.location_id, crate::teleport::LOCATION_ID);
    assert_eq!(local.info.position.to_array(), [40.0, 200.0, 30.0]);
    assert_eq!(local.info.look_at.to_array(), [1.0, 0.0, 0.0]);
    assert_eq!(local.info.teleport_flags, crate::teleport::VIA_LOCATION);
    assert_eq!(state.arrival.position, [40.0, 200.0, 30.0]);
    assert_eq!(*shared.lock().unwrap(), [40.0, 200.0, 30.0]);
    let heard = places
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert_eq!(
        heard.get(&expect.agent_id).copied(),
        Some([40.0, 200.0, 30.0])
    );
    chat.audience()
        .publish(expect.agent_id, 1, 0, "after", &heard);
    let crate::chat::ViewerBound::Chat(said) = state.chat.as_mut().unwrap().rx.try_recv().unwrap()
    else {
        panic!("expected chat from the moved seat");
    };
    assert_eq!(said.chat_data.position.to_array(), [40.0, 200.0, 30.0]);
}

#[tokio::test]
async fn a_return_landing_writes_the_scene_pose() {
    let expect = identity(Uuid::from_u128(4));
    let places = Arc::new(Mutex::new(HashMap::<Uuid, [f32; 3]>::new()));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let pose = crate::return_hop::ReturnPose {
        position: [128.0, 128.0, 30.0],
        look_at: [1.0, 0.0, 0.0],
        origin: Uuid::from_u128(8),
        ..crate::return_hop::ReturnPose::default()
    };
    state.finish_return(expect.agent_id, pose).await.unwrap();
    assert_eq!(state.arrival.position, [128.0, 128.0, 30.0]);
    assert_eq!(state.arrival.look_at, [1.0, 0.0, 0.0]);
    assert_eq!(
        places
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(&expect.agent_id)
            .copied(),
        Some([128.0, 128.0, 30.0])
    );
}

#[tokio::test]
async fn a_teleport_outside_the_region_or_while_frozen_fails() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let request = teleport_request(expect, 256, [10.0, 10.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    let failed = parse_packet(&io.sent.lock().unwrap()[0])
        .unwrap()
        .decode::<ferroan_protocol::msgs::TeleportFailed>()
        .unwrap();
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        crate::teleport::FAIL_PROCESS
    );
    assert!(
        message_ids(&io)
            .iter()
            .all(|id| *id != ferroan_protocol::msgs::TeleportLocal::ID)
    );

    let mut frozen = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    frozen.allow_movement = false;
    let (mut state, expect, io) = seated_teleport(frozen);
    let request = teleport_request(expect, 0, [40.0, 200.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    let failed = parse_packet(&io.sent.lock().unwrap()[0])
        .unwrap()
        .decode::<ferroan_protocol::msgs::TeleportFailed>()
        .unwrap();
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        crate::teleport::FAIL_FROZEN
    );
}

#[tokio::test]
async fn a_source_hop_takes_flight_and_pose_from_the_scene_departure() {
    for flying in [false, true] {
        let flags = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&flags);
        let hop = crate::source_hop::SourceHop::new(move |request, _out| {
            *seen.lock().unwrap() = Some((request.flags, request.pose));
            Box::pin(async {})
        });
        let expect = identity(Uuid::from_u128(1));
        let config = ArrivalConfig {
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            source_hop: Some(hop),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(captured_config(), config);
        state.peer = Some(peer());
        state.login_scene = Some(Arc::new(move |_agent, call| match call {
            SceneCall::Departure => Ok(SceneReply::Departure(crate::circuit::SceneDeparture {
                flying,
                pose: crate::source_hop::HopPose {
                    always_run: true,
                    center: [1.0, 2.0, 3.0],
                    head_rotation: [0.0, 0.0, 0.6, 0.8],
                    body_rotation: [0.0, 0.0, 0.8, 0.6],
                    animations: crate::AgentAnimations {
                        motion_state: 1,
                        ..crate::AgentAnimations::standing()
                    },
                },
                attachments: Vec::new(),
            }))
            .into(),
            _ => Err(crate::circuit::SceneRefused).into(),
        }));
        let io = FakeIo::default();
        let foreign = teleport_request(expect, 256, [10.0, 10.0, 30.0], 2);
        handle_packet(&mut state, &io, &expect, &foreign).await;
        for _ in 0..50 {
            if flags.lock().unwrap().is_some() {
                break;
            }
            tokio::task::yield_now().await;
        }
        let mut expected = crate::teleport::VIA_LOCATION;
        if flying {
            expected |= crate::teleport::IS_FLYING;
        }
        let (sent, pose) = flags.lock().unwrap().clone().unwrap();
        assert_eq!(sent, expected);
        // The frame's kept values, not the last raw AgentUpdate.
        assert!(pose.always_run);
        assert_eq!(pose.center, [1.0, 2.0, 3.0]);
        assert_eq!(pose.head_rotation, [0.0, 0.0, 0.6, 0.8]);
        assert_eq!(pose.body_rotation, [0.0, 0.0, 0.8, 0.6]);
        // And its animator, for `CopyTo`.
        assert_eq!(pose.animations.motion_state, 1);
    }
}

/// Q571i's departure leg: the scene's Departure answer's worn dress rides
/// `begin_hop_for`'s hop request verbatim — the pin's `CopyAttachments`
/// (`AttachmentsModule.cs` 315) is what fills `SceneDeparture.attachments`,
/// and the destination's receiver lands it (347).
#[tokio::test]
async fn the_departure_attachments_ride_the_source_hop() {
    let attachments = vec![
        crate::CrossAttachment {
            sog: "<SceneObjectGroup><SceneObject uuid=\"571f0000-0000-4000-8000-0000000000a1\" /></SceneObjectGroup>".to_string(),
            extra: "<ExtraFromItemID>571f0000-0000-4000-8000-0000000000b1</ExtraFromItemID>".to_string(),
            modified: false,
            state: String::new(),
        },
        crate::CrossAttachment {
            sog: "<SceneObjectGroup />".to_string(),
            extra: "<ExtraFromItemID />".to_string(),
            modified: true,
            state: "a peer's script state".to_string(),
        },
    ];
    let seen = Arc::new(Mutex::new(None));
    let capture = Arc::clone(&seen);
    let hop = crate::source_hop::SourceHop::new(move |request, _out| {
        *capture.lock().unwrap() = Some(request.attachments);
        Box::pin(async {})
    });
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
        source_hop: Some(hop),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let worn = attachments.clone();
    state.login_scene = Some(Arc::new(move |_agent, call| match call {
        SceneCall::Departure => Ok(SceneReply::Departure(crate::circuit::SceneDeparture {
            flying: false,
            pose: crate::source_hop::HopPose::default(),
            attachments: worn.clone(),
        }))
        .into(),
        _ => Err(crate::circuit::SceneRefused).into(),
    }));
    let io = FakeIo::default();
    let foreign = teleport_request(expect, 256, [10.0, 10.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &foreign).await;
    for _ in 0..50 {
        if seen.lock().unwrap().is_some() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        seen.lock().unwrap().clone().unwrap(),
        attachments,
        "the scene's worn dress rides the hop request verbatim"
    );
}

// ---- Q482c: the server-initiated teleport, the seat door ----

/// A home source that answers with whatever the test queued, in order.
#[derive(Clone)]
struct StubHome {
    outcomes: Arc<Mutex<VecDeque<HomeOutcome>>>,
}

impl StubHome {
    fn new(outcomes: Vec<HomeOutcome>) -> Self {
        Self {
            outcomes: Arc::new(Mutex::new(outcomes.into())),
        }
    }
}

impl HomeSource for StubHome {
    fn home(
        &self,
        _agent: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = HomeOutcome> + Send + '_>> {
        let outcome = self
            .outcomes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .pop_front()
            .unwrap_or(HomeOutcome::Failed);
        Box::pin(std::future::ready(outcome))
    }
}

/// A home source that counts its reads and answers `Failed` at once: the
/// count is how a read that should never spawn is observed.
struct CountingHome {
    calls: Arc<AtomicUsize>,
}

impl HomeSource for CountingHome {
    fn home(
        &self,
        _agent: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = HomeOutcome> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        Box::pin(std::future::ready(HomeOutcome::Failed))
    }
}

/// A home source whose reads stay in flight until the test releases the
/// gate: every read counts itself on arrival — synchronously, in the task
/// the circuit spawned — then subscribes to the gate and waits. The count
/// makes the circuit's concurrent-read bound observable; a closed gate ends
/// the wait the way a finished serve ends the read.
struct HeldHome {
    calls: Arc<AtomicUsize>,
    gate: tokio::sync::broadcast::Sender<()>,
}

/// One `ServerTeleport::Home` command through the door, the way the serve
/// loop's seat arm delivers it.
async fn send_home_command(state: &mut State, io: &FakeIo, expect: &CircuitExpect) {
    state
        .server_teleport_command(
            io,
            peer(),
            expect,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home),
        )
        .await
        .unwrap();
}

/// The `client.server-teleport-queue` drops the process-wide metrics carry,
/// read the way the region's counter-reading tests read theirs. The shared
/// [`crate::server_teleport::TELEPORT_METRICS`] mutex holds the tests that
/// fire this counter out of each other's window.
fn queue_drop_count(metrics: &str) -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
        ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE
    );
    metrics
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

impl HomeSource for HeldHome {
    fn home(
        &self,
        _agent: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = HomeOutcome> + Send + '_>> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        let mut gate = self.gate.subscribe();
        Box::pin(async move {
            let _ = gate.recv().await;
            HomeOutcome::Failed
        })
    }
}

/// The open seats the agent on the hub, the way the chat seat does: the
/// pending hub becomes the seat when the circuit code opens, a delivered
/// command comes back off the seat's queue, and a stranger's finds no seat.
#[tokio::test]
async fn the_open_seats_the_agent_on_the_teleport_hub() {
    // Not `seated_teleport`: that helper presets the peer, and the seat
    // opens on the circuit code's own arrival.
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    let io = FakeIo::default();
    let hub = ServerTeleportHub::new();
    state.pending_hub = Some(hub.clone());
    open_viewer(&mut state, &io, expect).await;
    assert!(state.pending_hub.is_none(), "the open took the hub");
    let seat = state
        .teleport_seat
        .as_mut()
        .expect("the open seated the agent");
    assert!(hub.deliver(expect.agent_id, ferroan_scene::ServerTeleport::Home));
    assert!(
        !hub.deliver(Uuid::from_u128(4242), ferroan_scene::ServerTeleport::Home),
        "a stranger's command finds no seat"
    );
    let command = seat.rx.try_recv().unwrap();
    assert!(matches!(
        command,
        ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home)
    ));
}

/// Q663: `PreStart`, the caller's `SendTeleportStart(16)` riding the agent's
/// seat ahead of the teleport itself (`EstateRequestHandler.cs` 162 and 196
/// at Pin10 `7dbaf74dd6`). The arm sends the caller's flags packet verbatim
/// and checks nothing of its own: the pin's `SendTeleportStart` is a
/// queue-and-send, and the caller gated the presence before it queued. The
/// second command with a different flag value is what kills a hardcoded one.
#[tokio::test]
async fn a_pre_start_command_sends_the_callers_start_packet_verbatim() {
    use ferroan_protocol::msgs::TeleportStart;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    for flags in [crate::teleport::VIA_LOCATION, 34] {
        state
            .server_teleport_command(&io, peer(), &expect, ServerTeleportCommand::PreStart(flags))
            .await
            .unwrap();
    }
    release_throttled(&mut state, &io).await;
    assert_eq!(
        message_ids(&io),
        vec![TeleportStart::ID, TeleportStart::ID],
        "one start packet per pre-start, nothing else"
    );
    let sent = io.sent.lock().unwrap().clone();
    for (bytes, flags) in [(&sent[0], crate::teleport::VIA_LOCATION), (&sent[1], 34)] {
        let start = parse_packet(bytes)
            .unwrap()
            .decode::<TeleportStart>()
            .unwrap();
        assert_eq!(
            start.info.teleport_flags, flags,
            "the caller's flags travel as passed"
        );
    }
}

/// Q663: the seat queue carries a pre-start and a door spec in the order
/// they queued, so the per-viewer wire order is the pin's — the 16 first,
/// then whatever the home resolution answers. The pre-start answers `false`
/// for a stranger exactly as the door spec does: one queue answers both.
#[tokio::test]
async fn the_seat_carries_a_pre_start_ahead_of_a_queued_door() {
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    let io = FakeIo::default();
    let hub = ServerTeleportHub::new();
    state.pending_hub = Some(hub.clone());
    open_viewer(&mut state, &io, expect).await;
    assert!(state.pending_hub.is_none(), "the open took the hub");
    assert!(hub.deliver_pre_start(expect.agent_id, crate::teleport::VIA_LOCATION));
    assert!(hub.deliver(expect.agent_id, ferroan_scene::ServerTeleport::Home));
    assert!(
        !hub.deliver_pre_start(Uuid::from_u128(4242), crate::teleport::VIA_LOCATION),
        "a stranger's pre-start finds no seat"
    );
    let seat = state
        .teleport_seat
        .as_mut()
        .expect("the open seated the agent");
    let first = seat.rx.try_recv().unwrap();
    let ServerTeleportCommand::PreStart(flags) = first else {
        panic!("the pre-start queued first, got {first:?}");
    };
    assert_eq!(flags, crate::teleport::VIA_LOCATION);
    let second = seat.rx.try_recv().unwrap();
    assert!(matches!(
        second,
        ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home)
    ));
}

/// A `WithinRegion` spec lands through the same core the viewer's request
/// runs: `TeleportStart`, then the task-queued `TeleportLocal` with the
/// flags the caller passed, and the arrival and the region's pose moved.
#[tokio::test]
async fn a_server_within_region_spec_lands_like_the_viewer_s() {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let shared = region.position.clone();
    let (mut state, expect, io) = seated_teleport(region);
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let command = ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::WithinRegion {
        position: [40.0, 200.0, 30.0],
        look_at: [1.0, 0.0, 0.0],
        flags: crate::teleport::VIA_LOCATION,
    });
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let packet = parse_packet(&bytes).unwrap();
    let local = packet.decode::<TeleportLocal>().unwrap();
    assert_eq!(local.info.agent_id, expect.agent_id);
    assert_eq!(local.info.location_id, crate::teleport::LOCATION_ID);
    assert_eq!(local.info.position.to_array(), [40.0, 200.0, 30.0]);
    assert_eq!(local.info.look_at.to_array(), [1.0, 0.0, 0.0]);
    assert_eq!(local.info.teleport_flags, crate::teleport::VIA_LOCATION);
    assert_eq!(state.arrival.position, [40.0, 200.0, 30.0]);
    assert_eq!(*shared.lock().unwrap(), [40.0, 200.0, 30.0]);
}

/// Q511c's script door on the circuit side, and the one server-teleport spec
/// that is a packet and not a run. `ScenePresence.LocalTeleport`
/// (`ScenePresence.cs` 1988 at Pin10 `7dbaf74dd6`) calls
/// `ControllingClient.SendLocalTeleport(newpos, lookat, tpflags)` and nothing
/// else, and `LLClientView.SendLocalTeleport` (2242-2256) puts one
/// `TeleportLocal` on `ThrottleOutPacketType.Task` - the queued category, which
/// is what [`State::enqueue_task`] is and why the pin's own comment there says
/// so. The `TeleportStart` in front of the pair
/// `a_server_within_region_spec_lands_like_the_viewer_s` asserts belongs to
/// `EntityTransferModule.TeleportAgentWithinRegion` (752), the viewer's door,
/// and `LocalTeleport` never reaches the entity-transfer module, so this spec
/// sends the local packet **alone**: the `vec![TeleportLocal::ID]` below is the
/// one assertion here that separates the two doors on the wire, and a start in
/// that list would mean the script door had been given the module's packet. The
/// seat's own pose and the region's shared pose both follow the position the
/// frame already wrote, and the flags are the pin's flying word, `ViaLocation`
/// and `IsFlying` together (1962-1964) - the word 8208 the `door-moved` row of
/// `fixtures/land-restriction/land-restriction.txt` records.
#[tokio::test]
async fn a_server_local_teleport_spec_sends_the_local_packet_alone() {
    use ferroan_protocol::msgs::TeleportLocal;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let shared = region.position.clone();
    let (mut state, expect, io) = seated_teleport(region);
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let flags = crate::teleport::VIA_LOCATION | crate::teleport::IS_FLYING;
    let command =
        ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::RequestLocalTeleport {
            position: [40.0, 200.0, 30.0],
            look_at: [1.0, 0.0, 0.0],
            flags,
        });
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let packet = parse_packet(&bytes).unwrap();
    let local = packet.decode::<TeleportLocal>().unwrap();
    assert_eq!(local.info.agent_id, expect.agent_id);
    assert_eq!(local.info.location_id, crate::teleport::LOCATION_ID);
    assert_eq!(local.info.position.to_array(), [40.0, 200.0, 30.0]);
    assert_eq!(local.info.look_at.to_array(), [1.0, 0.0, 0.0]);
    assert_eq!(local.info.teleport_flags, flags);
    assert_eq!(state.arrival.position, [40.0, 200.0, 30.0]);
    assert_eq!(state.arrival.look_at, [1.0, 0.0, 0.0]);
    assert_eq!(*shared.lock().unwrap(), [40.0, 200.0, 30.0]);
}

/// The pending-teleport bound on this door, and the silence of its refusal.
/// `osLocalTeleportAgent` is a script call, so a script can make it in a loop
/// and the queued task list would otherwise grow without limit; the pin sets no
/// bound and Ferroan does, at the same count the viewer's door uses, reporting
/// through `udp.pending-teleports`. Two things separate this refusal from
/// `teleport_to`'s and both are asserted here.
///
/// First, the count is taken by [`State::enqueue_task`], which increments for
/// any `TeleportLocal` it is handed and not by `teleport_to`, so the bound does
/// fire on this door: the first spec takes it to one and the two hundred and
/// fifty-sixth to the cap, and a door whose enqueue were dropped would answer
/// zero on the first assertion rather than passing silently.
///
/// Second, the refusal sends **nothing**, where the viewer's door answers a
/// `TeleportFailed` packet synchronously and would show up in `io.sent` at
/// once. The frame has already written the pose when the spec arrives, so the
/// viewer's next terse update puts it right and a refusal here has nothing to
/// correct; a packet would be a claim the avatar did not move that the viewer
/// would then have to be told was false.
#[tokio::test]
async fn a_local_teleport_past_the_bound_is_refused_without_a_packet() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let sent_before = io.sent.lock().unwrap().len();
    let queued_before = state.pending_task.len();
    let command = || {
        ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::RequestLocalTeleport {
            position: [40.0, 200.0, 30.0],
            look_at: [1.0, 0.0, 0.0],
            flags: crate::teleport::VIA_LOCATION,
        })
    };
    state
        .server_teleport_command(&io, peer(), &expect, command())
        .await
        .unwrap();
    assert_eq!(
        state.pending_teleports, 1,
        "the first spec did not take the bound on this door"
    );
    for _ in 1..MAX_PENDING_TELEPORTS {
        state
            .server_teleport_command(&io, peer(), &expect, command())
            .await
            .unwrap();
    }
    assert_eq!(state.pending_teleports, MAX_PENDING_TELEPORTS);
    assert_eq!(
        state.pending_task.len(),
        queued_before + MAX_PENDING_TELEPORTS
    );
    state
        .server_teleport_command(&io, peer(), &expect, command())
        .await
        .unwrap();
    assert_eq!(
        state.pending_teleports, MAX_PENDING_TELEPORTS,
        "the bound did not hold on the door a script can loop"
    );
    assert_eq!(
        state.pending_task.len(),
        queued_before + MAX_PENDING_TELEPORTS,
        "the refused spec was queued anyway"
    );
    assert_eq!(
        io.sent.lock().unwrap().len(),
        sent_before,
        "the refusal sent a packet; the viewer's door answers a TeleportFailed \
         here and this one answers nothing"
    );
}

/// Q482c: the pair a server `WithinRegion` spec lands is the pair of
/// datagrams C# wrote for the same leg. `fixtures/script-teleport/
/// neighbour.cap` is the neighbour region of a pinned C# run at Pin10
/// `7dbaf74dd6`, captured while the capture patch's probe module fired the
/// mirrored `llTeleportAgent` empty-landmark body; its agent id is the
/// login fixture's placeholder, so the seat expects that alias. The
/// `TeleportStart` immediately before the captured `TeleportLocal` is the
/// leg's own start (flags 16 = `ViaLocation`). Both datagrams are compared
/// field for field — id, extra, body bytes and the flag bits the template
/// declares — while the sequence numbers and acks are per-circuit and are
/// not compared (`a_fed_sit_response_is_the_captured_datagram`).
#[tokio::test]
async fn a_server_within_region_spec_is_the_captured_pair() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};

    let capture = ferroan_capture::read_capture(include_bytes!(
        "../../../fixtures/script-teleport/neighbour.cap"
    ))
    .unwrap();
    let local_at = capture
        .iter()
        .position(|r| {
            r.kind == ferroan_capture::Kind::UdpOut
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == TeleportLocal::ID)
        })
        .expect("the capture keeps C#'s TeleportLocal");
    let start_at = capture[..local_at]
        .iter()
        .rposition(|r| {
            r.kind == ferroan_capture::Kind::UdpOut
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == TeleportStart::ID)
        })
        .expect("the capture keeps the leg's TeleportStart before the local");
    let captured_start = parse_packet(&capture[start_at].bytes).unwrap();
    let captured_local = parse_packet(&capture[local_at].bytes).unwrap();

    // The fixture's README names the placeholder the harness owner becomes.
    let alias = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
    let expect = CircuitExpect {
        agent_id: alias,
        ..identity(Uuid::from_u128(1))
    };
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, _, io) = seated_teleport(region);
    state.login_scene = Some(recording_scene(Arc::new(Mutex::new(HashMap::new()))));
    let command = ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::WithinRegion {
        position: [40.0, 200.0, 30.0],
        look_at: [1.0, 0.0, 0.0],
        flags: crate::teleport::VIA_LOCATION,
    });
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let sent = io.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 2, "the pair and nothing else");
    let bits = PacketFlags::ZEROCODED | PacketFlags::RELIABLE;
    for (outgoing, captured) in [(&sent[0], &captured_start), (&sent[1], &captured_local)] {
        let outgoing = parse_packet(outgoing).unwrap();
        assert_eq!(outgoing.id, captured.id, "the template's message number");
        assert_eq!(outgoing.extra, captured.extra);
        assert_eq!(
            outgoing.body, captured.body,
            "the encoded message is the captured C# bytes"
        );
        assert_eq!(
            outgoing.flags & bits,
            captured.flags & bits,
            "the flags the capture shows are the flags the template declares"
        );
    }

    // What the captured bytes say the leg was, read off the fixture itself.
    let start: TeleportStart = captured_start.clone().decode().unwrap();
    assert_eq!(start.info.teleport_flags, crate::teleport::VIA_LOCATION);
    let local: TeleportLocal = captured_local.clone().decode().unwrap();
    assert_eq!(local.info.agent_id, alias);
    assert_eq!(local.info.location_id, crate::teleport::LOCATION_ID);
    assert_eq!(local.info.position.to_array(), [40.0, 200.0, 30.0]);
    assert_eq!(local.info.look_at.to_array(), [1.0, 0.0, 0.0]);
    assert_eq!(local.info.teleport_flags, crate::teleport::VIA_LOCATION);
}

/// A `Region` spec to a far handle starts the source hop with the handle,
/// the pose and the flags the caller passed — the `DoTeleportInternal` leg,
/// flags folded with `Godlike` here as `Teleport` folds them — and the loop
/// carries its in-transit state while the hop runs. No packet goes out: the
/// viewer's own `TeleportStart` for a far teleport belongs to the hop.
#[tokio::test]
async fn a_server_region_spec_starts_the_hop_with_its_own_flags() {
    let seen = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&seen);
    let hop = crate::source_hop::SourceHop::new(move |request, _out| {
        *captured.lock().unwrap() = Some((
            request.region_handle,
            request.position,
            request.look_at,
            request.flags,
        ));
        Box::pin(async {})
    });
    let config = ArrivalConfig {
        teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
        source_hop: Some(hop),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let command = ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Region {
        handle: (256u64 << 32) | 512,
        position: [10.0, 20.0, 30.0],
        look_at: [1.0, 0.0, 0.0],
        flags: crate::teleport::VIA_LOCATION | crate::teleport::SET_LAST_TO_TARGET,
    });
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    for _ in 0..50 {
        if seen.lock().unwrap().is_some() {
            break;
        }
        tokio::task::yield_now().await;
    }
    let captured = seen.lock().unwrap();
    let Some((handle, position, look_at, flags)) = *captured else {
        panic!("the hop started");
    };
    assert_eq!(handle, (256u64 << 32) | 512);
    assert_eq!(position, [10.0, 20.0, 30.0]);
    assert_eq!(look_at, [1.0, 0.0, 0.0]);
    assert_eq!(
        flags,
        crate::teleport::VIA_LOCATION | crate::teleport::SET_LAST_TO_TARGET
    );
    assert!(state.in_transit, "the loop carries the hop");
    assert!(message_ids(&io).is_empty());
}

/// The home door's four outcomes off the spawned read: the pin's three
/// refusal sentences (1728, 1738, 1749) go out as `TeleportFailed`, and the
/// failed read sends nothing, as C#'s exception does. The read runs on the
/// task the loop spawns and its answer comes back on the seat's queue — the
/// test drives that push-back for real.
#[tokio::test]
async fn the_home_door_sends_the_pins_three_refusal_sentences() {
    use ferroan_protocol::msgs::TeleportFailed;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    // The pin's own sentences, transcribed from `EntityTransferModule.cs`
    // 1716-1749 at Pin10 and re-verified against the read-only checkout:
    // literals here, so the constants the production sends are checked
    // against them rather than assumed by them.
    let cases: Vec<(HomeOutcome, Option<&str>)> = vec![
        (HomeOutcome::NoUser, Some("Your home region not found")),
        (HomeOutcome::NoHomeSet, Some("Home set not")),
        (HomeOutcome::NoRegion, Some("Home region not found")),
        (HomeOutcome::Failed, None),
    ];
    for (outcome, reason) in cases {
        let (mut state, expect, io) = seated_teleport(region.clone());
        let hub = ServerTeleportHub::new();
        state.teleport_seat = Some(hub.seat(expect.agent_id));
        state.home_source = Some(Arc::new(StubHome::new(vec![outcome])));
        state
            .server_teleport_command(
                &io,
                peer(),
                &expect,
                ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home),
            )
            .await
            .unwrap();
        let command = tokio::time::timeout(Duration::from_secs(5), async {
            state
                .teleport_seat
                .as_mut()
                .expect("the seat")
                .rx
                .recv()
                .await
        })
        .await
        .expect("the spawned read answered")
        .expect("the seat is open");
        assert!(
            matches!(command, ServerTeleportCommand::Resolved(resolved) if resolved == outcome),
            "the seat carries the read's answer: {command:?}"
        );
        state
            .server_teleport_command(&io, peer(), &expect, command)
            .await
            .unwrap();
        match reason {
            Some(reason) => {
                assert_eq!(message_ids(&io).last(), Some(&TeleportFailed::ID));
                let bytes = io.sent.lock().unwrap().last().unwrap().clone();
                let failed = parse_packet(&bytes)
                    .unwrap()
                    .decode::<TeleportFailed>()
                    .unwrap();
                assert_eq!(failed.info.agent_id, expect.agent_id);
                assert_eq!(ferroan_protocol::field_str(&failed.info.reason), reason);
            }
            None => assert!(message_ids(&io).is_empty(), "the failed read is silent"),
        }
    }
}

/// The home door's found answer: the stored home's handle and pose ride the
/// core with `SetLastToTarget | ViaHome` (1753-1754), and the landing moves
/// the arrival like the viewer's own.
#[tokio::test]
async fn the_home_door_lands_its_found_with_the_pins_flags() {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let shared = region.position.clone();
    let (mut state, expect, io) = seated_teleport(region);
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let home = HomeOutcome::Found(crate::server_teleport::HomeInfo {
        // The stored home's own handle: this region.
        handle: 0,
        position: [40.0, 200.0, 30.0],
        look_at: [1.0, 0.0, 0.0],
    });
    state.home_source = Some(Arc::new(StubHome::new(vec![home])));
    state
        .server_teleport_command(
            &io,
            peer(),
            &expect,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home),
        )
        .await
        .unwrap();
    let command = tokio::time::timeout(Duration::from_secs(5), async {
        state
            .teleport_seat
            .as_mut()
            .expect("the seat")
            .rx
            .recv()
            .await
    })
    .await
    .expect("the spawned read answered")
    .expect("the seat is open");
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let packet = parse_packet(&bytes).unwrap();
    let local = packet.decode::<TeleportLocal>().unwrap();
    assert_eq!(local.info.position.to_array(), [40.0, 200.0, 30.0]);
    // The pin's own flag bits: `Constants.TeleportFlags.SetLastToTarget`
    // (`Constants.cs` 116 at Pin10) and `ViaHome` (124), the pair
    // `EntityTransferModule.TeleportHome` passes to its final `Teleport`
    // (1753-1754) — 34, the byte the captured C# home leg carries. Literals
    // here, so the constants the production sends are checked against them
    // rather than assumed by them, as the refusal sentences are.
    let flags = (1u32 << 1) | (1u32 << 5);
    assert_eq!(local.info.teleport_flags, flags);
    assert_eq!(state.arrival.position, [40.0, 200.0, 30.0]);
    assert_eq!(*shared.lock().unwrap(), [40.0, 200.0, 30.0]);
}

/// The home door's concurrent-read bound (`client.server-teleport-home-
/// reads`): a command drained into a read has left the seat queue, so the
/// queue's 16 does not bound the reads — the circuit counts its in-flight
/// reads and drops the command past the cap with a readout and no packet.
/// Sixteen reads hold on the gate; the seventeenth command spawns none.
#[tokio::test]
async fn the_home_door_bounds_its_concurrent_reads() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let (gate, _receiver) = tokio::sync::broadcast::channel::<()>(16);
    let home = Arc::new(HeldHome {
        calls: Arc::new(AtomicUsize::new(0)),
        gate: gate.clone(),
    });
    let calls = Arc::clone(&home.calls);
    state.home_source = Some(home);
    // Sixteen commands, each taking the loop's slot and spawning its read.
    for _ in 0..MAX_HOME_READS {
        send_home_command(&mut state, &io, &expect).await;
    }
    // The seventeenth is past the cap: dropped with a readout, no packet,
    // and no read spawned for it.
    send_home_command(&mut state, &io, &expect).await;
    assert!(
        message_ids(&io).is_empty(),
        "the dropped command sends no packet"
    );
    // Every spawned read arrives and waits on the gate...
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) >= MAX_HOME_READS {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        MAX_HOME_READS,
        "the cap holds: no read spawned past it"
    );
    // ...and the gate releases them: the answers come back on the seat, and
    // every read frees its slot.
    gate.send(()).unwrap();
    for _ in 0..MAX_HOME_READS {
        let command = tokio::time::timeout(Duration::from_secs(5), async {
            state
                .teleport_seat
                .as_mut()
                .expect("the seat")
                .rx
                .recv()
                .await
        })
        .await
        .expect("the reads answer")
        .expect("the seat is open");
        assert!(matches!(
            command,
            ServerTeleportCommand::Resolved(HomeOutcome::Failed)
        ));
    }
    for _ in 0..1000 {
        if state.home_reads.load(Ordering::Acquire) == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.home_reads.load(Ordering::Acquire),
        0,
        "every read freed its slot"
    );
}

/// The push-back's two failures, told apart as `deliver` tells them: a full
/// queue is the limit and reports it at the cap plus one; the ended seat —
/// the serve ended while the read ran — is the lifecycle, and the answer
/// drops silently, as the pin's answer onto a dropped presence does and as
/// `deliver`'s Closed arm does. A reporting that conflated the two would
/// count every seat-lifetime drop as a queue-cap hit.
#[tokio::test]
async fn the_home_door_pushback_tells_full_from_ended_seat() {
    let _hold = crate::server_teleport::TELEPORT_METRICS.lock().await;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let (gate, _receiver) = tokio::sync::broadcast::channel::<()>(16);
    let home = Arc::new(HeldHome {
        calls: Arc::new(AtomicUsize::new(0)),
        gate: gate.clone(),
    });
    let calls = Arc::clone(&home.calls);
    state.home_source = Some(home);
    let agent = expect.agent_id;

    // The full half: the read is in flight, and the seat's queue fills with
    // sixteen requests behind it. The answer then finds the queue full.
    send_home_command(&mut state, &io, &expect).await;
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) >= 1 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(calls.load(Ordering::Acquire), 1, "the read arrived");
    for _ in 0..crate::server_teleport::SERVER_TELEPORT_QUEUE {
        assert!(hub.deliver(agent, ferroan_scene::ServerTeleport::Home));
    }
    let before = queue_drop_count(&ferroan_diag::metrics());
    gate.send(()).unwrap();
    for _ in 0..1000 {
        if queue_drop_count(&ferroan_diag::metrics()) > before {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        queue_drop_count(&ferroan_diag::metrics()),
        before + 1,
        "the full queue reports once"
    );
    // The answer is gone: the queue still carries exactly the sixteen
    // requests, and nothing follows them.
    let mut requests = 0;
    while let Ok(command) = state
        .teleport_seat
        .as_mut()
        .expect("the seat")
        .rx
        .try_recv()
    {
        assert!(matches!(
            command,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home)
        ));
        requests += 1;
    }
    assert_eq!(
        requests,
        crate::server_teleport::SERVER_TELEPORT_QUEUE,
        "sixteen requests and no answer"
    );

    // The ended half: a second read, then the serve's seat goes away before
    // the answer. The answer drops, the read frees its slot, and the queue's
    // counter stands still.
    send_home_command(&mut state, &io, &expect).await;
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) >= 2 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(calls.load(Ordering::Acquire), 2, "the second read arrived");
    state.teleport_seat = None;
    let before = queue_drop_count(&ferroan_diag::metrics());
    gate.send(()).unwrap();
    for _ in 0..1000 {
        if state.home_reads.load(Ordering::Acquire) == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.home_reads.load(Ordering::Acquire),
        0,
        "the ended read freed its slot"
    );
    assert_eq!(
        queue_drop_count(&ferroan_diag::metrics()),
        before,
        "the ended seat does not report the queue's limit"
    );
}

/// The home door's two pre-reads refusals, both before the `GridUserInfo`
/// read: the in-transit agent gets the pin's own sentence (1716), and the
/// child agent gets nothing at all (1702-1709).
#[tokio::test]
async fn the_home_door_refuses_in_transit_and_child_before_the_read() {
    use ferroan_protocol::msgs::TeleportFailed;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region.clone());
    state.in_transit = true;
    // No home source and no seat: the refusal must come before either is
    // read, so a wiring that skipped the check would answer differently.
    state
        .server_teleport_command(
            &io,
            peer(),
            &expect,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home),
        )
        .await
        .unwrap();
    assert_eq!(message_ids(&io).last(), Some(&TeleportFailed::ID));
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let failed = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportFailed>()
        .unwrap();
    // The pin's own in-transit sentence (`EntityTransferModule.cs` 1716 at
    // Pin10), a literal so the constant is checked rather than assumed.
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        "Already processing a teleport"
    );

    let slot = crate::return_hop::ReturnSlot::new(true);
    let config = ArrivalConfig {
        teleport: Some(region),
        return_slot: Some(slot),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    // The seat and a counting source are installed here on purpose: without
    // either, the missing-source fallback is silent too, and a wiring that
    // dropped the child guard would fall through to it and still send
    // nothing. With both installed the only silent path left is the guard
    // itself, and a read that leaked past it spawns, counts and reddens the
    // assertion below — the seat also gives the leaked read somewhere to
    // push its answer, so the door's real path is what runs.
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let calls = Arc::new(AtomicUsize::new(0));
    state.home_source = Some(Arc::new(CountingHome {
        calls: Arc::clone(&calls),
    }));
    let io = FakeIo::default();
    state
        .server_teleport_command(
            &io,
            peer(),
            &expect,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home),
        )
        .await
        .unwrap();
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) != 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(message_ids(&io).is_empty(), "the child is silent");
    assert_eq!(
        calls.load(Ordering::Acquire),
        0,
        "the child guard fires before any read spawns"
    );
}

#[tokio::test]
async fn a_return_forwards_the_whole_agent_data_to_the_scene() {
    let expect = identity(Uuid::from_u128(4));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let seen = Arc::new(Mutex::new(None));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        let SceneCall::Complete(pose) = call else {
            return Err(crate::circuit::SceneRefused).into();
        };
        *store.lock().unwrap() = Some(pose);
        Ok(SceneReply::Pose(stored_pose([1.0, 2.0, 3.0]))).into()
    }));
    let pose = crate::return_hop::ReturnPose {
        position: [128.0, 128.0, 30.0],
        look_at: [0.0, 1.0, 0.0],
        origin: Uuid::from_u128(8),
        velocity: [1.0, 0.0, 0.0],
        far: 96.0,
        body_rotation: [0.0, 0.0, 1.0, 0.0],
        head_rotation: [0.0, 0.0, 0.0, 1.0],
        control_flags: 1 << 13,
        always_run: true,
        // The animator fields reach the frame with the rest.
        animations: crate::AgentAnimations {
            motion_state: 1,
            ..crate::AgentAnimations::standing()
        },
        attachments: Vec::new(),
    };
    state
        .finish_return(expect.agent_id, pose.clone())
        .await
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(pose));
    // The arrival uses the position the frame stored.
    assert_eq!(state.arrival.position, [1.0, 2.0, 3.0]);
    assert_eq!(state.arrival.look_at, [0.0, 1.0, 0.0]);
}

#[tokio::test]
async fn a_second_teleport_during_a_source_hop_is_refused() {
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(Notify::new());
    let seen = Arc::clone(&calls);
    let wait = Arc::clone(&gate);
    let hop = crate::source_hop::SourceHop::new(move |_request, _out| {
        let seen = Arc::clone(&seen);
        let wait = Arc::clone(&wait);
        Box::pin(async move {
            seen.fetch_add(1, Ordering::SeqCst);
            wait.notified().await;
        })
    });
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let position = Arc::clone(&region.position);
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(region),
        source_hop: Some(hop),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let foreign = teleport_request(expect, 256, [10.0, 10.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &foreign).await;
    for _ in 0..50 {
        if calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(state.in_transit);
    io.sent.lock().unwrap().clear();
    let again = teleport_request(expect, 256, [10.0, 10.0, 30.0], 3);
    handle_packet(&mut state, &io, &expect, &again).await;
    let local = teleport_request(expect, 0, [40.0, 200.0, 30.0], 4);
    handle_packet(&mut state, &io, &expect, &local).await;
    {
        let sent = io.sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        for bytes in sent.iter() {
            let packet = parse_packet(bytes).unwrap();
            let failed = packet
                .decode::<ferroan_protocol::msgs::TeleportFailed>()
                .unwrap();
            assert_eq!(
                ferroan_protocol::field_str(&failed.info.reason),
                crate::teleport::FAIL_INCOMPLETE
            );
            assert!(packet.reliable());
            assert_eq!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
        }
    }
    assert!(
        message_ids(&io)
            .iter()
            .all(|id| *id != ferroan_protocol::msgs::TeleportLocal::ID)
    );
    assert_eq!(*position.lock().unwrap(), [128.0, 128.0, 25.0]);
    assert_eq!(state.arrival.position, [128.0, 128.0, 25.0]);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    gate.notify_one();
    for _ in 0..50 {
        tokio::task::yield_now().await;
        state.maintain(&io).await.unwrap();
        if !state.in_transit {
            break;
        }
    }
    assert!(!state.in_transit);
    let after = teleport_request(expect, 256, [10.0, 10.0, 30.0], 5);
    handle_packet(&mut state, &io, &expect, &after).await;
    for _ in 0..50 {
        if calls.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    gate.notify_one();
}

#[tokio::test]
async fn a_source_hop_does_not_write_the_scene_pose() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    let hop = crate::source_hop::SourceHop::new(move |_request, _out| {
        let seen = Arc::clone(&seen);
        Box::pin(async move {
            seen.fetch_add(1, Ordering::SeqCst);
        })
    });
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let position = Arc::clone(&region.position);
    let places = Arc::new(Mutex::new(HashMap::<Uuid, [f32; 3]>::new()));
    let expect = identity(Uuid::from_u128(1));
    let config = ArrivalConfig {
        teleport: Some(region),
        source_hop: Some(hop),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let io = FakeIo::default();
    let foreign = teleport_request(expect, 256, [10.0, 10.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &foreign).await;
    for _ in 0..50 {
        if calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(
        places
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    assert_eq!(*position.lock().unwrap(), [128.0, 128.0, 25.0]);
    assert_eq!(state.arrival.position, [128.0, 128.0, 25.0]);
}

#[tokio::test]
async fn complete_movement_send_path_matches_captured_csharp_arrival() {
    let config = ArrivalConfig {
        // Preserve C#'s exact terrain-adjusted Z (one ULP above literal25.96).
        position: [128.0, 128.0, f32::from_bits(0x41cf_ae15)],
        look_at: [0.99, 0.042, 0.0],
        region_handle: 1_099_511_628_032_000,
        channel_version:
            "OpenSim-NGC Tranquillity Release 1.2.192-alpha+f67db54399 (X64/Unix/DotNet)".into(),
        land: Vec::new(),
        overlay: Vec::new(),
        teleport_flags: 1 << 7,
        crossing_flags: 0,
        avatar: None,
        teleport: None,
        source_hop: None,
        return_slot: None,
        movement: None,
        updates: None,
        bake: None,
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    let io = FakeIo::default();
    let captured =
        ferroan_capture::read_capture(include_bytes!("../../../fixtures/arrival/sequence.cap"))
            .unwrap();
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as u32;
    for record in captured
        .iter()
        .filter(|record| record.kind == ferroan_capture::Kind::UdpIn)
    {
        let packet = parse_packet(&record.bytes).unwrap();
        state
            .handle(&io, peer(), &expect, &packet, record.bytes.len())
            .await
            .unwrap();
    }
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as u32;
    let sent = io.sent.lock().unwrap();
    let mut arrival = sent
        .iter()
        .find(|bytes| {
            parse_packet(bytes).unwrap().id == ferroan_protocol::msgs::AgentMovementComplete::ID
        })
        .unwrap()
        .clone();
    let packet = parse_packet(&arrival).unwrap();
    let message = packet
        .decode::<ferroan_protocol::msgs::AgentMovementComplete>()
        .unwrap();
    assert!(packet.reliable());
    assert_eq!(packet.flags, ferroan_protocol::PacketFlags::RELIABLE);
    assert!((before..=after).contains(&message.data.timestamp));
    assert!(state.unacked.contains(packet.sequence));
    // The capture and expected agent use P0.10d identity folding. Only the
    // run's Unix timestamp changes here; preserve every other wire byte.
    arrival[74..78].fill(0);
    assert_eq!(arrival, ARRIVAL);
}

#[tokio::test]
async fn arrival_sends_the_avatar_update_and_unbaked_appearance() {
    let expect = identity(Uuid::from_u128(7));
    let config = ArrivalConfig {
        avatar: Some(crate::AvatarWire::standing(
            expect.agent_id,
            1,
            "Test",
            "User",
        )),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let request = movement(expect, 1, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    // Both ride the task category (`LLClientView.cs` 4656 and 4788).
    assert_eq!(state.pending_task.len(), 2);
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let mut saw_object = false;
    let mut saw_appearance = false;
    for bytes in sent.iter() {
        let packet = parse_packet(bytes).unwrap();
        if packet.id == ferroan_protocol::msgs::ObjectUpdate::ID {
            let message = packet
                .decode::<ferroan_protocol::msgs::ObjectUpdate>()
                .unwrap();
            saw_object = message.object_data.iter().any(|object| {
                object.p_code == 47
                    && object.full_id == expect.agent_id
                    && object.object_data.len() == 76
            });
        }
        if packet.id == ferroan_protocol::msgs::AvatarAppearance::ID {
            let message = packet
                .decode::<ferroan_protocol::msgs::AvatarAppearance>()
                .unwrap();
            saw_appearance = message.appearance_data.is_empty()
                && message.appearance_hover.len() == 1
                && message.sender.id == expect.agent_id
                && !message.visual_param.is_empty();
        }
    }
    assert!(
        saw_object && saw_appearance,
        "object {saw_object} appearance {saw_appearance}"
    );
}

#[tokio::test]
async fn arrival_requires_current_identity_and_circuit_then_sends_only_once() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    for (index, wrong) in [
        CircuitExpect {
            agent_id: Uuid::from_u128(99),
            ..expect
        },
        CircuitExpect {
            session_id: Uuid::from_u128(99),
            ..expect
        },
        CircuitExpect {
            circuit_code: 99,
            ..expect
        },
    ]
    .into_iter()
    .enumerate()
    {
        let request = movement(wrong, index as u32 + 1, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&request).unwrap(),
                request.len(),
            )
            .await
            .unwrap();
        assert!(!state.arrived);
        assert!(io.sent.lock().unwrap().is_empty());
    }
    // Only the wrong-code packet passes the C# agent/session validation and
    // gets ACKed; the callback declines its movement request.
    assert_eq!(
        state.pending_acks.iter().copied().collect::<Vec<_>>(),
        vec![3]
    );
    for sequence in [4, 4, 5] {
        let request = movement(expect, sequence, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&request).unwrap(),
                request.len(),
            )
            .await
            .unwrap();
    }
    assert!(state.arrived);
    assert_eq!(io.sent.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn unacknowledged_arrival_retries_the_original_timestamp_and_stops_on_ack() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    let request = movement(expect, 1, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    let initial = io.sent.lock().unwrap()[0].clone();
    tokio::time::sleep(RESEND_AFTER + Duration::from_millis(10)).await;
    state.maintain(&io).await.unwrap();
    let mut expected_retry = initial;
    expected_retry[0] |= ferroan_protocol::PacketFlags::RESENT;
    assert_eq!(io.sent.lock().unwrap()[1], expected_retry);
    let ack = PacketAck {
        omitted_trailing_blocks: 0,
        packets: vec![packet_ack::Packets { id: 1 }],
    };
    let request = wire(&ack, 2, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    assert!(state.unacked.is_empty());
    tokio::time::sleep(RESEND_AFTER + Duration::from_millis(10)).await;
    state.maintain(&io).await.unwrap();
    assert_eq!(
        io.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|bytes| parse_packet(bytes).unwrap().id
                == ferroan_protocol::msgs::AgentMovementComplete::ID)
            .count(),
        2
    );
}

#[derive(Default)]
struct FakeIo {
    incoming: Mutex<VecDeque<Result<Vec<u8>, io::ErrorKind>>>,
    send_errors: Mutex<VecDeque<Option<io::ErrorKind>>>,
    sent: Mutex<Vec<Vec<u8>>>,
}

impl DatagramIo for FakeIo {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let item = self.incoming.lock().unwrap().pop_front();
        match item {
            Some(Ok(bytes)) => {
                assert!(bytes.len() <= buf.len());
                buf[..bytes.len()].copy_from_slice(&bytes);
                Ok((bytes.len(), peer()))
            }
            Some(Err(kind)) => Err(io::Error::from(kind)),
            None => std::future::pending().await,
        }
    }

    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        assert_eq!(to, peer());
        match self.send_errors.lock().unwrap().pop_front().flatten() {
            Some(kind) => Err(io::Error::from(kind)),
            None => {
                self.sent.lock().unwrap().push(buf.to_vec());
                Ok(buf.len())
            }
        }
    }
}

fn peer() -> SocketAddr {
    "127.0.0.1:9000".parse().unwrap()
}

fn captured_config() -> HandshakeConfig {
    // Settings of the captured public harness region. CacheID is the recorded
    // randomly generated region setting; it is not normalized out of the test.
    let mut config =
        HandshakeConfig::for_region(Uuid::from_u128(0x6d1a7f4e0c3b4f539a1e5f0e3c2a9b01));
    config.sim_name = "Ferroan Test".to_string();
    config.estate_owner = Uuid::from_u128(0x4f0c8d2e7a514b8e9c3d2e6f1a0b7c55);
    config.cache_id = Uuid::from_u128(0xc44d3638a934459eaa982a71df4ccd6b);
    config
}

/// One of this file's circuits: the agent handed in, one session and one
/// generation beside it (Q720). The generation is not a nil, because a replayed
/// admission keeps the session and moves the circuit and the test that reads the
/// posted pair apart needs both halves to be something a nil could stand for.
fn identity(agent_id: Uuid) -> CircuitExpect {
    CircuitExpect {
        agent_id,
        session_id: Uuid::from_u128(2),
        generation: Uuid::from_u128(3),
        circuit_code: 1,
        region_id: captured_config().region_id,
    }
}

fn wire<M: Msg>(message: &M, sequence: u32, acks: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::new();
    build_packet(message, sequence, true, false, acks, &mut bytes);
    bytes
}

fn use_circuit(expect: CircuitExpect) -> Vec<u8> {
    let mut message = UseCircuitCode::default();
    message.circuit_code.id = expect.agent_id;
    message.circuit_code.session_id = expect.session_id;
    message.circuit_code.code = expect.circuit_code;
    wire(&message, 1, &[])
}

fn limit_hits(id: &str, action: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"{action}\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

#[test]
fn a_full_circuit_inbox_reports_and_keeps_the_first_128_datagrams() {
    let inbox = Inbox::new();
    let before = limit_hits(UDP_CIRCUIT_INBOX, "refuse");
    for n in 0..=128 {
        inbox.push(Datagram {
            from: peer(),
            bytes: vec![n],
        });
    }
    assert_eq!(limit_hits(UDP_CIRCUIT_INBOX, "refuse"), before + 1);
    for n in 0..128 {
        assert_eq!(inbox.pop().unwrap().bytes, [n]);
    }
    assert!(inbox.pop().is_none());
}

#[tokio::test]
async fn pending_logins_keep_all_61_and_report_only_an_eviction() {
    let server = CircuitServer::bind().await.unwrap();
    let shared = &server.inner.shared;
    let before = limit_hits(UDP_PENDING_LOGINS, "drop");
    let submit = |port: u16| {
        let from = SocketAddr::from(([127, 0, 0, 1], port));
        assert_eq!(
            route(
                shared,
                from,
                use_circuit(identity(Uuid::from_u128(u128::from(port))))
            ),
            Some((from, 1))
        );
    };
    for port in 1..=61 {
        submit(port);
    }
    submit(1); // An existing endpoint moves to the back without displacing another.
    assert_eq!(limit_hits(UDP_PENDING_LOGINS, "drop"), before);
    submit(62);
    assert_eq!(limit_hits(UDP_PENDING_LOGINS, "drop"), before + 1);
    let pending = &shared.fan.lock().unwrap().pending;
    let ports: Vec<_> = pending.iter().map(|d| d.from.port()).collect();
    assert_eq!(ports, (3..=61).chain([1, 62]).collect::<Vec<_>>());
}

#[tokio::test]
async fn a_pending_login_keeps_the_movement_burst_until_its_serve() {
    let server = CircuitServer::bind().await.unwrap();
    let expect = identity(Uuid::from_u128(7));
    let from = SocketAddr::from(([127, 0, 0, 1], 4400));
    let opened = use_circuit(expect);
    let first = movement(expect, 2, &[]);
    let second = movement(expect, 3, &[]);
    {
        let shared = &server.inner.shared;
        assert_eq!(route(shared, from, opened.clone()), Some((from, 1)));
        assert_eq!(route(shared, from, first.clone()), None);
        assert_eq!(route(shared, from, second.clone()), None);
        // A resent UseCircuitCode is acknowledged and does not join the burst.
        assert_eq!(route(shared, from, opened.clone()), Some((from, 1)));
        let other = SocketAddr::from(([127, 0, 0, 1], 4401));
        assert_eq!(route(shared, other, first.clone()), None);
        let pending = &shared.fan.lock().unwrap().pending;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].packets.len(), 3);
    }
    let session = server.open_session(expect);
    let mut buf = [0u8; 2048];
    let mut taken = Vec::new();
    while let Some((len, source)) = session.try_recv_from(&mut buf).unwrap() {
        assert_eq!(source, from);
        taken.push(buf[..len].to_vec());
    }
    assert_eq!(taken, vec![opened, first, second]);
}

fn relogin(agent: u128, session: u128, code: u32) -> CircuitExpect {
    CircuitExpect {
        agent_id: Uuid::from_u128(agent),
        session_id: Uuid::from_u128(session),
        generation: Uuid::nil(),
        circuit_code: code,
        region_id: captured_config().region_id,
    }
}

/// A UseCircuitCode nobody claimed must not ack and drop the next login
/// from the same socket.
#[tokio::test]
async fn a_new_use_circuit_code_reaches_a_waiter_while_the_old_login_is_pending() {
    let server = CircuitServer::bind().await.unwrap();
    let from = SocketAddr::from(([127, 0, 0, 1], 4600));
    let stale = relogin(21, 210, 21);
    let fresh = relogin(21, 211, 22);
    let shared = &server.inner.shared;
    assert_eq!(route(shared, from, use_circuit(stale)), Some((from, 1)));
    let session = server.open_session(fresh);
    assert!(route(shared, from, use_circuit(fresh)).is_none());
    assert!(shared.fan.lock().unwrap().bound.contains_key(&from));
    let mut buf = [0u8; 2048];
    let (len, source) = session.try_recv_from(&mut buf).unwrap().unwrap();
    assert_eq!(source, from);
    assert_eq!(&buf[..len], &use_circuit(fresh));
    assert!(shared.fan.lock().unwrap().pending.is_empty());
}

/// The new code can arrive before its serve is registered. It replaces the
/// unclaimed burst instead of being acknowledged and dropped.
#[tokio::test]
async fn a_new_use_circuit_code_replaces_a_pending_burst_before_its_serve() {
    let server = CircuitServer::bind().await.unwrap();
    let from = SocketAddr::from(([127, 0, 0, 1], 4601));
    let stale = relogin(23, 230, 23);
    let fresh = relogin(23, 231, 24);
    let shared = &server.inner.shared;
    assert_eq!(route(shared, from, use_circuit(stale)), Some((from, 1)));
    assert_eq!(route(shared, from, movement(stale, 2, &[])), None);
    let fresh_bytes = use_circuit(fresh);
    assert_eq!(route(shared, from, fresh_bytes.clone()), Some((from, 1)));
    {
        let pending = &shared.fan.lock().unwrap().pending;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].packets.len(), 1);
    }
    // A resend of the replacement, with a new sequence, is still only an ack.
    let mut resent = UseCircuitCode::default();
    resent.circuit_code.id = fresh.agent_id;
    resent.circuit_code.session_id = fresh.session_id;
    resent.circuit_code.code = fresh.circuit_code;
    assert_eq!(route(shared, from, wire(&resent, 9, &[])), Some((from, 9)));
    assert_eq!(shared.fan.lock().unwrap().pending[0].packets.len(), 1);
    let session = server.open_session(fresh);
    assert!(shared.fan.lock().unwrap().bound.contains_key(&from));
    let mut buf = [0u8; 2048];
    let (len, source) = session.try_recv_from(&mut buf).unwrap().unwrap();
    assert_eq!(source, from);
    assert_eq!(&buf[..len], &fresh_bytes);
    assert!(session.try_recv_from(&mut buf).unwrap().is_none());
}

/// Accept reserves the code before the lookups. The stored burst is still
/// claimed after the 60 second cache, and an unreserved entry is not.
#[tokio::test]
async fn a_reserved_login_keeps_its_burst_past_the_pending_ttl() {
    let server = CircuitServer::bind().await.unwrap();
    let from = SocketAddr::from(([127, 0, 0, 1], 4610));
    let expect = relogin(27, 270, 27);
    let opened = use_circuit(expect);
    let burst = movement(expect, 2, &[]);
    let hold = server.reserve_login(
        expect,
        Some(tokio::time::Instant::now() + std::time::Duration::from_secs(120)),
    );
    let shared = &server.inner.shared;
    assert_eq!(route(shared, from, opened.clone()), Some((from, 1)));
    assert_eq!(route(shared, from, burst.clone()), None);

    let other_from = SocketAddr::from(([127, 0, 0, 1], 4611));
    let other = relogin(29, 290, 29);
    assert_eq!(
        route(shared, other_from, use_circuit(other)),
        Some((other_from, 1))
    );
    {
        let mut fan = shared.fan.lock().unwrap();
        let stale = tokio::time::Instant::now()
            .checked_sub(PENDING_LOGIN_TTL + std::time::Duration::from_secs(1))
            .unwrap();
        for login in &mut fan.pending {
            login.seen = stale;
        }
    }

    let session = server.open_session(expect);
    // The hold is still alive. The serve itself releases the reservation.
    assert_eq!(server.reserved_logins(), 0);
    assert!(shared.fan.lock().unwrap().bound.contains_key(&from));
    assert!(shared.fan.lock().unwrap().pending.is_empty());
    let mut buf = [0u8; 2048];
    let mut taken = Vec::new();
    while let Some((len, source)) = session.try_recv_from(&mut buf).unwrap() {
        assert_eq!(source, from);
        taken.push(buf[..len].to_vec());
    }
    assert_eq!(taken, vec![opened, burst]);
    drop(hold);

    let late = relogin(28, 280, 28);
    let late_from = SocketAddr::from(([127, 0, 0, 1], 4612));
    let late_open = use_circuit(late);
    let late_burst = movement(late, 2, &[]);
    let late_hold = server.reserve_login(
        late,
        Some(
            tokio::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(1))
                .unwrap(),
        ),
    );
    assert_eq!(
        route(shared, late_from, late_open.clone()),
        Some((late_from, 1))
    );
    assert_eq!(route(shared, late_from, late_burst.clone()), None);
    {
        let mut fan = shared.fan.lock().unwrap();
        fan.pending[0].seen = tokio::time::Instant::now()
            .checked_sub(PENDING_LOGIN_TTL + std::time::Duration::from_secs(1))
            .unwrap();
    }
    let late_session = server.open_session(late);
    assert!(!shared.fan.lock().unwrap().bound.contains_key(&late_from));
    assert!(shared.fan.lock().unwrap().pending.is_empty());
    assert!(late_session.try_recv_from(&mut buf).unwrap().is_none());
    drop(late_hold);

    let dropped = relogin(31, 310, 31);
    let dropped_from = SocketAddr::from(([127, 0, 0, 1], 4613));
    let dropped_hold = server.reserve_login(dropped, None);
    assert_eq!(
        route(shared, dropped_from, use_circuit(dropped)),
        Some((dropped_from, 1))
    );
    {
        let mut fan = shared.fan.lock().unwrap();
        fan.pending[0].seen = tokio::time::Instant::now()
            .checked_sub(PENDING_LOGIN_TTL + std::time::Duration::from_secs(1))
            .unwrap();
    }
    drop(dropped_hold);
    let dropped_session = server.open_session(dropped);
    assert!(!shared.fan.lock().unwrap().bound.contains_key(&dropped_from));
    assert!(shared.fan.lock().unwrap().pending.is_empty());
    assert!(dropped_session.try_recv_from(&mut buf).unwrap().is_none());
}

#[tokio::test]
async fn an_expired_pending_login_is_not_claimed() {
    let server = CircuitServer::bind().await.unwrap();
    let from = SocketAddr::from(([127, 0, 0, 1], 4602));
    let stale = relogin(25, 250, 25);
    let shared = &server.inner.shared;
    assert_eq!(route(shared, from, use_circuit(stale)), Some((from, 1)));
    route(shared, from, movement(stale, 2, &[]));
    {
        let mut fan = shared.fan.lock().unwrap();
        fan.pending[0].seen = tokio::time::Instant::now()
            .checked_sub(PENDING_LOGIN_TTL + std::time::Duration::from_secs(1))
            .unwrap();
    }
    let session = server.open_session(stale);
    assert!(!shared.fan.lock().unwrap().bound.contains_key(&from));
    assert!(shared.fan.lock().unwrap().pending.is_empty());
    let mut buf = [0u8; 64];
    assert!(session.try_recv_from(&mut buf).unwrap().is_none());
}

#[tokio::test]
async fn a_pending_burst_refuses_past_32_datagrams() {
    let server = CircuitServer::bind().await.unwrap();
    let from = SocketAddr::from(([127, 0, 0, 1], 4603));
    let expect = relogin(26, 260, 26);
    let shared = &server.inner.shared;
    let before = limit_hits(UDP_PENDING_LOGIN_BURST, "refuse");
    assert_eq!(route(shared, from, use_circuit(expect)), Some((from, 1)));
    for sequence in 2..=PENDING_BURST_CAP as u32 {
        assert_eq!(route(shared, from, movement(expect, sequence, &[])), None);
    }
    assert_eq!(route(shared, from, movement(expect, 100, &[])), None);
    assert_eq!(limit_hits(UDP_PENDING_LOGIN_BURST, "refuse"), before + 1);
    let pending = &shared.fan.lock().unwrap().pending;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].packets.len(), PENDING_BURST_CAP);
    assert_eq!(
        parse_packet(pending[0].packets.back().unwrap())
            .unwrap()
            .sequence,
        PENDING_BURST_CAP as u32
    );
}

/// Login datagrams queued before the serve reads. `recv_from` waits until
/// `release`, then both it and `try_recv_from` take from the same queue.
struct HeldBurst {
    released: std::sync::atomic::AtomicBool,
    waiting: std::sync::atomic::AtomicBool,
    packets: Mutex<VecDeque<Vec<u8>>>,
    sent: Mutex<Vec<Vec<u8>>>,
    ready: Notify,
}

impl HeldBurst {
    fn new(packets: Vec<Vec<u8>>) -> Self {
        Self {
            released: std::sync::atomic::AtomicBool::new(false),
            waiting: std::sync::atomic::AtomicBool::new(false),
            packets: Mutex::new(packets.into()),
            sent: Mutex::new(Vec::new()),
            ready: Notify::new(),
        }
    }

    fn release(&self) {
        self.released
            .store(true, std::sync::atomic::Ordering::Release);
        self.ready.notify_one();
    }

    fn overlay_count(&self) -> usize {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|bytes| {
                parse_packet(bytes)
                    .is_ok_and(|packet| packet.id == ferroan_protocol::msgs::ParcelOverlay::ID)
            })
            .count()
    }
}

impl DatagramIo for HeldBurst {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        loop {
            if self.released.load(std::sync::atomic::Ordering::Acquire)
                && let Some(bytes) = self.packets.lock().unwrap().pop_front()
            {
                assert!(bytes.len() <= buf.len());
                buf[..bytes.len()].copy_from_slice(&bytes);
                return Ok((bytes.len(), peer()));
            }
            self.waiting
                .store(true, std::sync::atomic::Ordering::Release);
            self.ready.notified().await;
        }
    }

    fn try_recv_from(&self, buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        if !self.released.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(None);
        }
        let Some(bytes) = self.packets.lock().unwrap().pop_front() else {
            return Ok(None);
        };
        assert!(bytes.len() <= buf.len());
        buf[..bytes.len()].copy_from_slice(&bytes);
        Ok(Some((bytes.len(), peer())))
    }

    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        assert_eq!(to, peer());
        self.sent.lock().unwrap().push(buf.to_vec());
        Ok(buf.len())
    }
}

fn land_throttle(expect: CircuitExpect, land_bits: f32, sequence: u32) -> Vec<u8> {
    // Resend, Land, Wind, Cloud, Task, Texture, Asset. The side channels sit
    // on their floors so the 0.125 scale does not shrink Land.
    let rates = [8_000.0, land_bits, 400.0, 400.0, 8_000.0, 8_000.0, 8_000.0];
    let mut blob = Vec::with_capacity(28);
    for rate in rates {
        blob.extend(rate.to_le_bytes());
    }
    let mut message = AgentThrottle::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.circuit_code = expect.circuit_code;
    message.throttle.throttles = blob;
    wire(&message, sequence, &[])
}

fn overlay_wire_len(len: usize) -> usize {
    let mut message = ferroan_protocol::msgs::ParcelOverlay::default();
    message.parcel_data.sequence_id = 1;
    message.parcel_data.data = vec![0x11; len];
    let payload = encode_payload(&message).unwrap();
    ferroan_protocol::packet::raw_len(&payload.bytes, payload.coding == Coding::Zero)
}

/// The three login datagrams are queued before the serve reads them. The
/// throttle clock has already moved, so a maintain between movement and the
/// throttle would empty the default Land burst. Only the first overlay leaves
/// until Land refills.
#[tokio::test(start_paused = true)]
async fn the_login_burst_applies_land_before_the_first_overlay_pass() {
    let expect = identity(Uuid::from_u128(1));
    let wire_len = overlay_wire_len(24);
    assert!(
        wire_len > 10 && wire_len * 2 <= 91 && wire_len * 3 > 91,
        "overlay datagram is {wire_len} bytes; the slow burst is 10 and the default burst is 91"
    );
    let overlay = (1..=3)
        .map(|sequence| crate::ParcelOverlayChunk {
            sequence_id: sequence,
            data: vec![0x11; 24],
        })
        .collect();
    let arrival = ArrivalConfig {
        overlay,
        ..ArrivalConfig::default()
    };
    let packets = vec![
        use_circuit(expect),
        movement(expect, 2, &[]),
        land_throttle(expect, 8_000.0, 3),
    ];
    let io = Arc::new(HeldBurst::new(packets));
    let serving_io = Arc::clone(&io);
    let serving = tokio::spawn(async move {
        serve_socket(
            serving_io.as_ref(),
            expect,
            captured_config(),
            arrival,
            CircuitTiming::default(),
        )
        .await
    });
    for _ in 0..16 {
        if io.waiting.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(
        io.waiting.load(std::sync::atomic::Ordering::Acquire),
        "the serve did not reach its first read"
    );
    tokio::time::advance(std::time::Duration::from_millis(50)).await;
    io.release();
    let mut first = 0;
    for _ in 0..32 {
        tokio::task::yield_now().await;
        let count = io.overlay_count();
        if count == first {
            continue;
        }
        first = count;
        if count >= 1 {
            // One more quiet poll, so a second chunk in the same pass is visible.
            tokio::task::yield_now().await;
            first = io.overlay_count();
            break;
        }
    }
    assert_eq!(first, 1, "the first pass let {} overlay chunks out", first);
    tokio::time::advance(std::time::Duration::from_millis(500)).await;
    let mut later = first;
    for _ in 0..32 {
        tokio::task::yield_now().await;
        later = io.overlay_count();
    }
    assert_eq!(
        later, 2,
        "Land should release the next chunk and hold the last"
    );
    serving.abort();
}

/// `try_recv_from` never goes empty. Without a drain cap the serve never
/// returns to the stop check.
struct FloodIo {
    opened: Mutex<Option<Vec<u8>>>,
    flood: Vec<u8>,
    sent: Mutex<Vec<Vec<u8>>>,
}

impl DatagramIo for FloodIo {
    async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let bytes = self
            .opened
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| self.flood.clone());
        assert!(bytes.len() <= buf.len());
        buf[..bytes.len()].copy_from_slice(&bytes);
        Ok((bytes.len(), peer()))
    }

    fn try_recv_from(&self, buf: &mut [u8]) -> io::Result<Option<(usize, SocketAddr)>> {
        assert!(self.flood.len() <= buf.len());
        buf[..self.flood.len()].copy_from_slice(&self.flood);
        Ok(Some((self.flood.len(), peer())))
    }

    async fn send_to(&self, buf: &[u8], to: SocketAddr) -> io::Result<usize> {
        assert_eq!(to, peer());
        self.sent.lock().unwrap().push(buf.to_vec());
        tokio::task::yield_now().await;
        Ok(buf.len())
    }
}

#[tokio::test]
async fn a_full_inbox_does_not_starve_a_stop() {
    let expect = identity(Uuid::from_u128(1));
    let mut ping = ferroan_protocol::msgs::StartPingCheck::default();
    ping.ping_id.ping_id = 3;
    let io = Arc::new(FloodIo {
        opened: Mutex::new(Some(use_circuit(expect))),
        flood: wire(&ping, 4, &[]),
        sent: Mutex::new(Vec::new()),
    });
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let serving_io = Arc::clone(&io);
    let serving = tokio::spawn(async move {
        serve_socket_reporting(
            serving_io.as_ref(),
            expect,
            captured_config(),
            ArrivalConfig::default(),
            CircuitTiming::default(),
            None,
            SceneThrottle::stock(),
            ServeExtra {
                root_arrival: None,
                connected: None,
                pending: None,
                stop: Some(stop_rx),
                chat: None,
                login_scene: None,
                names: None,
                world_map: None,
                groups_module: false,
                presence_module: true,
                caps: None,
                teleport_hub: None,
                home: None,
                name: None,
                landmark: None,
                throttles: None,
                peers: None,
                seated: None,
            },
        )
        .await
    });
    for _ in 0..1_000 {
        let seen = io.sent.lock().unwrap().iter().any(|bytes| {
            parse_packet(bytes)
                .is_ok_and(|packet| packet.id == ferroan_protocol::msgs::RegionHandshake::ID)
        });
        if seen {
            break;
        }
        tokio::task::yield_now().await;
    }
    stop_tx.send(CircuitStop::Shutdown).unwrap();
    let finished = tokio::time::timeout(std::time::Duration::from_secs(5), serving)
        .await
        .expect("a full inbox held the serve past the stop");
    assert!(matches!(finished.unwrap(), Err(CircuitError::Closed)));
}

#[tokio::test]
async fn an_agent_update_and_always_run_are_forwarded() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let mut message = ferroan_protocol::msgs::AgentUpdate::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.body_rotation = glam::Quat::from_xyzw(0.0, 0.0, 0.0, 1.0);
    message.agent_data.head_rotation = glam::Quat::from_xyzw(0.0, 0.0, 0.0, 1.0);
    message.agent_data.control_flags = 1;
    message.agent_data.far = 64.0;
    message.agent_data.flags = 0x80;
    let bytes = wire(&message, 4, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
    run.agent_data.agent_id = expect.agent_id;
    run.agent_data.session_id = expect.session_id;
    run.agent_data.always_run = true;
    let bytes = wire(&run, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 2);
    match &seen[0] {
        SceneCall::AgentUpdate(update) => {
            assert_eq!(update.sequence, 4);
            assert!(!update.child && !update.in_transit);
            assert_eq!(update.control_flags, 1);
            assert_eq!(update.far, 64.0);
            assert_eq!(update.flags, 0x80);
            assert_eq!(update.body_rotation, [0.0, 0.0, 0.0, 1.0]);
            assert!(update.received <= std::time::Instant::now());
        }
        other => panic!("expected an agent update, got {other:?}"),
    }
    assert!(matches!(seen[1], SceneCall::AlwaysRun(true)));
}

/// `HandleAgentAnimation`: every block's id and `StartAnim`, in packet
/// order, as one post; a nil id goes too, as C# invokes it. The ids must be
/// the circuit's (`NeedValidateIDs`).
#[tokio::test]
async fn an_agent_animation_is_forwarded_block_by_block() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let mut message = ferroan_protocol::msgs::AgentAnimation::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    for (id, start) in [(7u128, true), (0, true), (8, false)] {
        message
            .animation_list
            .push(ferroan_protocol::msgs::agent_animation::AnimationList {
                anim_id: Uuid::from_u128(id),
                start_anim: start,
            });
    }
    let bytes = wire(&message, 4, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect));
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::AgentAnimation(changes)] => assert_eq!(
            changes.as_slice(),
            [
                (Uuid::from_u128(7), true),
                (Uuid::nil(), true),
                (Uuid::from_u128(8), false)
            ]
        ),
        other => panic!("expected one animation post, got {other:?}"),
    }
    let mut forged = message.clone();
    forged.agent_data.session_id = Uuid::from_u128(99);
    let bytes = wire(&forged, 5, &[]);
    assert!(!valid_packet_ids(&parse_packet(&bytes).unwrap(), &expect));
}

/// `HandleObjectLink`, `HandleObjectDelink` and `HandleObjectDuplicate` pass
/// their blocks to the scene as they came: the link takes its first block as
/// the parent and the rest as the children, and a one-block packet posts
/// nothing; the delink passes every id, an empty list included; the duplicate
/// carries the group, the offset, the flags and every id. A mismatched session
/// drops at `NeedValidateIDs` before the handler runs.
#[tokio::test]
async fn the_link_packets_forward_to_the_scene_with_their_blocks() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // A mismatched session drops at the generic check.
    let mut foreign = ferroan_protocol::msgs::ObjectLink::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign
        .object_data
        .push(ferroan_protocol::msgs::object_link::ObjectData { object_local_id: 5 });
    foreign
        .object_data
        .push(ferroan_protocol::msgs::object_link::ObjectData { object_local_id: 6 });
    let bytes = wire(&foreign, 1, &[]);
    assert!(!valid_packet_ids(&parse_packet(&bytes).unwrap(), &expect));

    // One block is not a link: nothing posts.
    let mut solo = ferroan_protocol::msgs::ObjectLink::default();
    solo.agent_data.agent_id = expect.agent_id;
    solo.agent_data.session_id = expect.session_id;
    solo.object_data
        .push(ferroan_protocol::msgs::object_link::ObjectData { object_local_id: 5 });
    let bytes = wire(&solo, 2, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );

    // The link: the parent first, the children after.
    let mut link = ferroan_protocol::msgs::ObjectLink::default();
    link.agent_data.agent_id = expect.agent_id;
    link.agent_data.session_id = expect.session_id;
    for id in [5u32, 6, 7] {
        link.object_data
            .push(ferroan_protocol::msgs::object_link::ObjectData {
                object_local_id: id,
            });
    }
    let bytes = wire(&link, 3, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();

    // An empty delink still posts the empty list.
    let mut empty = ferroan_protocol::msgs::ObjectDelink::default();
    empty.agent_data.agent_id = expect.agent_id;
    empty.agent_data.session_id = expect.session_id;
    let bytes = wire(&empty, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();

    // The delink: every id in packet order.
    let mut delink = ferroan_protocol::msgs::ObjectDelink::default();
    delink.agent_data.agent_id = expect.agent_id;
    delink.agent_data.session_id = expect.session_id;
    for id in [8u32, 9] {
        delink
            .object_data
            .push(ferroan_protocol::msgs::object_delink::ObjectData {
                object_local_id: id,
            });
    }
    let bytes = wire(&delink, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();

    // The duplicate: the group, the offset, the flags and every id.
    let mut duplicate = ferroan_protocol::msgs::ObjectDuplicate::default();
    duplicate.agent_data.agent_id = expect.agent_id;
    duplicate.agent_data.session_id = expect.session_id;
    duplicate.agent_data.group_id = Uuid::from_u128(0x610);
    duplicate.shared_data.offset = glam::Vec3::new(1.5, -2.5, 3.0);
    duplicate.shared_data.duplicate_flags = 2;
    for id in [10u32, 11] {
        duplicate
            .object_data
            .push(ferroan_protocol::msgs::object_duplicate::ObjectData {
                object_local_id: id,
            });
    }
    let bytes = wire(&duplicate, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 4, "the solo link posts nothing: {seen:?}");
    match &seen[0] {
        SceneCall::ObjectLink { parent, children } => {
            assert_eq!(*parent, 5);
            assert_eq!(children.as_slice(), [6, 7]);
        }
        other => panic!("expected a link post, got {other:?}"),
    }
    match &seen[1] {
        SceneCall::ObjectDelink(ids) => assert!(ids.is_empty(), "{ids:?}"),
        other => panic!("expected the empty delink post, got {other:?}"),
    }
    match &seen[2] {
        SceneCall::ObjectDelink(ids) => assert_eq!(ids.as_slice(), [8, 9]),
        other => panic!("expected a delink post, got {other:?}"),
    }
    match &seen[3] {
        SceneCall::ObjectDuplicate {
            group_id,
            offset,
            flags,
            local_ids,
        } => {
            assert_eq!(*group_id, Uuid::from_u128(0x610));
            assert_eq!(*offset, [1.5, -2.5, 3.0]);
            assert_eq!(*flags, 2);
            assert_eq!(local_ids.as_slice(), [10, 11]);
        }
        other => panic!("expected a duplicate post, got {other:?}"),
    }
}

/// Q757's owner packet: the header's `OwnerID` and `GroupID` and every
/// `ObjectData.ObjectLocalID` forward in packet order with the duplicates
/// kept, because the pin's `Scene.ObjectOwner` (`Scene.Inventory.cs`
/// 3581–3653) deduplicates the linksets itself and its second walk at
/// 3646–3652 runs over the raw list, sending a repeated prim's properties
/// twice. `HandleObjectOwner` (`LLClientView.cs` 11536–11547) reads no
/// AgentData id, so a mismatched session drops at the template's own
/// `ID_CHECK` — agent at 0, session at 16 in `message_template.msg` 2192–2194 —
/// before the arm runs, and the arm makes no second check. The format's
/// `ObjectData` block is the optional trailing Variable block, so a packet
/// carrying none decodes to the empty list the pin's handler would also
/// collect.
#[tokio::test]
async fn the_owner_packet_forwards_its_header_ids_and_every_local_id() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let owner_packet = |agent: Uuid, session: Uuid| {
        let mut request = ferroan_protocol::msgs::ObjectOwner::default();
        request.agent_data.agent_id = agent;
        request.agent_data.session_id = session;
        request.header_data.owner_id = Uuid::from_u128(0x7a1);
        request.header_data.group_id = Uuid::from_u128(0x7a2);
        request
    };

    // The matching request with three blocks, the first repeated: the arm
    // keeps the repetition, which the frame's second walk sends twice.
    let mut request = owner_packet(expect.agent_id, expect.session_id);
    for id in [10u32, 11, 10] {
        request
            .object_data
            .push(ferroan_protocol::msgs::object_owner::ObjectData {
                object_local_id: id,
            });
    }
    let bytes = wire(&request, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    // A packet carrying no ObjectData block at all posts the empty list.
    let empty = owner_packet(expect.agent_id, expect.session_id);
    let empty_bytes = wire(&empty, 2, &[]);
    let empty_packet = parse_packet(&empty_bytes).unwrap();
    assert!(valid_packet_ids(&empty_packet, &expect));
    state
        .handle(&io, peer(), &expect, &empty_packet, empty_bytes.len())
        .await
        .unwrap();

    // A mismatched session drops at the template's own check: nothing posts.
    let bad = owner_packet(expect.agent_id, Uuid::from_u128(99));
    let bad_bytes = wire(&bad, 3, &[]);
    let bad_packet = parse_packet(&bad_bytes).unwrap();
    assert!(!valid_packet_ids(&bad_packet, &expect));
    state
        .handle(&io, peer(), &expect, &bad_packet, bad_bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the mismatch posted nothing: {calls:?}");
    match &calls[0] {
        SceneCall::ObjectOwner {
            owner_id,
            group_id,
            local_ids,
        } => {
            assert_eq!(*owner_id, Uuid::from_u128(0x7a1));
            assert_eq!(*group_id, Uuid::from_u128(0x7a2));
            assert_eq!(local_ids.as_slice(), [10, 11, 10]);
        }
        other => panic!("expected an owner post, got {other:?}"),
    }
    match &calls[1] {
        SceneCall::ObjectOwner { local_ids, .. } => {
            assert!(local_ids.is_empty(), "{local_ids:?}")
        }
        other => panic!("expected the empty owner post, got {other:?}"),
    }
}

/// Q654's dwell request: the local id forwards, and the packet's `ParcelID`
/// — "filled in on sim" (message_template.msg 4937-4950) — is ignored, as
/// `HandleParcelDwellRequest` (LLClientView.cs 11006-11009) reads only
/// `Data.LocalID`. A mismatched session drops the packet at the generic
/// check: the template's AgentData carries both ids, so the pin's handler
/// table `true` flag (`NeedValidateIDs`, LLUDPServer.cs 1327-1330) and
/// Ferroan's `valid_packet_ids` cover it, and the pin's handler makes no
/// second check, so this arm makes none either.
#[tokio::test]
async fn the_dwell_request_forwards_its_local_id() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let dwell_packet = |sequence: u32, agent: Uuid, session: Uuid, local_id: i32| {
        let mut request = ferroan_protocol::msgs::ParcelDwellRequest::default();
        request.agent_data.agent_id = agent;
        request.agent_data.session_id = session;
        // The viewer writes some parcel id; the pin ignores it, so the arm
        // ignores it and the post carries no id.
        request.data.parcel_id = Uuid::from_u128(0xbeef);
        request.data.local_id = local_id;
        wire(&request, sequence, &[])
    };

    // The matching request: the local id forwards.
    let bytes = dwell_packet(1, expect.agent_id, expect.session_id, 7);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelDwellRequest { local_id } => assert_eq!(*local_id, 7),
            other => panic!("expected a dwell post, got {other:?}"),
        }
    }

    // A mismatched session drops at the generic check: nothing posts.
    let bytes = dwell_packet(2, expect.agent_id, Uuid::from_u128(99), 7);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the mismatch posted nothing");
    }
}

/// The frame's dwell packets reach the circuit as client packets, the way
/// the money feed carries the module's answers.
struct DwellFeed {
    inner: Arc<ferroan_scene::terse::ViewerFeed>,
}

impl crate::EntityUpdates for DwellFeed {
    fn has_updates(&self) -> bool {
        self.inner.has_avatar_terse()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        for block in self.inner.take_terse(batch.budget()) {
            batch.push_terse(&block);
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket> {
        self.inner
            .take_avatar_packets(max)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::ParcelDwellReply(reply) => {
                    Some(AvatarPacket::ParcelDwellReply(reply))
                }
                _ => None,
            })
            .collect()
    }

    fn take_land_pass(&self) -> bool {
        self.inner.take_land_pass()
    }
}

/// Q654: the dwell reply through the real circuit, against the pin's capture
/// in `fixtures/dwell` (the dwell oracle records it from the pinned
/// `DefaultDwellModule` and `LLClientView.SendParcelDwellReply`): a viewer
/// asks local id 1 of a region whose `[Dwell]` module is on, and the circuit
/// answers with the `ParcelDwellReply` the frame built from the parcel's
/// stored dwell and fake id. The datagram matches the capture's number,
/// reliable and zerocoded bits and decoded body; the capture re-encodes byte
/// for byte through Ferroan's writer; the `.sha256` covers the fixture's text
/// and bytes. The reply rides the land bucket, the pin's
/// `ThrottleOutPacketType.Land` (LLClientView.cs 4437-4450): the test
/// observes it waiting on `pending_land` with the task outbox empty, before
/// the drain lets it out.
#[tokio::test]
async fn the_dwell_reply_matches_the_captured_datagram() {
    use ferroan_scene::{AvatarLook, TerrainFrame, ViewerLink};
    use sha2::{Digest, Sha256};

    let reply_bin = include_bytes!("../../../fixtures/dwell/reply.bin");
    let reply_txt = include_str!("../../../fixtures/dwell/reply.txt");
    let reply_sha = include_str!("../../../fixtures/dwell/reply.sha256");

    // The ids the capture was taken with: the circuit's session is
    // `Uuid::from_u128(2)`, the captured agent the one below — digits that
    // repeat, so the capture's bytes, its text spelling and this `Uuid`
    // cannot disagree about byte order (the money captures' `0x1111…`
    // agent, for the same reason) — and the region handle the land
    // fixture's (`0x0001000000010000`, world location 256, 256 —
    // `RegionConfig::handle`). The parcel covers the region, so its fake id
    // packs the last cell (252, 252) with that handle, and its dwell is the
    // captured 90.
    let agent = Uuid::from_u128(0x6666_6666_6666_6666_6666_6666_6666_6666);
    let handle = 281_474_976_776_192_u64;
    let expect = identity(agent);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();

    let frame = Arc::new(
        TerrainFrame::start_region(
            None,
            Some(ferroan_scene::parcels::test_parcel_dwell(
                Uuid::from_u128(7),
                90.0,
            )),
        )
        .unwrap(),
    );
    frame.set_dwell_module(true).unwrap().wait().await.unwrap();
    frame
        .set_region_handle(handle)
        .unwrap()
        .wait()
        .await
        .unwrap();
    let feed = frame.new_feed();
    let wake = feed.wake();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(true.into()),
        circuit_open: Arc::new(true.into()),
        look: Arc::new(AvatarLook {
            first_name: "Test".into(),
            last_name: "User".into(),
            title: String::new(),
            visual_params: vec![],
            texture: vec![],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: ferroan_scene::DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    frame
        .attach(expect.agent_id, link)
        .unwrap()
        .wait()
        .await
        .unwrap();
    state.feed = Some(EntityFeed {
        updates: Arc::new(DwellFeed {
            inner: Arc::clone(&feed),
        }),
        wake,
    });
    let routed = Arc::clone(&frame);
    state.login_scene = Some(Arc::new(move |agent, call| {
        let result: crate::circuit::SceneResult = match call {
            SceneCall::ParcelDwellRequest { local_id } => {
                routed.parcel_dwell_request(agent, local_id).unwrap();
                Ok(SceneReply::Applied)
            }
            other => panic!("unexpected scene call {other:?}"),
        };
        result.into()
    }));

    let mut request = ferroan_protocol::msgs::ParcelDwellRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.data.local_id = 1;
    handle_packet(&mut state, &io, &expect, &wire(&request, 3, &[])).await;

    // The frame answers on its own thread; the circuit's next `maintain`
    // pass queues the reply through `take_avatar_packets`, which runs after
    // `drain_land` in the same pass, so the payload waits in its bucket
    // until the next pass's drain. Observe the routing there: the reply must
    // sit on the land bucket, and the task outbox — which every other avatar
    // packet rides, Q647's `ParcelOverlay` deviation included — must stay
    // empty. Nothing else queues for this viewer: the feed holds only the
    // reply, and the initial land pass stays withheld. A misrouted reply
    // drains from the task bucket inside the same pass, so a reply already
    // on the socket ends the wait too — the bucket assertions then name the
    // routing as the failure instead of the deadline.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        state.maintain(&io).await.unwrap();
        if !state.pending_land.is_empty()
            || !state.pending_task.is_empty()
            || io.sent.lock().unwrap().iter().any(|bytes| {
                parse_packet(bytes).map(|packet| packet.id)
                    == Ok(ferroan_protocol::msgs::ParcelDwellReply::ID)
            })
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the frame did not answer the dwell request"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(
        state.pending_land.len(),
        1,
        "the reply waits on the land bucket"
    );
    assert!(
        state.pending_task.is_empty(),
        "the dwell reply must not ride the task outbox"
    );

    state.advance_throttle(Duration::from_secs(5));
    release_throttled(&mut state, &io).await;
    let reply = io
        .sent
        .lock()
        .unwrap()
        .iter()
        .find(|bytes| {
            parse_packet(bytes).map(|packet| packet.id)
                == Ok(ferroan_protocol::msgs::ParcelDwellReply::ID)
        })
        .cloned()
        .expect("the dwell reply left the socket");
    same_body(&reply, reply_bin, "dwell reply");
    reencodes::<ferroan_protocol::msgs::ParcelDwellReply>(reply_bin, "dwell reply");
    let mut hasher = Sha256::new();
    hasher.update(reply_txt);
    hasher.update(&reply_bin[..]);
    assert_eq!(
        reply_sha.trim(),
        format!("{:x}", hasher.finalize()),
        "the digest does not cover the text and bytes"
    );
}

/// Q647's two parcel packets: the update forwards every field the pin's
/// handler reads (LLClientView.cs 10908-10930), the clean time forwards its
/// one field, a mismatched session drops the packet at the generic check
/// before either arm runs, the template's one-byte length truncates an
/// oversized name on the wire, and the arm's 255-byte backstop reports
/// `parcel.update-text` one byte over the bound.
#[tokio::test]
async fn the_parcel_packets_forward_and_the_update_bounds_its_text() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let update_packet = |sequence: u32, name: Vec<u8>| {
        let mut update = ferroan_protocol::msgs::ParcelPropertiesUpdate::default();
        update.agent_data.agent_id = expect.agent_id;
        update.agent_data.session_id = expect.session_id;
        update.parcel_data.local_id = 7;
        update.parcel_data.name = name;
        update.parcel_data.desc = b"a quiet place".to_vec();
        update.parcel_data.music_url = b"https://example.test/music".to_vec();
        update.parcel_data.media_url = b"https://example.test/media".to_vec();
        update.parcel_data.parcel_flags = 0x2800_204b;
        update.parcel_data.sale_price = 120;
        update.parcel_data.category = 2;
        update.parcel_data.user_location = glam::Vec3::new(8.0, 8.0, 22.0);
        update.parcel_data.user_look_at = glam::Vec3::new(10.0, 10.0, 22.0);
        update.parcel_data.landing_type = 2;
        // Distinct non-default values for the seven fields the first draft
        // left at their packet defaults on both sides: four are Uuids, so a
        // swap among them is observable, and the three scalars catch an
        // omission or a transposition (docs/found/Q647.md).
        update.parcel_data.auth_buyer_id = Uuid::from_u128(0xa11ce);
        update.parcel_data.group_id = Uuid::from_u128(0xb11ce);
        update.parcel_data.media_id = Uuid::from_u128(0xc11ce);
        update.parcel_data.snapshot_id = Uuid::from_u128(0xd11ce);
        update.parcel_data.media_auto_scale = 1;
        update.parcel_data.pass_hours = 2.5;
        update.parcel_data.pass_price = 13;
        wire(&update, sequence, &[])
    };

    // The matching update: every field forwards.
    let bytes = update_packet(1, b"West Garden".to_vec());
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelPropertiesUpdate { local_id, args } => {
                assert_eq!(*local_id, 7);
                assert_eq!(args.name, "West Garden");
                assert_eq!(args.desc, "a quiet place");
                assert_eq!(args.music_url, "https://example.test/music");
                assert_eq!(args.media_url, "https://example.test/media");
                assert_eq!(args.parcel_flags, 0x2800_204b);
                assert_eq!(args.sale_price, 120);
                assert_eq!(args.category, 2);
                assert_eq!(args.user_location, [8.0, 8.0, 22.0]);
                assert_eq!(args.user_look_at, [10.0, 10.0, 22.0]);
                assert_eq!(args.landing_type, 2);
                assert_eq!(args.auth_buyer, Uuid::from_u128(0xa11ce));
                assert_eq!(args.group, Uuid::from_u128(0xb11ce));
                assert_eq!(args.media_id, Uuid::from_u128(0xc11ce));
                assert_eq!(args.snapshot, Uuid::from_u128(0xd11ce));
                assert_eq!(args.media_auto_scale, 1);
                assert_eq!(args.pass_hours, 2.5);
                assert_eq!(args.pass_price, 13);
                assert!(args.without_media_details);
            }
            other => panic!("expected an update post, got {other:?}"),
        }
    }

    // A mismatched session drops at the generic check: the packet posts
    // nothing. The arm checks the ids again, as the pin's handler reads them
    // from the client, but the generic check runs first.
    let mut foreign = ferroan_protocol::msgs::ParcelPropertiesUpdate::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.parcel_data.name = b"Stolen".to_vec();
    let bytes = wire(&foreign, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the mismatch posted nothing");
    }

    // The format's bound: the template's one-byte length prefix (`Variable
    // 1`) truncates the name on the wire, so an oversized sender still
    // arrives at 255 bytes and posts. A current-template packet cannot
    // reach the arm's refusal; the backstop is exercised directly below.
    let bytes = update_packet(3, vec![b'x'; 2048]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2, "the truncated name posts");
        match &calls[1] {
            SceneCall::ParcelPropertiesUpdate { args, .. } => {
                assert_eq!(args.name.len(), 255, "the wire truncated the name");
            }
            other => panic!("expected an update post, got {other:?}"),
        }
    }

    // The backstop: at the bound the check passes; one byte over it refuses
    // and reports `parcel.update-text`, so a template move that widens a
    // field leaves a readout instead of overflowing the parcel.
    assert!(update_text_within_bounds(&[b'x'; 255], "Name"));
    let before = limit_hits(ferroan_diag::PARCEL_UPDATE_TEXT, "refuse");
    assert!(!update_text_within_bounds(&[b'x'; 256], "Name"));
    assert_eq!(
        limit_hits(ferroan_diag::PARCEL_UPDATE_TEXT, "refuse"),
        before + 1
    );

    // The clean time: the one field. Its arm does not re-read the ids, so
    // the generic check is the only gate; a mismatch posts nothing there too.
    let mut clean = ferroan_protocol::msgs::ParcelSetOtherCleanTime::default();
    clean.agent_data.agent_id = expect.agent_id;
    clean.agent_data.session_id = expect.session_id;
    clean.parcel_data.local_id = 7;
    clean.parcel_data.other_clean_time = 45;
    let bytes = wire(&clean, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 3);
        match &calls[2] {
            SceneCall::ParcelSetOtherCleanTime { local_id, seconds } => {
                assert_eq!(*local_id, 7);
                assert_eq!(*seconds, 45);
            }
            other => panic!("expected a clean-time post, got {other:?}"),
        }
    }

    let mut foreign_clean = ferroan_protocol::msgs::ParcelSetOtherCleanTime::default();
    foreign_clean.agent_data.agent_id = expect.agent_id;
    foreign_clean.agent_data.session_id = Uuid::from_u128(98);
    let bytes = wire(&foreign_clean, 6, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 3, "the clean-time mismatch posted nothing");
}

/// Q649: the UDP `ParcelDivide` forwards its four bounds the way
/// `HandleParcelDivide` (`LLClientView.cs` 10883-10890) rounds them —
/// `(int)MathF.Round(...)`, midpoint to even and saturating — and its arm
/// reads no AgentData id of its own, so the generic `NeedValidateIDs` check
/// is the only gate on the packet. The packet is `Unencoded` in the template,
/// so the body is read as it arrived.
#[tokio::test]
async fn the_parcel_divide_forwards_its_four_bounds() {
    let expect = identity(Uuid::from_u128(2));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let divide = |west: f32, south: f32, east: f32, north: f32, sequence: u32| {
        let mut packet = ferroan_protocol::msgs::ParcelDivide::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.parcel_data.west = west;
        packet.parcel_data.south = south;
        packet.parcel_data.east = east;
        packet.parcel_data.north = north;
        wire(&packet, sequence, &[])
    };

    // Midpoint to even: 255.5 rounds to 256 and 256.5 back to 256, which the
    // probe of the pin's runtime recorded for both `MathF.Round` and
    // `Math.Round` over a double.
    let bytes = divide(0.0, 0.0, 255.5, 256.5, 1);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelDivide {
                west,
                south,
                east,
                north,
            } => {
                assert_eq!((*west, *south, *east, *north), (0, 0, 256, 256));
            }
            other => panic!("expected a divide post, got {other:?}"),
        }
    }

    // The saturating cast: a NaN bound answers 0 and an infinity an `i32`
    // limit, as .NET 10 does. The scene refuses a bound past the region edge.
    let bytes = divide(f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5, 2);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2);
        match &calls[1] {
            SceneCall::ParcelDivide {
                west,
                south,
                east,
                north,
            } => {
                assert_eq!((*west, *south, *east, *north), (0, i32::MAX, i32::MIN, 0));
            }
            other => panic!("expected a divide post, got {other:?}"),
        }
    }

    // A mismatched session drops at the generic check, which is the packet's
    // only id gate: `HandleParcelDivide` reads no AgentData of its own.
    let mut foreign = ferroan_protocol::msgs::ParcelDivide::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(97);
    foreign.parcel_data.east = 64.0;
    foreign.parcel_data.north = 64.0;
    let bytes = wire(&foreign, 3, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the divide mismatch posted nothing");
}

/// Q650: the UDP `ParcelJoin` forwards its four bounds the way
/// `HandleParcelJoin` (`LLClientView.cs` 10892-10899) rounds them — all four
/// with `(int)MathF.Round(...)`, midpoint to even and saturating — and its
/// arm reads no AgentData id of its own, so the generic `NeedValidateIDs`
/// check is the only gate on the packet. The packet is `Unencoded` in the
/// template, so the body is read as it arrived.
#[tokio::test]
async fn the_parcel_join_forwards_its_four_bounds() {
    let expect = identity(Uuid::from_u128(650));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let join = |west: f32, south: f32, east: f32, north: f32, sequence: u32| {
        let mut packet = ferroan_protocol::msgs::ParcelJoin::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.parcel_data.west = west;
        packet.parcel_data.south = south;
        packet.parcel_data.east = east;
        packet.parcel_data.north = north;
        wire(&packet, sequence, &[])
    };

    // Midpoint to even: 255.5 rounds to 256 and 256.5 back to 256, as the
    // divide probe of the pin's runtime recorded for `MathF.Round`.
    let bytes = join(0.0, 0.0, 255.5, 256.5, 1);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelJoin {
                west,
                south,
                east,
                north,
            } => {
                assert_eq!((*west, *south, *east, *north), (0, 0, 256, 256));
            }
            other => panic!("expected a join post, got {other:?}"),
        }
    }

    // The saturating cast: a NaN bound answers 0 and an infinity an `i32`
    // limit, as .NET 10 does. The scene refuses a selection whose samples
    // leave the region.
    let bytes = join(f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5, 2);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2);
        match &calls[1] {
            SceneCall::ParcelJoin {
                west,
                south,
                east,
                north,
            } => {
                assert_eq!((*west, *south, *east, *north), (0, i32::MAX, i32::MIN, 0));
            }
            other => panic!("expected a join post, got {other:?}"),
        }
    }

    // A mismatched session drops at the generic check, which is the packet's
    // only id gate: `HandleParcelJoin` reads no AgentData of its own.
    let mut foreign = ferroan_protocol::msgs::ParcelJoin::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(97);
    foreign.parcel_data.east = 64.0;
    foreign.parcel_data.north = 64.0;
    let bytes = wire(&foreign, 3, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the join mismatch posted nothing");
}

/// Q701b: `ParcelInfoRequest` posts the requested parcel id — the one field
/// `HandleParcelInfoRequest` reads (`LLClientView.cs` 10828-10836). The arm
/// re-reads no id; the general check is the packet's only gate, and a
/// mismatched session posts nothing there too. The answer is the
/// `ParcelInfoReply` on the agent's feed, which the frame's handler sends.
#[tokio::test]
async fn a_parcel_info_request_posts_the_requested_id() {
    let expect = identity(Uuid::from_u128(701));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut request = ferroan_protocol::msgs::ParcelInfoRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.data.parcel_id = Uuid::from_u128(0x51ee);
    let bytes = wire(&request, 5, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelInfoRequest(parcel_id) => {
                assert_eq!(*parcel_id, Uuid::from_u128(0x51ee));
            }
            other => panic!("expected a parcel-info post, got {other:?}"),
        }
    }

    // A mismatched session drops at the generic check: the arm reads no
    // AgentData, so the general check is the packet's only gate.
    let mut foreign = ferroan_protocol::msgs::ParcelInfoRequest::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.data.parcel_id = Uuid::from_u128(0xdead);
    let bytes = wire(&foreign, 6, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the mismatch posted nothing");
    }
}

/// The return-objects packet forwards both Variable lists in wire order with
/// the parcel's two fields (Q657): the `LocalID == -1` shape carries the task
/// ids and an empty owner list, the parcel shape carries both, and a
/// mismatched session drops the packet at the generic id check before the arm
/// runs (LLClientView.cs 10975-10990).
#[tokio::test]
async fn the_return_objects_packet_forwards_both_lists() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // The parcel shape: a local id, a return type, two task ids and two
    // owner ids, each list in wire order.
    let mut full = ferroan_protocol::msgs::ParcelReturnObjects::default();
    full.agent_data.agent_id = expect.agent_id;
    full.agent_data.session_id = expect.session_id;
    full.parcel_data.local_id = 7;
    full.parcel_data.return_type = 16;
    full.task_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::TaskIDs {
            task_id: Uuid::from_u128(0x41),
        });
    full.task_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::TaskIDs {
            task_id: Uuid::from_u128(0x42),
        });
    full.owner_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::OwnerIDs {
            owner_id: Uuid::from_u128(0xa1),
        });
    full.owner_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::OwnerIDs {
            owner_id: Uuid::from_u128(0xb1),
        });
    let bytes = wire(&full, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelReturnObjects {
                local_id,
                return_type,
                owner_ids,
                task_ids,
            } => {
                assert_eq!(*local_id, 7);
                assert_eq!(*return_type, 16);
                assert_eq!(
                    task_ids.iter().map(Uuid::as_u128).collect::<Vec<_>>(),
                    vec![0x41, 0x42],
                    "the task list keeps wire order"
                );
                assert_eq!(
                    owner_ids.iter().map(Uuid::as_u128).collect::<Vec<_>>(),
                    vec![0xa1, 0xb1],
                    "the owner list keeps wire order"
                );
            }
            other => panic!("expected a return post, got {other:?}"),
        }
    }

    // The `-1` shape: the viewer's Top Colliders and Top Scripts return
    // carries the task ids and no owners.
    let mut specific = ferroan_protocol::msgs::ParcelReturnObjects::default();
    specific.agent_data.agent_id = expect.agent_id;
    specific.agent_data.session_id = expect.session_id;
    specific.parcel_data.local_id = -1;
    specific.parcel_data.return_type = 1;
    specific
        .task_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::TaskIDs {
            task_id: Uuid::from_u128(0x43),
        });
    let bytes = wire(&specific, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2);
        match &calls[1] {
            SceneCall::ParcelReturnObjects {
                local_id,
                return_type,
                owner_ids,
                task_ids,
            } => {
                assert_eq!(*local_id, -1);
                assert_eq!(*return_type, 1);
                assert!(owner_ids.is_empty(), "the -1 shape carries no owners");
                assert_eq!(
                    task_ids.iter().map(Uuid::as_u128).collect::<Vec<_>>(),
                    vec![0x43]
                );
            }
            other => panic!("expected a return post, got {other:?}"),
        }
    }

    // The mismatch: the generic id check drops the packet before the arm,
    // as the clean time's does.
    let mut foreign = ferroan_protocol::msgs::ParcelReturnObjects::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(98);
    foreign.parcel_data.local_id = 7;
    foreign.parcel_data.return_type = 2;
    foreign
        .owner_i_ds
        .push(ferroan_protocol::msgs::parcel_return_objects::OwnerIDs {
            owner_id: Uuid::from_u128(0xa1),
        });
    let bytes = wire(&foreign, 7, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the return mismatch posted nothing");
}

/// Q706's two god parcel packets. The force owner forwards the parcel's local
/// id and the packet's new owner, which `HandleParcelGodForceOwner`
/// (LLClientView.cs 10957-10961) reads from `Data.LocalID` and `Data.OwnerID`
/// and nothing else; the mark forwards its local id alone, because
/// `HandleParcelGodMarkAsContent` (8911-8920) reads no id of its own and
/// invokes the handler with `c.m_agentId`. A mismatched agent or session drops
/// both at the generic check before either arm runs. The two local ids differ,
/// so a packet answered with the other's id is visible.
#[tokio::test]
async fn the_god_parcel_packets_forward() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // The matching force owner: both fields forward.
    let mut force = ferroan_protocol::msgs::ParcelGodForceOwner::default();
    force.agent_data.agent_id = expect.agent_id;
    force.agent_data.session_id = expect.session_id;
    force.data.owner_id = Uuid::from_u128(0xa2);
    force.data.local_id = 11;
    let bytes = wire(&force, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelGodForceOwner { local_id, owner } => {
                assert_eq!(*local_id, 11);
                assert_eq!(*owner, Uuid::from_u128(0xa2));
            }
            other => panic!("expected a god force-owner post, got {other:?}"),
        }
    }

    // A mismatched session drops it at the generic check. The arm re-reads the
    // ids as the pin's handler does, but no packet that passes the generic
    // check can fail that re-read, so it is a backstop rather than a second
    // gate and no case reaches it.
    let mut foreign_force = ferroan_protocol::msgs::ParcelGodForceOwner::default();
    foreign_force.agent_data.agent_id = expect.agent_id;
    foreign_force.agent_data.session_id = Uuid::from_u128(99);
    foreign_force.data.owner_id = Uuid::from_u128(0xa2);
    foreign_force.data.local_id = 11;
    let bytes = wire(&foreign_force, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the force-owner mismatch posted nothing");
    }

    // The matching mark: its local id alone.
    let mut mark = ferroan_protocol::msgs::ParcelGodMarkAsContent::default();
    mark.agent_data.agent_id = expect.agent_id;
    mark.agent_data.session_id = expect.session_id;
    mark.parcel_data.local_id = 12;
    let bytes = wire(&mark, 3, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2);
        match &calls[1] {
            SceneCall::ParcelGodMark { local_id } => assert_eq!(*local_id, 12),
            other => panic!("expected a god mark post, got {other:?}"),
        }
    }

    // A mismatched agent drops it too, the same generic check.
    let mut foreign_mark = ferroan_protocol::msgs::ParcelGodMarkAsContent::default();
    foreign_mark.agent_data.agent_id = Uuid::from_u128(98);
    foreign_mark.agent_data.session_id = expect.session_id;
    foreign_mark.parcel_data.local_id = 12;
    let bytes = wire(&foreign_mark, 4, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the mark mismatch posted nothing");
}

// ---- Q858: the viewer's own god-mode toggle ----

/// Q858 (P5.105): the pin library's own datagram for
/// `RequestGodlikePowers`, `fixtures/oracle/packet/RequestGodlikePowers.bin`,
/// generated from the libopenmetaverse revision REFERENCES.md names as the
/// OpenMetaverse build Tranquillity ships (NuGet `UtopiaSkye.OpenMetaverse`
/// 1.2.9). Its 49-byte body is the template's two blocks read by hand from
/// `message_template.msg` 5709-5720 — AgentID and SessionID as the generator's
/// UUID fill, `Godlike` as the `true` byte its BOOL row fills with, and the
/// token the viewer packs as null — and the circuit posts the one bool the
/// packet carries, which is what `LLClientView.HandleRequestGodlikePowers`
/// (11368-11378) hands `GodsModule.RequestGodlikePowers` (157-171).
///
/// The mismatched session below is the templated encoder's rather than a
/// second datagram, because the gate it exercises is Ferroan's own: the
/// `IdCheck{agent: 0, session: 16}` the template gives the message, which the
/// pin's handler relies on before it reads the packet at all
/// (`LLClientView.cs` 11372).
#[tokio::test]
async fn the_pinned_god_powers_request_datagram_posts_the_toggle() {
    use ferroan_protocol::msgs::RequestGodlikePowers;

    let (mut state, seen) = recording_state();
    let expect = fill_expect();
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/RequestGodlikePowers.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(
        packet.id,
        RequestGodlikePowers::ID,
        "the fixture carries the number the template declares"
    );
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    // The body by hand: two UUIDs at 0 and 16, the bool at 32, the token at
    // 33, inside the template's 49 body bytes. What this row pins is that
    // layout and the `Godlike` byte. It does not pin that a field read from
    // the wrong slot would post a different call: the generator fills all
    // three UUID slots with the same value, so a wrong slot would post the
    // same one.
    assert_eq!(packet.body.len(), 49, "the template's 49 body bytes");
    for offset in [0usize, 16, 33] {
        let mut fill = [0u8; 16];
        fill.copy_from_slice(&packet.body[offset..offset + 16]);
        assert_eq!(
            Uuid::from_bytes(fill),
            ORACLE_FILL_UUID,
            "the UUID at body byte {offset}"
        );
    }
    assert_eq!(
        packet.body[32], 0x01,
        "Godlike is the generator's true byte"
    );
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the datagram posts once");
        match &calls[0] {
            SceneCall::RequestGodlikePowers { godlike } => {
                assert!(*godlike, "the packet's Godlike byte is true");
            }
            other => panic!("expected a god powers post, got {other:?}"),
        }
    }

    // A mismatched session drops it at the generic check, so the scene is
    // never reached and the frame's own session comparison has nothing left
    // to do (`docs/found/Q858.md` records that as the one divergence).
    let mut foreign = RequestGodlikePowers::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.request_block.godlike = true;
    let bytes = wire(&foreign, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the session mismatch posted nothing");
}

/// Q858's answer out through the real circuit, against the pin library's own
/// (258): `fixtures/oracle/packet/GrantGodlikePowers.bin`. The circuit opens
/// for real through `UseCircuitCode`, so the ids it stamps are the ones the
/// generator filled and the AgentData half of the body compares byte for byte
/// with the fixture. Two fields differ and both are the row's own:
///
/// * the level byte is 200, the rights level the controller settled on, where
///   the fixture carries `0x2A` — the table `docs/PROTOCOL.md` keeps for a u8
///   and not a level any region answers;
/// * the token is nil, which `GodController.cs` 219's
///   `SendAdminResponse(UUID.Zero, …)` asks for and `circuit.rs` stamps, where
///   the fixture carries the generator's fill because
///   `GodsModule.cs` 167 passes the packet's own token to
///   `ScenePresence.GrantGodlikePowers` (5122-5131), which never reads it.
///
/// The fixture re-encodes byte for byte from its own decode through
/// Ferroan's writer, so the template's layout is the pin's serializer's.
#[tokio::test]
async fn the_god_powers_answer_matches_the_pinned_datagram() {
    use ferroan_protocol::{PacketFlags, msgs::GrantGodlikePowers};

    let pinned = include_bytes!("../../../fixtures/oracle/packet/GrantGodlikePowers.bin");
    reencodes::<GrantGodlikePowers>(pinned, "grant");

    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    // The generator's fill for both ids, so the circuit's own stamp is the
    // fixture's and the two bodies can be compared.
    let expect = fill_expect();
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    // The login's own replies are not what this test reads.
    io.sent.lock().unwrap().clear();
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::GrantGodlikePowers(
            ferroan_scene::god_mode::GOD_LEVEL,
        ));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == GrantGodlikePowers::ID)
        .collect();
    assert_eq!(found.len(), 1, "one GrantGodlikePowers on the wire");
    let got = parse_packet(found[0]).unwrap();
    let want = parse_packet(pinned).unwrap();
    assert_eq!(got.id, want.id, "the (258) number");
    assert_eq!(
        got.flags & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        want.flags & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        "the flag bits: reliable and not zerocoded, as the template says"
    );
    assert_eq!(got.body.len(), want.body.len(), "the body's length");
    assert_eq!(
        got.body[..32],
        want.body[..32],
        "the AgentData the circuit stamps is the fixture's"
    );
    assert_eq!(got.body[32], 200, "the level the region answers");
    assert_eq!(want.body[32], 0x2A, "the generator's u8 fill");
    assert!(
        got.body[33..].iter().all(|byte| *byte == 0),
        "the nil token `GodController.cs` 219 asks for"
    );
    assert_eq!(
        &want.body[33..],
        &ORACLE_FILL_UUID.as_bytes()[..],
        "the fixture's token is the generator's fill"
    );
}

// ---- Q658a: the parcel freeze and the eject ----

/// The LLUUID and u32 fills `docs/PROTOCOL.md` 149-171 records for the
/// libopenmetaverse datagrams, which is what
/// `fixtures/oracle/packet/{FreezeUser,EjectUser}.bin` carry: every UUID field
/// reads the same fill and every u32 reads `0x01020304`.
const ORACLE_FILL_UUID: Uuid = Uuid::from_u128(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff);
const ORACLE_FILL_U32: u32 = 0x0102_0304;

/// One body read by hand from the template's layout
/// (`message_template.msg` 3812-3824 and 3830-3842): AgentID, SessionID and
/// TargetID as three UUIDs in the order the encoder writes them
/// (`ferroan-protocol/src/lib.rs` 543, `Uuid::as_bytes`), then Flags as a
/// little-endian u32 — 52 bytes, the datagram's own 62 less its 10-byte header.
/// Both packets declare the same four fields, so this is what tells the two
/// posts apart from each other rather than from the decoder.
fn oracle_fill_body(body: &[u8]) {
    assert_eq!(body.len(), 52, "the body is the template's 52 bytes");
    for offset in [0usize, 16, 32] {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&body[offset..offset + 16]);
        assert_eq!(
            Uuid::from_bytes(bytes),
            ORACLE_FILL_UUID,
            "the UUID at body byte {offset}"
        );
    }
    let mut flags = [0u8; 4];
    flags.copy_from_slice(&body[48..52]);
    assert_eq!(
        u32::from_le_bytes(flags),
        ORACLE_FILL_U32,
        "the flags at body bytes 48..52"
    );
}

/// The identity both C# datagrams name: every UUID field of an oracle body
/// carries the same fill, so the circuit's agent and session are that fill.
fn fill_expect() -> CircuitExpect {
    CircuitExpect {
        agent_id: ORACLE_FILL_UUID,
        session_id: ORACLE_FILL_UUID,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    }
}

/// A circuit whose scene records every call it is handed.
fn recording_state() -> (State, Arc<Mutex<Vec<SceneCall>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    (state, seen)
}

/// One C# datagram through a circuit of its own, and the sink its calls went
/// to. The two datagrams cannot share one circuit because both carry the
/// oracle header's sequence 0 (`docs/PROTOCOL.md` 171), and a reliable packet
/// whose sequence the circuit has already noted is a replay it drops
/// (`circuit.rs` 3052-3054) — the second would post nothing and the test would
/// read that as a missing arm.
async fn posts_for(name: &str, number: u16) -> Arc<Mutex<Vec<SceneCall>>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet")
        .join(format!("{name}.bin"));
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::MsgId::Low(number),
        "{name} carries the number message_template.msg declares"
    );
    assert!(
        valid_packet_ids(&packet, &fill_expect()),
        "{name}'s ids match the circuit's"
    );
    oracle_fill_body(&packet.body);
    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &fill_expect(), &packet, bytes.len())
        .await
        .unwrap();
    seen
}

/// Q658a's two inbound packets forward the way the pin's handlers pass them
/// on, read off the C# datagrams `fixtures/oracle/packet/` keeps byte for
/// byte. `HandleFreezeUser` (LLClientView.cs 8922-8932) and `HandleEjectUser`
/// (8934-8944) read no id of their own: each invokes the handler with
/// `c.m_agentId`, `Data.Flags` and `Data.TargetID`, so the circuit's own agent
/// is what posts and the packet's `AgentID` only has to match it.
///
/// The mismatched-session case below is the templated encoder's rather than a
/// third datagram, because the gate it exercises is Ferroan's own — the
/// `IdCheck{agent: 0, session: 16}` the template gives both packets, which the
/// two handlers above rely on before they read `c.m_agentId` — and the C#
/// datagram passes it.
#[tokio::test]
async fn the_parcel_freeze_and_eject_packets_forward() {
    let seen = posts_for("FreezeUser", 168).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the freeze datagram posts once");
        match &calls[0] {
            SceneCall::ParcelFreeze { flags, target } => {
                assert_eq!(*flags, ORACLE_FILL_U32);
                assert_eq!(*target, ORACLE_FILL_UUID);
            }
            other => panic!("expected a parcel freeze post, got {other:?}"),
        }
    }

    let seen = posts_for("EjectUser", 167).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the eject datagram posts once");
        match &calls[0] {
            SceneCall::ParcelEject { flags, target } => {
                assert_eq!(*flags, ORACLE_FILL_U32);
                assert_eq!(*target, ORACLE_FILL_UUID);
            }
            other => panic!("expected a parcel eject post, got {other:?}"),
        }
    }

    // A mismatched session drops it at the generic check before either arm.
    let (mut state, seen) = recording_state();
    let mut foreign = ferroan_protocol::msgs::FreezeUser::default();
    foreign.agent_data.agent_id = ORACLE_FILL_UUID;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.data.target_id = ORACLE_FILL_UUID;
    foreign.data.flags = ORACLE_FILL_U32;
    let bytes = wire(&foreign, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &fill_expect()));
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &fill_expect(), &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(calls.is_empty(), "the mismatch posted nothing");
}

/// Three ids that differ from one another and from `ORACLE_FILL_UUID`: the
/// circuit's own agent and session in the case below, and the target its
/// packet names.
const DISTINCT_AGENT: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
const DISTINCT_SESSION: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
const DISTINCT_TARGET: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);

/// The identity the target-field case gives the circuit: three different ids,
/// where both C# datagrams carry one fill in every UUID cell.
fn distinct_expect() -> CircuitExpect {
    CircuitExpect {
        agent_id: DISTINCT_AGENT,
        session_id: DISTINCT_SESSION,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    }
}

/// The three UUID cells of a `FreezeUser` or `EjectUser` body, read by hand at
/// the offsets `oracle_fill_body` reads, so a case built here is proved to
/// reach the arm with three different ids rather than resting on this
/// repository's encoder and decoder agreeing with each other.
fn body_uuids(body: &[u8]) -> [Uuid; 3] {
    assert_eq!(body.len(), 52, "the body is the template's 52 bytes");
    let mut ids = [DISTINCT_AGENT; 3];
    for (slot, offset) in ids.iter_mut().zip([0usize, 16, 32]) {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&body[offset..offset + 16]);
        *slot = Uuid::from_bytes(bytes);
    }
    ids
}

/// One hand-built datagram through a circuit of its own, and the sink its calls
/// went to. The body is read by hand before the circuit sees it, and the three
/// cells must be three different ids: that is the whole of what the case below
/// adds to the recorded datagrams.
async fn posts_for_hand_built<M: Msg>(
    message: &M,
    expect: &CircuitExpect,
) -> Arc<Mutex<Vec<SceneCall>>> {
    let bytes = wire(message, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(
        valid_packet_ids(&packet, expect),
        "the packet's agent and session are the circuit's"
    );
    let ids = body_uuids(&packet.body);
    assert_eq!(ids, [expect.agent_id, expect.session_id, DISTINCT_TARGET]);
    assert!(
        ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2],
        "the three UUID cells differ"
    );
    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), expect, &packet, bytes.len())
        .await
        .unwrap();
    seen
}

/// The field the pin's handlers take from the packet is `Data.TargetID`, and
/// neither recorded datagram can show it. Both carry one fill in all three of
/// their UUID cells, `fill_expect` makes the circuit's agent and session that
/// same fill, and `valid_packet_ids` requires the packet's `AgentID` and
/// `SessionID` to equal the circuit's before either arm runs — so in every
/// recorded case the four id-bearing fields hold one value, and a port that
/// posted the circuit's agent, or the packet's session, as the freeze or the
/// eject target would pass `the_parcel_freeze_and_eject_packets_forward` byte
/// for byte. Each packet here names a target that is a third id, and the post
/// must carry that id. The templated encoder builds them for the same reason
/// the mismatched-session case above does: the field is Ferroan's own reading
/// of the template's layout, which the recorded datagrams anchor once.
#[tokio::test]
async fn the_parcel_freeze_and_eject_target_is_the_packets_own_id() {
    let expect = distinct_expect();

    let mut freeze = ferroan_protocol::msgs::FreezeUser::default();
    freeze.agent_data.agent_id = DISTINCT_AGENT;
    freeze.agent_data.session_id = DISTINCT_SESSION;
    freeze.data.target_id = DISTINCT_TARGET;
    freeze.data.flags = ORACLE_FILL_U32;
    let seen = posts_for_hand_built(&freeze, &expect).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the freeze packet posts once");
        match &calls[0] {
            SceneCall::ParcelFreeze { flags, target } => {
                assert_eq!(*flags, ORACLE_FILL_U32);
                assert_eq!(
                    *target, DISTINCT_TARGET,
                    "the freeze target is the packet's own TargetID, not the circuit's agent or session"
                );
            }
            other => panic!("expected a parcel freeze post, got {other:?}"),
        }
    }

    let mut eject = ferroan_protocol::msgs::EjectUser::default();
    eject.agent_data.agent_id = DISTINCT_AGENT;
    eject.agent_data.session_id = DISTINCT_SESSION;
    eject.data.target_id = DISTINCT_TARGET;
    eject.data.flags = ORACLE_FILL_U32;
    let seen = posts_for_hand_built(&eject, &expect).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the eject packet posts once");
        match &calls[0] {
            SceneCall::ParcelEject { flags, target } => {
                assert_eq!(*flags, ORACLE_FILL_U32);
                assert_eq!(
                    *target, DISTINCT_TARGET,
                    "the eject target is the packet's own TargetID, not the circuit's agent or session"
                );
            }
            other => panic!("expected a parcel eject post, got {other:?}"),
        }
    }
}

// ---- Q866: the group finance and vote doors ----

/// The two ids the five requests name beside the circuit's own: the group and
/// the request or transaction id. The recorded datagrams cannot tell these
/// apart from the agent and the session, because every UUID cell of an oracle
/// body carries one fill — `the_parcel_freeze_and_eject_target_is_the_packets_
/// own_id` above gives the reason the distinct case exists, and the five doors
/// need it for the same one.
const DISTINCT_GROUP: Uuid = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
const DISTINCT_REQUEST: Uuid = Uuid::from_u128(0x5555_5555_5555_5555_5555_5555_5555_5555);

/// The four UUID cells of a group finance or vote body, read by hand at the
/// offsets the template's block order gives. `AgentData`'s AgentID and
/// SessionID sit at 0 and 16 for all five. The third cell is the
/// (353)/(355)/(357) `AgentData` GroupID or the (359)/(361) `GroupData`
/// GroupID at 32: the two vote packets' `AgentData` stops at SessionID and
/// carries the group in its own `GroupData` block. The fourth is the
/// (353)/(355)/(357) `MoneyData` RequestID or the (359)/(361)
/// `TransactionData` TransactionID at 48 (`message_template.msg` 7744-7756,
/// 7881-7895 and 7931-7945). `body_len` is the template's own: 72 for the
/// three `MoneyData` requests, 64 for the two `TransactionData` ones.
fn finance_body_uuids(body: &[u8], body_len: usize) -> [Uuid; 4] {
    assert_eq!(body.len(), body_len, "the body is the template's own");
    let mut ids = [DISTINCT_AGENT; 4];
    for (slot, offset) in ids.iter_mut().zip([0usize, 16, 32, 48]) {
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&body[offset..offset + 16]);
        *slot = Uuid::from_bytes(bytes);
    }
    ids
}

/// One of the five recorded Q866 datagrams through a circuit of its own, and
/// the sink its calls went to. The shape `posts_for` gives, with the finance
/// messages' own body: four UUID cells and, for the three `MoneyData`
/// requests, the two interval fields at 64 and 68 — `oracle_fill_body`'s
/// 52-byte shape cannot serve a 72- or 64-byte body.
async fn posts_for_finance(name: &str, number: u16, body_len: usize) -> Arc<Mutex<Vec<SceneCall>>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet")
        .join(format!("{name}.bin"));
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::MsgId::Low(number),
        "{name} carries the number message_template.msg declares"
    );
    assert!(
        valid_packet_ids(&packet, &fill_expect()),
        "{name}'s ids match the circuit's"
    );
    for (cell, id) in finance_body_uuids(&packet.body, body_len)
        .into_iter()
        .enumerate()
    {
        assert_eq!(id, ORACLE_FILL_UUID, "the UUID at body cell {cell}");
    }
    if body_len == 72 {
        for offset in [64usize, 68] {
            let mut interval = [0u8; 4];
            interval.copy_from_slice(&packet.body[offset..offset + 4]);
            assert_eq!(
                i32::from_le_bytes(interval),
                ORACLE_FILL_U32 as i32,
                "the interval at body bytes {offset}..{}",
                offset + 4
            );
        }
    }
    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &fill_expect(), &packet, bytes.len())
        .await
        .unwrap();
    seen
}

/// The five recorded Q866 datagrams each post the call the pin's handler
/// would have invoked its event with: `HandleGroupAccountSummaryRequest`
/// (`LLClientView.cs` 11833-11837) reads `AgentData.GroupID` alone — the
/// `MoneyData` block's RequestID, IntervalDays and CurrentInterval never ride
/// the event — `HandleGroupAccountDetailsRequest` (11827-11831) and
/// `HandleGroupTransactionsDetailsRequest` (11839-11844) read GroupID and
/// RequestID, and `HandleGroupActiveProposalsRequest` (11821-11825) and
/// `HandleGroupVoteHistoryRequest` (11815-11819) read `GroupData.GroupID` and
/// `TransactionData.TransactionID`. The datagrams carry one fill in every
/// cell, so this test proves the arms fire and post once each; which cell
/// feeds which field is the distinct case below.
#[tokio::test]
async fn the_five_group_finance_and_vote_datagrams_post() {
    let seen = posts_for_finance("GroupAccountSummaryRequest", 353, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the summary datagram posts once");
        match &calls[0] {
            SceneCall::GroupAccountSummary(group) => {
                assert_eq!(*group, ORACLE_FILL_UUID);
            }
            other => panic!("expected a group account summary post, got {other:?}"),
        }
    }

    let seen = posts_for_finance("GroupAccountDetailsRequest", 355, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the details datagram posts once");
        match &calls[0] {
            SceneCall::GroupAccountDetails { group, request_id } => {
                assert_eq!(*group, ORACLE_FILL_UUID);
                assert_eq!(*request_id, ORACLE_FILL_UUID);
            }
            other => panic!("expected a group account details post, got {other:?}"),
        }
    }

    let seen = posts_for_finance("GroupAccountTransactionsRequest", 357, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the transactions datagram posts once");
        match &calls[0] {
            SceneCall::GroupAccountTransactions { group, request_id } => {
                assert_eq!(*group, ORACLE_FILL_UUID);
                assert_eq!(*request_id, ORACLE_FILL_UUID);
            }
            other => panic!("expected a group account transactions post, got {other:?}"),
        }
    }

    let seen = posts_for_finance("GroupActiveProposalsRequest", 359, 64).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the proposals datagram posts once");
        match &calls[0] {
            SceneCall::GroupActiveProposals {
                group,
                transaction_id,
            } => {
                assert_eq!(*group, ORACLE_FILL_UUID);
                assert_eq!(*transaction_id, ORACLE_FILL_UUID);
            }
            other => panic!("expected a group active proposals post, got {other:?}"),
        }
    }

    let seen = posts_for_finance("GroupVoteHistoryRequest", 361, 64).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the vote history datagram posts once");
        match &calls[0] {
            SceneCall::GroupVoteHistory {
                group,
                transaction_id,
            } => {
                assert_eq!(*group, ORACLE_FILL_UUID);
                assert_eq!(*transaction_id, ORACLE_FILL_UUID);
            }
            other => panic!("expected a group vote history post, got {other:?}"),
        }
    }
}

/// One hand-built datagram through a circuit of its own, and the sink its
/// calls went to, with the four UUID cells read by hand before the circuit
/// sees it: the agent, the session, the group and the request or transaction,
/// all four different.
async fn posts_for_distinct_finance<M: Msg>(
    message: &M,
    expect: &CircuitExpect,
    body_len: usize,
) -> Arc<Mutex<Vec<SceneCall>>> {
    let bytes = wire(message, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(
        valid_packet_ids(&packet, expect),
        "the packet's agent and session are the circuit's"
    );
    let ids = finance_body_uuids(&packet.body, body_len);
    assert_eq!(
        ids[0], expect.agent_id,
        "the AgentID cell is the circuit's own agent"
    );
    assert_eq!(
        ids[1], expect.session_id,
        "the SessionID cell is the circuit's own session"
    );
    assert!(
        ids.windows(2).all(|pair| pair[0] != pair[1])
            && ids[0] != ids[2]
            && ids[1] != ids[3]
            && ids[0] != ids[3],
        "the four UUID cells differ"
    );
    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), expect, &packet, bytes.len())
        .await
        .unwrap();
    seen
}

/// The posts take each id from its own cell. A port that posted the circuit's
/// agent, the packet's session, or the request id where the handler reads the
/// group — or read the group where it reads the transaction — would pass
/// `the_five_group_finance_and_vote_datagrams_post` byte for byte, because
/// every cell of a recorded datagram holds one fill. The (353)'s post is the
/// group alone: the pin's handler reads `AgentData.GroupID` and invokes
/// `OnGroupAccountSummaryRequest` with the client, the agent and the group
/// (`LLClientView.cs` 11833-11837), so the request id, the interval days and
/// the current interval stay in the packet and have no room in the post —
/// which the bare-id variant shape says at compile time, and the 7 and 1
/// set below witness on the wire.
#[tokio::test]
async fn the_finance_posts_take_each_id_from_its_own_cell() {
    let expect = distinct_expect();
    let group = DISTINCT_GROUP;
    let request = DISTINCT_REQUEST;

    let mut summary = ferroan_protocol::msgs::GroupAccountSummaryRequest::default();
    summary.agent_data.agent_id = DISTINCT_AGENT;
    summary.agent_data.session_id = DISTINCT_SESSION;
    summary.agent_data.group_id = group;
    summary.money_data.request_id = request;
    summary.money_data.interval_days = 7;
    summary.money_data.current_interval = 1;
    let seen = posts_for_distinct_finance(&summary, &expect, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the summary packet posts once");
        match &calls[0] {
            SceneCall::GroupAccountSummary(posted) => assert_eq!(
                *posted, group,
                "the summary post is the packet's GroupID cell, not its agent, its session or its request id"
            ),
            other => panic!("expected a group account summary post, got {other:?}"),
        }
    }

    let mut details = ferroan_protocol::msgs::GroupAccountDetailsRequest::default();
    details.agent_data.agent_id = DISTINCT_AGENT;
    details.agent_data.session_id = DISTINCT_SESSION;
    details.agent_data.group_id = group;
    details.money_data.request_id = request;
    details.money_data.interval_days = 7;
    details.money_data.current_interval = 1;
    let seen = posts_for_distinct_finance(&details, &expect, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the details packet posts once");
        match &calls[0] {
            SceneCall::GroupAccountDetails {
                group: posted_group,
                request_id,
            } => {
                assert_eq!(
                    *posted_group, group,
                    "the details post is the packet's GroupID cell"
                );
                assert_eq!(
                    *request_id, request,
                    "the details post is the packet's RequestID cell, not its group, its agent or its session"
                );
            }
            other => panic!("expected a group account details post, got {other:?}"),
        }
    }

    let mut transactions = ferroan_protocol::msgs::GroupAccountTransactionsRequest::default();
    transactions.agent_data.agent_id = DISTINCT_AGENT;
    transactions.agent_data.session_id = DISTINCT_SESSION;
    transactions.agent_data.group_id = group;
    transactions.money_data.request_id = request;
    transactions.money_data.interval_days = 7;
    transactions.money_data.current_interval = 1;
    let seen = posts_for_distinct_finance(&transactions, &expect, 72).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the transactions packet posts once");
        match &calls[0] {
            SceneCall::GroupAccountTransactions {
                group: posted_group,
                request_id,
            } => {
                assert_eq!(
                    *posted_group, group,
                    "the transactions post is the packet's GroupID cell"
                );
                assert_eq!(
                    *request_id, request,
                    "the transactions post is the packet's RequestID cell"
                );
            }
            other => panic!("expected a group account transactions post, got {other:?}"),
        }
    }

    let mut proposals = ferroan_protocol::msgs::GroupActiveProposalsRequest::default();
    proposals.agent_data.agent_id = DISTINCT_AGENT;
    proposals.agent_data.session_id = DISTINCT_SESSION;
    proposals.group_data.group_id = group;
    proposals.transaction_data.transaction_id = request;
    let seen = posts_for_distinct_finance(&proposals, &expect, 64).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the proposals packet posts once");
        match &calls[0] {
            SceneCall::GroupActiveProposals {
                group: posted_group,
                transaction_id,
            } => {
                assert_eq!(
                    *posted_group, group,
                    "the proposals post is the packet's GroupData GroupID cell"
                );
                assert_eq!(
                    *transaction_id, request,
                    "the proposals post is the packet's TransactionData TransactionID cell, not its group"
                );
            }
            other => panic!("expected a group active proposals post, got {other:?}"),
        }
    }

    let mut history = ferroan_protocol::msgs::GroupVoteHistoryRequest::default();
    history.agent_data.agent_id = DISTINCT_AGENT;
    history.agent_data.session_id = DISTINCT_SESSION;
    history.group_data.group_id = group;
    history.transaction_data.transaction_id = request;
    let seen = posts_for_distinct_finance(&history, &expect, 64).await;
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the vote history packet posts once");
        match &calls[0] {
            SceneCall::GroupVoteHistory {
                group: posted_group,
                transaction_id,
            } => {
                assert_eq!(
                    *posted_group, group,
                    "the vote history post is the packet's GroupData GroupID cell"
                );
                assert_eq!(
                    *transaction_id, request,
                    "the vote history post is the packet's TransactionData TransactionID cell"
                );
            }
            other => panic!("expected a group vote history post, got {other:?}"),
        }
    }
}

/// A foreign session drops the (355) at the generic id check before any arm,
/// and the (353) cut mid-cell — 8 bytes into the GroupID cell — drops at the
/// arm's own decode: a short read that is not at the body's end is
/// [`ferroan_protocol`]'s `Eof`, so the `if let Ok` guard the five arms carry
/// posts nothing rather than the circuit reading a half-built request. The id
/// check is Ferroan's reading of the template's `IdCheck{agent: 0, session:
/// 16}`, which the pin's handlers rely on before they read `c.m_agentId`.
#[tokio::test]
async fn a_foreign_session_or_a_mid_cell_cut_posts_nothing_for_the_five() {
    let (mut state, seen) = recording_state();
    let mut foreign = ferroan_protocol::msgs::GroupAccountDetailsRequest::default();
    foreign.agent_data.agent_id = ORACLE_FILL_UUID;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.agent_data.group_id = ORACLE_FILL_UUID;
    foreign.money_data.request_id = ORACLE_FILL_UUID;
    let bytes = wire(&foreign, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &fill_expect()));
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &fill_expect(), &packet, bytes.len())
        .await
        .unwrap();
    {
        let mismatch = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert!(mismatch.is_empty(), "the mismatch posted nothing");
    }

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/GroupAccountSummaryRequest.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    let cut = &bytes[..bytes.len() - 32];
    let packet = parse_packet(cut).unwrap();
    assert_eq!(
        packet.body.len(),
        40,
        "the body ends 8 bytes into the GroupID cell"
    );
    let (mut cut_state, cut_seen) = recording_state();
    let io = FakeIo::default();
    cut_state
        .handle(&io, peer(), &fill_expect(), &packet, cut.len())
        .await
        .unwrap();
    let cut_calls = cut_seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(cut_calls.is_empty(), "the mid-cell cut posted nothing");
}

/// The same datagram cut at a cell boundary decodes, and the arm posts the
/// fields the body does carry: the template reader fills a field missing from
/// the end of a body with zeroes (`ferroan-protocol`'s `Reader::take`, and its
/// tests), so a 48-byte body reads the GroupID cell
/// and zeroes the whole `MoneyData` block — the pin's handler would be invoked
/// with the zeroed request id, and the (353)'s post is the group alone anyway.
/// The arm adds no strictness of its own beyond the decoder's.
#[tokio::test]
async fn a_body_cut_at_a_cell_boundary_decodes_with_the_missing_block_zeroed() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/GroupAccountSummaryRequest.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    let cut = &bytes[..bytes.len() - 24];
    let packet = parse_packet(cut).unwrap();
    assert_eq!(
        packet.body.len(),
        48,
        "the body is the template's less the MoneyData block"
    );
    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &fill_expect(), &packet, cut.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the boundary cut posts the summary once");
    assert!(
        matches!(
            &calls[0],
            SceneCall::GroupAccountSummary(group) if *group == ORACLE_FILL_UUID
        ),
        "the summary post is the group cell the body carries, got {:?}",
        calls[0]
    );
}

// ---- Q651: the access and ban list packets ----

/// Q651's two inbound packets forward the way the pin's handlers pass
/// them on: the request carries the parcel's local id and nothing else —
/// `SendAccessList` (LandObject.cs 1075-1077) reads none of the request's
/// ids — and the update posts the packet's flags, transaction id and local
/// id with each block's ID and Time in packet order; the block's own flags
/// never travel, because a stored row carries the packet's flags word
/// (LandObject.cs 1157-1162). A mismatched session drops at the generic
/// check for both.
#[tokio::test]
async fn the_access_list_packets_forward_the_ids_and_the_blocks() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // The request: flags and sequence stay in the packet; only the local
    // id forwards.
    let mut request = ferroan_protocol::msgs::ParcelAccessListRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.data.sequence_id = 42;
    request.data.flags = 0x1B;
    request.data.local_id = 7;
    let bytes = wire(&request, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelAccessRequest { local_id } => {
                assert_eq!(*local_id, 7);
            }
            other => panic!("expected an access request, got {other:?}"),
        }
    }

    // The update: every block's ID and Time posts, in packet order, under
    // the packet's flags and transaction.
    let transaction = Uuid::from_u128(0x7a1);
    let agent_a = Uuid::from_u128(0x61);
    let agent_b = Uuid::from_u128(0x62);
    let mut update = ferroan_protocol::msgs::ParcelAccessListUpdate::default();
    update.agent_data.agent_id = expect.agent_id;
    update.agent_data.session_id = expect.session_id;
    update.data.flags = 3;
    update.data.local_id = 7;
    update.data.transaction_id = transaction;
    update.data.sequence_id = 9;
    update
        .list
        .push(ferroan_protocol::msgs::parcel_access_list_update::List {
            id: agent_a,
            time: 100,
            flags: 1,
        });
    update
        .list
        .push(ferroan_protocol::msgs::parcel_access_list_update::List {
            id: agent_b,
            time: 0,
            flags: 2,
        });
    let bytes = wire(&update, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2);
        match &calls[1] {
            SceneCall::ParcelAccessUpdate {
                flags,
                transaction_id,
                local_id,
                entries,
            } => {
                assert_eq!(*flags, 3, "the packet's raw flags post");
                assert_eq!(*transaction_id, transaction);
                assert_eq!(*local_id, 7);
                assert_eq!(
                    entries.as_slice(),
                    &[(agent_a, 100), (agent_b, 0)][..],
                    "only the block's ID and Time travel"
                );
            }
            other => panic!("expected an access update, got {other:?}"),
        }
    }

    // A mismatched session drops both packets at the generic check.
    let mut foreign = ferroan_protocol::msgs::ParcelAccessListUpdate::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.data.flags = 1;
    foreign.data.local_id = 7;
    let bytes = wire(&foreign, 3, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let mut foreign_request = ferroan_protocol::msgs::ParcelAccessListRequest::default();
    foreign_request.agent_data.agent_id = expect.agent_id;
    foreign_request.agent_data.session_id = Uuid::from_u128(99);
    foreign_request.data.local_id = 7;
    let bytes = wire(&foreign_request, 4, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the mismatches posted nothing");
}

/// Q662's experience flags post raw through the circuit's update arm like
/// any other word: a `ParcelAccessListUpdate` with flags 8 or `0x10` reaches
/// the scene carrying the packet's own flags, transaction id, local id and
/// each block's ID and Time — the arm has no flag-dependent branch, and the
/// powers and the stored word (LandManagementModule.cs 708-711,
/// LandObject.cs 1155-1165) are the scene's. The flags-3 forwarding
/// `the_access_list_packets_forward_the_ids_and_the_blocks` pins does not
/// catch a branch that filters the word: 3 & 3 is 3, so a branch keeping
/// only the low bits forwards the same value and breaks the experience
/// bits, which this test posts raw.
#[tokio::test]
async fn the_experience_flag_updates_post_their_raw_flags() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let agent_d = Uuid::from_u128(0x64);
    let agent_e = Uuid::from_u128(0x65);
    for (index, flags) in [8u32, 0x10].into_iter().enumerate() {
        let agent = if flags == 8 { agent_d } else { agent_e };
        let mut update = ferroan_protocol::msgs::ParcelAccessListUpdate::default();
        update.agent_data.agent_id = expect.agent_id;
        update.agent_data.session_id = expect.session_id;
        update.data.flags = flags;
        update.data.local_id = 7;
        update.data.transaction_id = Uuid::from_u128(0x7a1 + index as u128);
        update.data.sequence_id = 9;
        update
            .list
            .push(ferroan_protocol::msgs::parcel_access_list_update::List {
                id: agent,
                time: 3600,
                // The block's own flags never reach a stored row
                // (LandObject.cs 1157-1162) and the arm does not read them;
                // the packet carries one that differs from the word to show
                // it.
                flags: 1,
            });
        let bytes = wire(&update, index as u32 + 1, &[]);
        let packet = parse_packet(&bytes).unwrap();
        assert!(valid_packet_ids(&packet, &expect), "the ids match");
        state
            .handle(&io, peer(), &expect, &packet, bytes.len())
            .await
            .unwrap();
    }
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "both updates posted");
    let (allow_flags, allow_id, allow_time, allow_entries) = match &calls[0] {
        SceneCall::ParcelAccessUpdate {
            flags,
            transaction_id,
            local_id,
            entries,
        } => {
            assert_eq!(*local_id, 7);
            assert_eq!(
                transaction_id,
                &Uuid::from_u128(0x7a1),
                "the allow update's transaction"
            );
            (*flags, agent_d, 3600, entries)
        }
        other => panic!("expected the allow update, got {other:?}"),
    };
    let (block_flags, block_id, block_time, block_entries) = match &calls[1] {
        SceneCall::ParcelAccessUpdate {
            flags,
            transaction_id,
            local_id,
            entries,
        } => {
            assert_eq!(*local_id, 7);
            assert_eq!(
                transaction_id,
                &Uuid::from_u128(0x7a2),
                "the block update's transaction"
            );
            (*flags, agent_e, 3600, entries)
        }
        other => panic!("expected the block update, got {other:?}"),
    };
    assert_eq!(allow_flags, 8, "the allow bit posts raw, not masked to 3");
    assert_eq!(
        allow_entries.as_slice(),
        &[(allow_id, allow_time)][..],
        "only the block's ID and Time travel"
    );
    assert_eq!(
        block_flags, 0x10,
        "the block bit posts raw, not masked to 3"
    );
    assert_eq!(
        block_entries.as_slice(),
        &[(block_id, block_time)][..],
        "only the block's ID and Time travel"
    );
}

/// The reply datagram against the pinned assembly's own bytes: for each
/// of the fixture's five wire cases, the message the frame builds and the
/// circuit encodes is byte-identical to the packet
/// `SendLandAccessListData` (LLClientView.cs 6895-6920) put on the wire —
/// the flag byte 0xC0 (reliable and zero-coded, the packet class's
/// defaults), sequence 0, the parcel's local id, the bucket's flag on the
/// packet and stamped on every block including the zero entry's, and the
/// entries in the order the frame queued them. The plain recording is the
/// same packet before the run-length zero coder; the datagram that leaves
/// is the zero-coded one.
#[test]
fn the_access_list_reply_bytes_match_the_pinned_packets() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/access-list/observations.json"),
    )
    .expect("the fixture reads");
    let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(
        fixture["revision"].as_str().expect("the pin"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the fixture records the row's pin"
    );
    let users = fixture["users"].as_object().expect("the users map");
    let user = |name: &str| {
        Uuid::parse_str(users[name].as_str().expect("a user uuid"))
            .unwrap_or_else(|error| panic!("the fixture's {name} parses: {error}"))
    };
    let cases = fixture["wire"].as_array().expect("the wire cases");
    assert_eq!(cases.len(), 5, "the five recorded packets");
    for case in cases {
        let id = case["id"].as_str().expect("the case name");
        let mut message = ferroan_protocol::msgs::ParcelAccessListReply::default();
        message.data.agent_id = user(case["agent"].as_str().expect("the agent"));
        message.data.sequence_id = 0;
        message.data.flags = case["flags"].as_u64().expect("the bucket flag") as u32;
        message.data.local_id = case["localId"].as_i64().expect("the local id") as i32;
        for entry in case["entries"].as_array().expect("the entries") {
            message
                .list
                .push(ferroan_protocol::msgs::parcel_access_list_reply::List {
                    id: user(entry["agent"].as_str().expect("the entry agent")),
                    time: entry["time"].as_i64().expect("the entry time") as i32,
                    flags: entry["blockFlags"].as_u64().expect("the block flags") as u32,
                });
        }
        let bytes = wire(&message, 0, &[]);
        // The fixture records upper-case hex, the way the pin's
        // `Convert.ToHexString` writes it.
        let hex: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
        assert_eq!(
            hex,
            case["zero"].as_str().expect("the recorded datagram"),
            "{id}: the datagram is the pinned packet's"
        );
        // The flag byte reads off both recordings: 0xC0 is
        // MSG_RELIABLE (0x40) with MSG_ZEROCODED (0x80), the packet
        // class's own defaults the pin's send path leaves alone.
        assert!(bytes[0] & 0xC0 == 0xC0, "{id}: reliable and zero-coded");
        assert_eq!(bytes[1..5], [0, 0, 0, 0], "{id}: sequence 0");
    }
}

/// Q661: both parcel media packets are the pinned sender's, byte for byte.
///
/// `fixtures/parcel-media/observations.json` records what
/// `LLClientView.SendParcelMediaUpdate` (`LLClientView.cs` 13081-13097) and
/// `SendParcelMediaCommand` (13071-13079) put on the wire at Pin10
/// `7dbaf74dd6`, captured from the pin's own `LLClientView` over a real
/// `LLUDPClient` and decoded back through its own `Packet.BuildPacket` before
/// it was recorded, so the fixture cannot drift from the sender.
/// `tools/parcel-media-oracle` writes it.
///
/// Every case is compared twice: the whole datagram against the capture, and
/// each field against the pin's own decode of it. The field half is what names
/// the row's eight and three — a builder that swapped the width and the height,
/// dropped the description, wrote the loop as a bit or cut the text at the
/// wrong bound would still have to differ in one of them. The command half
/// also ties every `ferroan_scene::parcel_media::command` constant to the
/// pin's own recorded enum name and value: the recording carries the pin's
/// `commandName` beside `command`, so this is the one place the constants'
/// name→value mapping meets the pin rather than the literals written beside
/// them in the scene's own test.
#[test]
fn the_parcel_media_packets_match_the_pinned_sender() {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/parcel-media/observations.json"),
    )
    .expect("the fixture reads");
    let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(
        fixture["revision"].as_str().expect("the pin"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the fixture records the row's pin"
    );
    // The text fields go through `Util.StringToBytes256`, which is the
    // package's own `Utils.StringToBytes(str, 255)`; the recording names the
    // assembly version it ran, and a different one would answer differently.
    assert_eq!(
        fixture["openmetaverse"].as_str().expect("the assembly"),
        "1.2.0.0",
        "the recording ran the package the pin references"
    );

    let cases = fixture["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 25, "the recorded cases");
    let mut updates = 0_usize;
    let mut commands = 0_usize;
    for case in cases {
        let id = case["id"].as_str().expect("the case name");
        let kind = case["kind"].as_str().expect("the kind");
        let sequence = case["sequence"].as_u64().expect("the sequence") as u32;
        let want = case["datagram"].as_str().expect("the datagram");
        // Both packets are `Unencoded` in the template (8978 and 8991) and the
        // pin's packet classes set `Header.Reliable`, so the capture is
        // reliable and plain — which is what `encode_payload` gives.
        assert!(
            case["reliable"].as_bool().expect("the reliable flag"),
            "{id}: the pin sent it reliable"
        );
        assert!(
            !case["zerocoded"].as_bool().expect("the zerocoded flag"),
            "{id}: the pin did not zero-code it"
        );
        assert_eq!(
            &want[0..2],
            "40",
            "{id}: the capture's flag byte is RELIABLE"
        );

        let bytes = match kind {
            "update" => {
                updates += 1;
                let input = &case["input"];
                let args = ferroan_scene::parcel_media::ParcelMediaUpdateArgs {
                    media_url: hex_text(input["url"].as_str().expect("the url")),
                    media_id: Uuid::parse_str(input["texture"].as_str().expect("the texture"))
                        .unwrap_or_else(|error| panic!("{id}: the texture parses: {error}")),
                    media_auto_scale: input["autoScale"].as_u64().expect("the autoscale") as u8,
                    media_type: hex_text(input["type"].as_str().expect("the type")),
                    media_desc: hex_text(input["desc"].as_str().expect("the desc")),
                    media_width: input["width"].as_i64().expect("the width") as i32,
                    media_height: input["height"].as_i64().expect("the height") as i32,
                    media_loop: input["loop"].as_u64().expect("the loop") != 0,
                };
                let packet = ferroan_scene::parcel_media::parcel_media_update(&args);
                let recorded = &case["decoded"];
                assert_eq!(
                    packet.data_block.media_url,
                    hex_bytes(recorded["mediaURL"].as_str().expect("the recorded url")),
                    "{id}: the MediaURL the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block.media_id,
                    Uuid::parse_str(recorded["mediaID"].as_str().expect("the recorded id"))
                        .unwrap_or_else(|error| panic!("{id}: the recorded id parses: {error}")),
                    "{id}: the MediaID the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block.media_auto_scale,
                    recorded["mediaAutoScale"]
                        .as_u64()
                        .expect("the recorded scale") as u8,
                    "{id}: the MediaAutoScale the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block_extended.media_type,
                    hex_bytes(recorded["mediaType"].as_str().expect("the recorded type")),
                    "{id}: the MediaType the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block_extended.media_desc,
                    hex_bytes(recorded["mediaDesc"].as_str().expect("the recorded desc")),
                    "{id}: the MediaDesc the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block_extended.media_width,
                    recorded["mediaWidth"].as_i64().expect("the recorded width") as i32,
                    "{id}: the MediaWidth the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block_extended.media_height,
                    recorded["mediaHeight"]
                        .as_i64()
                        .expect("the recorded height") as i32,
                    "{id}: the MediaHeight the pin's decoder read"
                );
                assert_eq!(
                    packet.data_block_extended.media_loop,
                    recorded["mediaLoop"].as_u64().expect("the recorded loop") as u8,
                    "{id}: the MediaLoop the pin's decoder read"
                );
                wire(&packet, sequence, &[])
            }
            "command" => {
                commands += 1;
                let input = &case["input"];
                let packet = ferroan_scene::parcel_media::parcel_media_command(
                    input["flags"].as_u64().expect("the flags") as u32,
                    input["command"].as_u64().expect("the command") as u32,
                    input["time"].as_f64().expect("the time") as f32,
                );
                let recorded = &case["decoded"];
                // The recording carries the pin's own enum member name beside
                // its value — `Program.cs` 419-420 write `command` as the
                // compiled `ParcelMediaCommandEnum` cast to `int` and
                // `commandName` as `spec.Command.ToString()` — so the
                // constant is tied to the pin's value here, and a
                // mis-transcribed constant (`SIZE` carrying `TYPE`'s 10)
                // reddens the named cases below instead of waiting for Q491
                // to send the wrong command.
                let name = input["commandName"].as_str().expect("the command name");
                let constant = match name {
                    "Stop" => ferroan_scene::parcel_media::command::STOP,
                    "Pause" => ferroan_scene::parcel_media::command::PAUSE,
                    "Play" => ferroan_scene::parcel_media::command::PLAY,
                    "Loop" => ferroan_scene::parcel_media::command::LOOP,
                    "Texture" => ferroan_scene::parcel_media::command::TEXTURE,
                    "Url" => ferroan_scene::parcel_media::command::URL,
                    "Time" => ferroan_scene::parcel_media::command::TIME,
                    "Agent" => ferroan_scene::parcel_media::command::AGENT,
                    "Unload" => ferroan_scene::parcel_media::command::UNLOAD,
                    "AutoAlign" => ferroan_scene::parcel_media::command::AUTO_ALIGN,
                    "Type" => ferroan_scene::parcel_media::command::TYPE,
                    "Size" => ferroan_scene::parcel_media::command::SIZE,
                    "Desc" => ferroan_scene::parcel_media::command::DESC,
                    other => panic!("unknown command name: {other}"),
                };
                assert_eq!(
                    constant,
                    input["command"].as_u64().expect("the command") as u32,
                    "{id}: command::{name} is not the value the recording carries"
                );
                assert_eq!(
                    constant,
                    recorded["command"].as_u64().expect("the recorded command") as u32,
                    "{id}: the pin's decoder read {name} back as the constant's value"
                );
                assert_eq!(
                    packet.command_block.flags,
                    recorded["flags"].as_u64().expect("the recorded flags") as u32,
                    "{id}: the Flags the pin's decoder read"
                );
                assert_eq!(
                    packet.command_block.command,
                    recorded["command"].as_u64().expect("the recorded command") as u32,
                    "{id}: the Command the pin's decoder read"
                );
                assert_eq!(
                    packet.command_block.time,
                    recorded["time"].as_f64().expect("the recorded time") as f32,
                    "{id}: the Time the pin's decoder read"
                );
                wire(&packet, sequence, &[])
            }
            other => panic!("unknown kind: {other}"),
        };
        // The fixture records upper-case hex, the way the pin's
        // `Convert.ToHexString` writes it.
        let hex: String = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
        assert_eq!(hex, want, "{id}: the datagram is the pinned sender's");
        // The header the pin's own decoder read back: RELIABLE, the recorded
        // sequence and no extra header — `packet::HEADER_SIZE`'s six bytes —
        // then the message id.
        assert_eq!(&hex[0..2], "40", "{id}: the flag byte");
        assert_eq!(
            &hex[2..10],
            format!("{sequence:08x}").to_uppercase(),
            "{id}: the sequence"
        );
        assert_eq!(&hex[10..12], "00", "{id}: no extra header");
        let number = if kind == "update" { "01A4" } else { "01A3" };
        assert_eq!(
            &hex[12..20],
            format!("FFFF{number}"),
            "{id}: the message id, 420 or 419"
        );
    }
    assert_eq!(
        (updates, commands),
        (9, 16),
        "the nine update and sixteen command cases"
    );
}

/// The recorded input text: upper-case hex of its UTF-8 bytes, as the oracle
/// writes it. A NUL survives the round trip, which is what the `nul-in-text`
/// case needs.
fn hex_text(hex: &str) -> String {
    String::from_utf8(hex_bytes(hex))
        .unwrap_or_else(|error| panic!("the recorded text is UTF-8: {error}"))
}

/// Q661's two circuit arms carry the packets the way the pin's `OutPacket` on
/// the `Task` category writes them: the feed's `AvatarPacket::ParcelMediaUpdate`
/// and `AvatarPacket::ParcelMediaCommandMessage` are taken by
/// `take_avatar_packets` — the `else` branch of the throttle split, the land
/// route belonging to `ParcelDwellReply` alone — and `drain_task` →
/// `send_payload` frames each datagram as the pinned sender recorded it in
/// `fixtures/parcel-media`: flag `0x40`, no extra header, the message id 420 or
/// 419 and the payload the pin's own decoder read. Only the sequence is
/// replaced: the recording frames every case with the harness client's
/// sequence 1, while the circuit stamps its own monotonic counter, as the
/// pin's `CurrentSequence` stamps each datagram it writes.
///
/// This is the circuit-side counterpart of
/// `the_parcel_media_packets_match_the_pinned_sender`, which frames the raw
/// message through the test helper's own `wire` — reliable and plain hardcoded
/// — so it proves neither the arms' `encode_payload` choice nor the outbox's
/// routing. Mutating either arm reddens this: zero coding or dropping the
/// reliable flag moves the flag byte or the body off the capture, and routing
/// either packet to the land bucket empties `pending_task` before a datagram
/// leaves. (Neither message carries an `AgentData` or a session field as
/// `RegionInfo` and `EstateOwnerMessage` do, so there is no session here for a
/// mutation to stamp; a field added later and stamped would move the payload
/// off the capture like any other change.)
#[tokio::test]
async fn the_parcel_media_packets_leave_on_the_task_outbox_as_the_pinned_sender_frames_them() {
    let expect = identity(Uuid::from_u128(1));
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/parcel-media/observations.json"),
    )
    .expect("the fixture reads");
    let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
    assert_eq!(
        fixture["revision"].as_str().expect("the pin"),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the fixture records the row's pin"
    );
    let cases = fixture["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 25, "the recorded cases");

    // Every recorded packet, built from its recorded input the way the frame
    // builds it, pushed into the feed in the recording's order.
    let source = Arc::new(BlockFeed::default());
    for case in cases {
        let id = case["id"].as_str().expect("the case name");
        let input = &case["input"];
        let packet = match case["kind"].as_str().expect("the kind") {
            "update" => {
                let args = ferroan_scene::parcel_media::ParcelMediaUpdateArgs {
                    media_url: hex_text(input["url"].as_str().expect("the url")),
                    media_id: Uuid::parse_str(input["texture"].as_str().expect("the texture"))
                        .unwrap_or_else(|error| panic!("{id}: the texture parses: {error}")),
                    media_auto_scale: input["autoScale"].as_u64().expect("the autoscale") as u8,
                    media_type: hex_text(input["type"].as_str().expect("the type")),
                    media_desc: hex_text(input["desc"].as_str().expect("the desc")),
                    media_width: input["width"].as_i64().expect("the width") as i32,
                    media_height: input["height"].as_i64().expect("the height") as i32,
                    media_loop: input["loop"].as_u64().expect("the loop") != 0,
                };
                crate::AvatarPacket::ParcelMediaUpdate(Box::new(
                    ferroan_scene::parcel_media::parcel_media_update(&args),
                ))
            }
            "command" => crate::AvatarPacket::ParcelMediaCommandMessage(Box::new(
                ferroan_scene::parcel_media::parcel_media_command(
                    input["flags"].as_u64().expect("the flags") as u32,
                    input["command"].as_u64().expect("the command") as u32,
                    input["time"].as_f64().expect("the time") as f32,
                ),
            )),
            other => panic!("unknown kind: {other}"),
        };
        source.packets.lock().unwrap().push(packet);
    }

    let shared: Arc<dyn crate::EntityUpdates> = source.clone();
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: shared,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    complete(&mut state, &io, &expect, 1).await;
    release_throttled(&mut state, &io).await;

    // The take `maintain` runs, called here to observe the split before any
    // bucket drains: both packets queue on the task outbox, the category the
    // pin writes them to (`LLClientView.cs` 13078 and 13096), and neither
    // takes the land route `ParcelDwellReply` alone has.
    state.take_avatar_packets().unwrap();
    assert_eq!(
        state.pending_task.len(),
        25,
        "both arms queue on the task outbox"
    );
    assert!(
        state.pending_land.is_empty(),
        "no parcel media packet routes to the land bucket"
    );

    // The task bucket drips them out; 25 datagrams over the 185-byte burst
    // take a dozen or so ticks of the helper's 200 ms steps.
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let parcel: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| {
            parse_packet(bytes).is_ok_and(|packet| {
                packet.id == ferroan_protocol::msgs::ParcelMediaUpdate::ID
                    || packet.id == ferroan_protocol::msgs::ParcelMediaCommandMessage::ID
            })
        })
        .collect();
    assert_eq!(
        parcel.len(),
        25,
        "one datagram per pushed packet, and no other sender wrote either id"
    );
    let mut last_sequence: u32 = 0;
    for (case, bytes) in cases.iter().zip(parcel.into_iter()) {
        let id = case["id"].as_str().expect("the case name");
        let packet = parse_packet(bytes).expect("the datagram parses");
        assert!(
            packet.reliable(),
            "{id}: the circuit sent it reliable, as the pin's packet class sets"
        );
        assert_eq!(
            packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
            0,
            "{id}: plain, as the template's `Unencoded` marking says"
        );
        assert_eq!(
            packet.id,
            if case["kind"].as_str().expect("the kind") == "update" {
                ferroan_protocol::msgs::ParcelMediaUpdate::ID
            } else {
                ferroan_protocol::msgs::ParcelMediaCommandMessage::ID
            },
            "{id}: the message id the arm encoded"
        );
        assert!(
            packet.sequence > last_sequence,
            "{id}: the circuit's own sequence, in send order"
        );
        last_sequence = packet.sequence;
        // The whole datagram is the pinned sender's, with the circuit's own
        // sequence in the recording's place: the oracle framed every case with
        // the harness client's sequence 1.
        let mut want = hex_bytes(case["datagram"].as_str().expect("the datagram"));
        want[1..5].copy_from_slice(&bytes[1..5]);
        assert_eq!(
            bytes.as_slice(),
            want.as_slice(),
            "{id}: the datagram is the pinned sender's"
        );
    }
}

/// Q651's reply is the one avatar packet whose size depends on stored state:
/// a bucket past `udp.datagram` refuses with the readout and the circuit
/// stays up while a bucket that still fits leaves as the framed 216. The
/// boundary is the raw payload plus the header: 169 blocks give 4095 bytes
/// and 170 give 4119.
///
/// The pin does not drop an oversized reply, and the drop this test pins is
/// not its behavior. `ParcelAccessListReplyPacket` sets `HasVariableBlocks`
/// (libopenmetaverse `_Packets_.cs` 38612), so `LLUDPServer.SendPacket`
/// splits one whose length plus 20 passes the 1400 MTU
/// (`LLUDPServer.cs` 691-692, 694) into segments bounded by `Packet.MTU`
/// 1200 (`_Packets_.cs` 693, 38687): probed off the pinned assembly, the
/// 169-block reply below is cut into four segments of raw length 1191, 1191,
/// 1191 and 639, and the first split falls at 56 blocks. This crate does not
/// split messages (`docs/PROTOCOL.md`), the divergence the cached texture
/// reply carries too, and `docs/found/Q651.md` records it.
#[tokio::test]
async fn an_oversized_access_list_reply_does_not_close_the_circuit() {
    let expect = identity(Uuid::from_u128(1));
    let reply = |count: usize| {
        let mut message = ferroan_protocol::msgs::ParcelAccessListReply::default();
        message.data.agent_id = expect.agent_id;
        message.data.flags = 1;
        message.data.local_id = 7;
        for index in 0..count {
            message
                .list
                .push(ferroan_protocol::msgs::parcel_access_list_reply::List {
                    id: Uuid::from_u128(index as u128),
                    time: 0,
                    flags: 1,
                });
        }
        message
    };
    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::AccessListReply(reply(170)));
    // The feed's own slot is the trait object; the concrete `source` stays
    // reachable for the second push, and both name one allocation.
    let shared: Arc<dyn crate::entity_feed::EntityUpdates> = source.clone();
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: shared,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();

    // The oversized reply refuses and the circuit stays up: `maintain`
    // answers Ok, the readout counts, and nothing queues or leaves.
    let before = limit_hits(UDP_DATAGRAM, "refuse");
    state.maintain(&io).await.unwrap();
    assert!(
        limit_hits(UDP_DATAGRAM, "refuse") > before,
        "the oversized reply reported udp.datagram"
    );
    assert!(state.pending_task.is_empty(), "nothing queued");
    assert!(io.sent.lock().unwrap().is_empty(), "nothing sent");

    // The bucket that still fits leaves as one 216 datagram with all 169
    // blocks, the stored order kept to the last.
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::AccessListReply(reply(169)));
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap();
    let replies: Vec<Vec<u8>> = sent
        .iter()
        .filter(|bytes| {
            parse_packet(bytes).is_ok_and(|packet| packet.id == ferroan_protocol::MsgId::Low(216))
        })
        .cloned()
        .collect();
    assert_eq!(replies.len(), 1, "exactly one 216 datagram left");
    let packet = parse_packet(&replies[0]).unwrap();
    let message = packet
        .decode::<ferroan_protocol::msgs::ParcelAccessListReply>()
        .unwrap();
    assert_eq!(message.data.agent_id, expect.agent_id);
    assert_eq!(message.data.local_id, 7);
    assert_eq!(message.list.len(), 169, "all the blocks that fit");
    assert_eq!(message.list[168].id, Uuid::from_u128(168));
    assert_eq!(message.list[168].flags, 1);
}

/// The scene's reply budget is the encoder's own boundary, measured in both
/// directions. `ferroan-scene`'s `answer_access_list` refuses a bucket past
/// `MAX_REPLY_ENTRIES` before it copies the rows, so that constant has to be
/// the number `encode_payload` answers with; this pins it against the encoder,
/// so a change to `MAX_DATAGRAM`, the header size or the template's block
/// widths turns this red instead of leaving the guard and the encoder to
/// disagree in silence. The pin sends this packet whole to 55 blocks and splits
/// it from 56 up (`LLUDPServer.cs` 691-701); this crate does not split
/// (`docs/PROTOCOL.md`, `docs/found/Q651.md`).
#[test]
fn the_access_list_reply_budget_constant_is_the_encoder_s_own() {
    let reply = |count: usize| {
        let mut message = ferroan_protocol::msgs::ParcelAccessListReply::default();
        message.data.agent_id = Uuid::from_u128(1);
        message.data.flags = 1;
        message.data.local_id = 7;
        for index in 0..count {
            message
                .list
                .push(ferroan_protocol::msgs::parcel_access_list_reply::List {
                    id: Uuid::from_u128(index as u128),
                    time: 0,
                    flags: 1,
                });
        }
        message
    };
    let budget = ferroan_scene::parcels::access::MAX_REPLY_ENTRIES;
    let fits = encode_payload(&reply(budget)).expect("a bucket of exactly the budget leaves");
    assert!(
        matches!(
            encode_payload(&reply(budget + 1)),
            Err(CircuitError::TooLarge)
        ),
        "one block past the budget refuses"
    );
    // The exact counts and not only two inequalities: the encoder charges the
    // payload it wrote plus the header, and the guard's number has to be that
    // number. A `Low` id is four bytes (`FF FF` and a big-endian `u16`),
    // `Data` is 28 and the variable list's count is one, so a bucket is
    // 33 + 24n raw bytes and the datagram 39 + 24n. Two inequalities cannot
    // see a two-byte gap in either direction, and the bound round's first
    // constant did carry one.
    assert_eq!(
        fits.bytes.len(),
        33 + 24 * budget,
        "the payload the encoder wrote for the bucket that fits"
    );
    assert_eq!(
        ferroan_scene::parcels::access::reply_datagram_bytes(budget),
        fits.bytes.len() + ferroan_protocol::packet::HEADER_SIZE,
        "the reported count is the encoder's own charge"
    );
    assert_eq!(
        ferroan_scene::parcels::access::reply_datagram_bytes(budget),
        4095,
        "169 blocks, the budget, are 4095 bytes"
    );
    assert_eq!(
        ferroan_scene::parcels::access::reply_datagram_bytes(budget + 1),
        4119,
        "one block past the budget is 4119, one block more"
    );
    // The bytes the guard reports for the same bucket are the bytes the
    // encoder's own check computes: header, the reply's fixed bytes and one
    // block per row.
    assert!(
        ferroan_scene::parcels::access::reply_datagram_bytes(budget)
            <= ferroan_protocol::packet::MAX_DATAGRAM,
        "the reported byte count fits the datagram"
    );
    assert!(
        ferroan_scene::parcels::access::reply_datagram_bytes(budget + 1)
            > ferroan_protocol::packet::MAX_DATAGRAM,
        "one block past it does not"
    );
}

/// The ModifyLand packet posts one terrain post carrying its blocks in wire
/// order (Q624): `HandlerModifyLand` (`LLClientView.cs` 9283-9307) returns on
/// an empty `ParcelData` list, and each block's brush size is the extended
/// list's when it reaches that block, else the old viewer's fallback
/// `1 << min(index, 2)` (9296-9300). A mismatched session drops the packet at
/// the generic id check before the arm runs.
#[tokio::test]
async fn the_modify_land_packet_posts_its_blocks_in_wire_order() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // Two blocks: the first takes the extended brush size, the second the
    // fallback for index 2.
    let mut message = ferroan_protocol::msgs::ModifyLand::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.modify_block.action = 1;
    message.modify_block.brush_size = 2;
    message.modify_block.seconds = 0.5;
    message.modify_block.height = 4.0;
    message
        .parcel_data
        .push(ferroan_protocol::msgs::modify_land::ParcelData {
            local_id: 1,
            west: 16.0,
            south: 16.0,
            east: 16.0,
            north: 16.0,
        });
    message
        .parcel_data
        .push(ferroan_protocol::msgs::modify_land::ParcelData {
            local_id: 2,
            west: 8.0,
            south: 8.0,
            east: 8.0,
            north: 8.0,
        });
    message
        .modify_block_extended
        .push(ferroan_protocol::msgs::modify_land::ModifyBlockExtended { brush_size: 8.0 });
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ModifyTerrain(blocks) => {
                assert_eq!(blocks.len(), 2, "one post carries the packet's blocks");
                assert_eq!(blocks[0].action, 1);
                assert_eq!(blocks[0].height, 4.0);
                assert_eq!(blocks[0].strength, 0.5, "seconds rides as strength");
                assert_eq!(
                    blocks[0].brush_size, 8.0,
                    "the extended list reaches block 0"
                );
                assert_eq!(blocks[0].north, 16.0);
                assert_eq!(blocks[0].west, 16.0);
                assert_eq!(blocks[0].south, 16.0);
                assert_eq!(blocks[0].east, 16.0);
                // The block's own `LocalID` (LLClientView.cs 9305), which the
                // flood's two arms turn on: block 0 names the parcel its
                // `ParcelData` carries, and a decode that dropped the field
                // would leave both blocks at the default and every frame test
                // below would then be reading the `-1` arm by accident.
                assert_eq!(blocks[0].parcel_local_id, 1);
                assert_eq!(blocks[1].brush_size, 4.0, "block 1 takes 1 << min(2, 2)");
                assert_eq!(blocks[1].north, 8.0);
                assert_eq!(blocks[1].west, 8.0);
                assert_eq!(blocks[1].south, 8.0);
                assert_eq!(blocks[1].east, 8.0);
                assert_eq!(blocks[1].parcel_local_id, 2, "each block carries its own");
            }
            other => panic!("expected a terrain post, got {other:?}"),
        }
    }

    // The empty parcel shape: the handler returns at 9290-9291 and posts
    // nothing, whatever the block and the extended list carry.
    let mut empty = ferroan_protocol::msgs::ModifyLand::default();
    empty.agent_data.agent_id = expect.agent_id;
    empty.agent_data.session_id = expect.session_id;
    empty.modify_block.action = 1;
    empty.modify_block.brush_size = 2;
    empty
        .modify_block_extended
        .push(ferroan_protocol::msgs::modify_land::ModifyBlockExtended { brush_size: 8.0 });
    let bytes = wire(&empty, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the empty parcel posted nothing");
    }

    // The mismatch: the generic id check drops the packet before the arm, as
    // the return's does.
    let mut foreign = ferroan_protocol::msgs::ModifyLand::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(98);
    foreign
        .parcel_data
        .push(ferroan_protocol::msgs::modify_land::ParcelData {
            local_id: 1,
            west: 16.0,
            south: 16.0,
            east: 16.0,
            north: 16.0,
        });
    let bytes = wire(&foreign, 7, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the mismatch posted nothing");
}

/// The captured ModifyLand template packet (`fixtures/oracle/packet/
/// ModifyLand.bin`, the OpenMetaverse oracle at the Pin10 template) decodes
/// to the fields `HandlerModifyLand` reads (Q624): the sample's unknown
/// action and brush index, the one extended brush, one point-shaped parcel
/// block, and the framing — Low 124, reliable.
#[test]
fn the_captured_modify_land_packet_decodes() {
    use ferroan_protocol::{Msg, MsgId, PacketFlags, parse_packet};
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/oracle/packet/ModifyLand.bin"
    );
    let bytes = std::fs::read(path).unwrap();
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(packet.id, <ferroan_protocol::msgs::ModifyLand as Msg>::ID);
    assert_eq!(packet.id, MsgId::Low(124));
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "the capture is reliable"
    );
    let captured = packet
        .decode::<ferroan_protocol::msgs::ModifyLand>()
        .unwrap();
    assert_eq!(
        captured.agent_data.agent_id,
        Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap()
    );
    assert_eq!(
        captured.agent_data.session_id, captured.agent_data.agent_id,
        "the capture's sample repeats the agent id"
    );
    assert_eq!(
        captured.modify_block.action, 42,
        "the template's sample action"
    );
    assert_eq!(
        captured.modify_block.brush_size, 42,
        "the sample brush index"
    );
    assert_eq!(captured.modify_block.seconds, 1.5);
    assert_eq!(captured.modify_block.height, 1.5);
    assert_eq!(captured.parcel_data.len(), 1);
    let block = &captured.parcel_data[0];
    assert_eq!(
        block.local_id, 0x0102_0304,
        "the capture's sample local id, in the body order the capture writes"
    );
    assert_eq!(block.west, 1.5);
    assert_eq!(block.south, 1.5);
    assert_eq!(block.east, 1.5);
    assert_eq!(block.north, 1.5, "the sample is point-shaped");
    assert_eq!(captured.modify_block_extended.len(), 1);
    assert_eq!(captured.modify_block_extended[0].brush_size, 1.5);
    assert_eq!(captured.omitted_trailing_blocks, 0);
}

/// `HandleParcelBuyRequest` (LLClientView.cs 8958-8966) reads the packet's
/// `Data` and `ParcelData` blocks and passes the circuit's own agent id; the
/// five fields no input carries keep `LandBuyArgs`' initializers
/// (EventManager.cs 1117-1130), `authenticated` among them (hardcoded false
/// at 8965). A mismatched session drops at the generic check, as it does for
/// every id-carrying packet. The three packet booleans take distinct values
/// across the three packets — each one `true` exactly once — so a
/// transposition of any pair in the arm's mapping fails a phase carrying the
/// differing value.
#[tokio::test]
async fn the_parcel_buy_forwards_the_packet_fields() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut buy = ferroan_protocol::msgs::ParcelBuy::default();
    buy.agent_data.agent_id = expect.agent_id;
    buy.agent_data.session_id = expect.session_id;
    buy.data.group_id = Uuid::from_u128(0xb11ce);
    buy.data.is_group_owned = true;
    buy.data.remove_contribution = false;
    buy.data.local_id = 7;
    buy.data.final_ = false;
    buy.parcel_data.price = 500;
    buy.parcel_data.area = 768;
    let bytes = wire(&buy, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelBuy(args) => {
                assert_eq!(args.agent_id, expect.agent_id);
                assert_eq!(args.group_id, Uuid::from_u128(0xb11ce));
                assert!(args.group_owned);
                assert!(!args.remove_contribution);
                assert_eq!(args.parcel_local_id, 7);
                assert!(!args.final_);
                assert_eq!(args.parcel_price, 500);
                assert_eq!(args.parcel_area, 768);
                assert!(!args.authenticated, "the handler hardcodes false");
                assert_eq!(args.parcel_owner_id, Uuid::nil());
                assert!(!args.land_validated, "the initializers carry");
                assert!(!args.economy_validated);
                assert_eq!(args.transaction_id, 0);
                assert_eq!(args.amount_debited, 0);
            }
            other => panic!("expected a buy post, got {other:?}"),
        }
    }

    // The complement passes: across the three packets each of the three
    // booleans is `true` exactly once, so a transposition of any pair in
    // the arm's mapping lands a value some phase disagrees with.
    for (sequence, group_owned, remove_contribution, final_) in
        [(2u32, false, true, false), (3, false, false, true)]
    {
        let mut buy = ferroan_protocol::msgs::ParcelBuy::default();
        buy.agent_data.agent_id = expect.agent_id;
        buy.agent_data.session_id = expect.session_id;
        buy.data.group_id = Uuid::from_u128(0xb11ce);
        buy.data.is_group_owned = group_owned;
        buy.data.remove_contribution = remove_contribution;
        buy.data.local_id = 8;
        buy.data.final_ = final_;
        buy.parcel_data.price = 500;
        buy.parcel_data.area = 768;
        let bytes = wire(&buy, sequence, &[]);
        let packet = parse_packet(&bytes).unwrap();
        state
            .handle(&io, peer(), &expect, &packet, bytes.len())
            .await
            .unwrap();
    }
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 3);
        for (call, expected) in calls.iter().zip([
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ]) {
            match call {
                SceneCall::ParcelBuy(args) => {
                    assert_eq!(args.group_owned, expected.0);
                    assert_eq!(args.remove_contribution, expected.1);
                    assert_eq!(args.final_, expected.2);
                }
                other => panic!("expected a buy post, got {other:?}"),
            }
        }
    }

    let mut foreign = ferroan_protocol::msgs::ParcelBuy::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.parcel_data.price = 1;
    let bytes = wire(&foreign, 4, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 3, "the buy mismatch posted nothing");
}

/// The captured ParcelBuyPass template packet (`fixtures/oracle/packet/
/// ParcelBuyPass.bin`, the OpenMetaverse oracle at the Pin10 template)
/// decodes to the fields `HandleParcelBuyPass` reads (Q712): the sample
/// agent pair and the parcel block's local id, and the framing — Low 206,
/// reliable.
#[test]
fn the_captured_parcel_buy_pass_packet_decodes() {
    use ferroan_protocol::{Msg, MsgId, PacketFlags, parse_packet};
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/oracle/packet/ParcelBuyPass.bin"
    );
    let bytes = std::fs::read(path).unwrap();
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(
        packet.id,
        <ferroan_protocol::msgs::ParcelBuyPass as Msg>::ID
    );
    assert_eq!(packet.id, MsgId::Low(206));
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "the capture is reliable"
    );
    let captured = packet
        .decode::<ferroan_protocol::msgs::ParcelBuyPass>()
        .unwrap();
    assert_eq!(
        captured.agent_data.agent_id,
        Uuid::parse_str("00112233-4455-6677-8899-aabbccddeeff").unwrap()
    );
    assert_eq!(
        captured.agent_data.session_id, captured.agent_data.agent_id,
        "the capture's sample repeats the agent id"
    );
    assert_eq!(
        captured.parcel_data.local_id, 0x0102_0304,
        "the capture's sample local id, in the body order the capture writes"
    );
}

/// `HandleParcelBuyPass` (LLClientView.cs 8946-8956) invokes
/// `ClientParcelBuyPass` with `c.m_agentId` — the circuit's own agent — as
/// the buyer, and the local id rides from the packet's `ParcelData`. The
/// generic id check carries the packet's agent and session, so the two
/// agent ids are the same id at the arm; what the test pins is what posts:
/// the circuit's agent beside the call, and the packet's local id in it. A
/// mismatched session drops at the generic check, as it does for every
/// id-carrying packet.
#[tokio::test]
async fn the_parcel_buy_pass_posts_the_circuits_own_agent() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut request = ferroan_protocol::msgs::ParcelBuyPass::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.parcel_data.local_id = 7;
    let bytes = wire(&request, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        let (agent, call) = &calls[0];
        assert_eq!(*agent, expect.agent_id, "the circuit's own agent");
        match call {
            SceneCall::ParcelBuyPass { local_id } => {
                assert_eq!(*local_id, 7, "the packet's local id");
            }
            other => panic!("expected a buy-pass post, got {other:?}"),
        }
    }

    let mut foreign = ferroan_protocol::msgs::ParcelBuyPass::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.parcel_data.local_id = 8;
    let bytes = wire(&foreign, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the mismatch posted nothing");
}

/// `HandleSetStartLocationRequest` (LLClientView.cs 9570-9594) invokes
/// `OnSetStartLocationRequest` with the circuit's own client, the packet's
/// `LocationPos` and `LocationLookAt`, and its `LocationID` as the event's
/// `flags`. Ferroan posts the pair raw: the pin's `255.5` sentinel
/// substitution at 9577-9590 reads the avatar's own position, which only the
/// frame holds, so the frame substitutes at the pose it froze
/// (`ferroan-scene`'s `substitute_start_location`). What this test pins is
/// therefore what the circuit posts — the raw pair beside the circuit's agent
/// — and that a sentinel axis reaches the frame untouched for it to answer.
/// A mismatched session drops at the generic id check, as it does for every
/// id-carrying packet.
#[tokio::test]
async fn the_set_home_request_posts_the_pair_the_packet_carried() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut request = ferroan_protocol::msgs::SetStartLocationRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.start_location_data.sim_name = b"home region".to_vec();
    request.start_location_data.location_id = 9;
    request.start_location_data.location_pos.x = 32.0;
    request.start_location_data.location_pos.y = 40.0;
    request.start_location_data.location_pos.z = 22.0;
    request.start_location_data.location_look_at.x = 64.0;
    request.start_location_data.location_look_at.y = 72.0;
    request.start_location_data.location_look_at.z = 1.57;
    let bytes = wire(&request, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        let (agent, call) = &calls[0];
        assert_eq!(*agent, expect.agent_id, "the circuit's own agent");
        match call {
            SceneCall::SetHome { position, look_at } => {
                assert_eq!(*position, [32.0, 40.0, 22.0], "LocationPos rides raw");
                assert_eq!(
                    *look_at,
                    [64.0, 72.0, 1.57],
                    "LocationLookAt rides raw, and LocationID is not posted: the pin's handler never reads its `flags`"
                );
            }
            other => panic!("expected a set-home post, got {other:?}"),
        }
    }

    // The Linden client limitation: a sentinel axis is the viewer saying
    // "where I stand", and the circuit must not read it as a coordinate.
    let mut sentinel = ferroan_protocol::msgs::SetStartLocationRequest::default();
    sentinel.agent_data.agent_id = expect.agent_id;
    sentinel.agent_data.session_id = expect.session_id;
    sentinel.start_location_data.location_pos.x = 255.5;
    sentinel.start_location_data.location_pos.y = 255.5;
    let bytes = wire(&sentinel, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 2, "the sentinel posted a second call");
        match &calls[1].1 {
            SceneCall::SetHome { position, .. } => {
                assert_eq!(
                    *position,
                    [255.5, 255.5, 0.0],
                    "the sentinel reaches the frame for it to substitute"
                );
            }
            other => panic!("expected a set-home post, got {other:?}"),
        }
    }

    let mut foreign = ferroan_protocol::msgs::SetStartLocationRequest::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    let bytes = wire(&foreign, 3, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "the mismatch posted nothing");
}

fn animation_blocks(expect: &CircuitExpect, sequence: u32, blocks: &[(u128, bool)]) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::AgentAnimation::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    for &(id, start) in blocks {
        message
            .animation_list
            .push(ferroan_protocol::msgs::agent_animation::AnimationList {
                anim_id: Uuid::from_u128(id),
                start_anim: start,
            });
    }
    wire(&message, sequence, &[])
}

fn posted_animations(seen: &[SceneCall]) -> Vec<(u128, bool)> {
    let mut posted = Vec::new();
    for call in seen {
        match call {
            SceneCall::AgentAnimation(changes) => {
                posted.extend(changes.iter().map(|(id, start)| (id.as_u128(), *start)));
            }
            other => panic!("expected an animation post, got {other:?}"),
        }
    }
    posted
}

/// `ParcelSelectObjects` (Q705) posts the parcel's local id, the request type
/// and the returned owner list as `SceneCall::ParcelSelectObjects`, the owner
/// list in packet order, as `HandleParcelSelectObjects` (LLClientView.cs
/// 10935-10949) reads them.
#[tokio::test]
async fn the_parcel_select_objects_packet_posts_its_ids_and_type() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut select = ferroan_protocol::msgs::ParcelSelectObjects::default();
    select.agent_data.agent_id = expect.agent_id;
    select.agent_data.session_id = expect.session_id;
    select.parcel_data.local_id = 7;
    select.parcel_data.return_type = 16;
    select
        .return_i_ds
        .push(ferroan_protocol::msgs::parcel_select_objects::ReturnIDs {
            return_id: Uuid::from_u128(0xa11ce),
        });
    select
        .return_i_ds
        .push(ferroan_protocol::msgs::parcel_select_objects::ReturnIDs {
            return_id: Uuid::from_u128(0xb11ce),
        });
    let bytes = wire(&select, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        SceneCall::ParcelSelectObjects {
            local_id,
            request_type,
            return_ids,
        } => {
            assert_eq!(*local_id, 7);
            assert_eq!(*request_type, 16);
            assert_eq!(
                return_ids,
                &vec![Uuid::from_u128(0xa11ce), Uuid::from_u128(0xb11ce)],
                "the owner list travels in packet order"
            );
        }
        other => panic!("expected a select post, got {other:?}"),
    }
}

/// A full `region.scene-inbound` keeps every start and stop, oldest first,
/// and a later maintenance pass posts them in that order. One free slot
/// takes only the oldest.
#[tokio::test]
async fn a_full_inbound_queue_keeps_a_start_and_a_stop_in_order() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let room = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (slots, store) = (Arc::clone(&room), Arc::clone(&seen));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if slots.load(Ordering::Relaxed) == 0 {
            return Err(SceneRefused).into();
        }
        slots.fetch_sub(1, Ordering::Relaxed);
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let packets = [
        (4, &[(7u128, true)][..]),
        (5, &[(7, false)][..]),
        (6, &[(8, true)][..]),
    ];
    for (sequence, blocks) in packets {
        let bytes = animation_blocks(&expect, sequence, blocks);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(state.pending_animations.len(), 3);
    state.maintain(&io).await.unwrap();
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(state.pending_animations.len(), 3);
    room.store(1, Ordering::Relaxed);
    state.maintain(&io).await.unwrap();
    assert_eq!(posted_animations(&seen.lock().unwrap()), vec![(7, true)]);
    assert_eq!(state.pending_animations.len(), 2);
    room.store(2, Ordering::Relaxed);
    state.maintain(&io).await.unwrap();
    assert_eq!(
        posted_animations(&seen.lock().unwrap()),
        vec![(7, true), (7, false), (8, true)]
    );
    assert!(state.pending_animations.is_empty());
}

/// The 65th refused post reports `region.inbound-retry` and is dropped.
/// The first 64 stay in order and are posted once the frame takes them.
#[tokio::test]
async fn a_full_inbound_retry_queue_reports_and_keeps_the_first_posts() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let closed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (refuse, store) = (Arc::clone(&closed), Arc::clone(&seen));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if refuse.load(Ordering::Relaxed) {
            return Err(SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let before = limit_hits(REGION_INBOUND_RETRY, "refuse");
    let io = FakeIo::default();
    for n in 1..=INBOUND_RETRY_CAP as u32 + 1 {
        // This test owns the process-wide refusal counter for this limit.
        if n == INBOUND_RETRY_CAP as u32 + 1 {
            assert_eq!(state.pending_animations.len(), INBOUND_RETRY_CAP);
            assert_eq!(limit_hits(REGION_INBOUND_RETRY, "refuse"), before);
        }
        let bytes = animation_blocks(&expect, 3 + n, &[(u128::from(n), true)]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    assert_eq!(state.pending_animations.len(), INBOUND_RETRY_CAP);
    assert_eq!(limit_hits(REGION_INBOUND_RETRY, "refuse"), before + 1);
    let queued: Vec<u128> = state
        .pending_animations
        .iter()
        .map(|(_, changes)| changes[0].0.as_u128())
        .collect();
    assert_eq!(queued, (1..=INBOUND_RETRY_CAP as u128).collect::<Vec<_>>());
    closed.store(false, Ordering::Relaxed);
    state.maintain(&io).await.unwrap();
    assert!(state.pending_animations.is_empty());
    assert_eq!(limit_hits(REGION_INBOUND_RETRY, "refuse"), before + 1);
    assert_eq!(
        posted_animations(&seen.lock().unwrap()),
        (1..=INBOUND_RETRY_CAP as u128)
            .map(|id| (id, true))
            .collect::<Vec<_>>()
    );
}

/// `HandleRequestMultipleObjects` forwards each `ID` and ignores
/// `CacheMissType`. Deleting the forward leaves this scene call empty.
#[tokio::test]
async fn a_request_multiple_objects_forwards_the_ids() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let mut message = ferroan_protocol::msgs::RequestMultipleObjects::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.object_data = vec![
        ferroan_protocol::msgs::request_multiple_objects::ObjectData {
            cache_miss_type: 1,
            id: 9,
        },
        ferroan_protocol::msgs::request_multiple_objects::ObjectData {
            cache_miss_type: 0,
            id: 4,
        },
    ];
    let bytes = wire(&message, 4, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::Objects(ids)] => assert_eq!(ids.as_slice(), &[9, 4]),
        other => panic!("expected the object request, got {other:?}"),
    }
}

#[tokio::test]
async fn object_add_checks_the_session_and_a_rename_does_not() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut add = ferroan_protocol::msgs::ObjectAdd::default();
    add.agent_data.agent_id = expect.agent_id;
    add.agent_data.session_id = Uuid::nil();
    let bytes = wire(&add, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );

    add.agent_data.session_id = expect.session_id;
    let bytes = wire(&add, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // ObjectNamePacket.NeedValidateIDs is true. LLUDPServer drops a mismatch
    // before HandleObjectName, which itself does not read AgentData.
    let mut name = ferroan_protocol::msgs::ObjectName::default();
    name.agent_data.agent_id = Uuid::nil();
    name.agent_data.session_id = Uuid::nil();
    name.object_data
        .push(ferroan_protocol::msgs::object_name::ObjectData {
            local_id: 4,
            name: b"Box".to_vec(),
        });
    let bytes = wire(&name, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len(),
        1
    );

    name.agent_data.agent_id = expect.agent_id;
    name.agent_data.session_id = expect.session_id;
    let bytes = wire(&name, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(matches!(seen[0], SceneCall::ObjectAdd(_)));
    assert!(matches!(seen[1], SceneCall::ObjectName(_)));
}

/// The 260 `setregioninfo` packet posts the nine converted arguments. A
/// packet whose AgentData does not name this circuit is dropped before the
/// handler (the pin's `NeedValidateIDs` check, `LLUDPServer.cs`
/// 1327–1331), and another method name posts nothing:
/// `HandleEstateOwnerMessage` (`LLClientView.cs` 11017–11042) switches on
/// the decoded method name and only `setregioninfo` fires the event.
#[tokio::test]
async fn estate_owner_message_set_region_info_posts_converted_arguments() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"setregioninfo".to_vec();
    for parameter in ["1", "yes", "0", "Y", "100", "1.5", "20", "true", "t"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing, ids and all. `getinfo` was this row's
    // second example until Q715 gave it a case of its own
    // (`LLClientView.cs` 11024-11029); `estate_info_request_posts_the_invoice`
    // below covers it, and a name the pin's switch has no case for is what
    // "posts nothing" means now.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"nosuchmethod".to_vec();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Fewer than nine blocks post nothing: the pin throws
    // `IndexOutOfRangeException` and the job queue drops it.
    message.method_data.method = b"setregioninfo".to_vec();
    message.param_list.pop();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The ninth block goes back and the packet posts.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"t".to_vec(),
        });
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1);
    let SceneCall::SetRegionInfo(write) = &seen[0] else {
        panic!("not a SetRegionInfo post");
    };
    assert!(write.block_terraform);
    assert!(write.no_fly);
    assert!(!write.allow_damage);
    // "Y" converts true and the `!` at 11034 flips it; the handler flips
    // it back into `AllowLandResell`.
    assert!(!write.block_land_resell);
    assert_eq!(write.max_agents, 100);
    assert_eq!(write.object_bonus_factor, 1.5);
    assert_eq!(write.mature_level, 20);
    assert!(write.restrict_push_object);
    assert!(write.allow_parcel_changes);
}

/// The 260 `refreshmapvisibility` packet (Q740) posts the parameterless
/// call: `HandleEstateOwnerMessage`'s case (LLClientView.cs 11290–11316)
/// reads no field of the packet beyond the method name, so the packet
/// carries no parameter blocks at all. A packet whose AgentData does not
/// name this circuit is dropped before the handler, and another method
/// name posts nothing — the switch's `default` (11329–11341) logs the
/// unknown method and answers nothing.
#[tokio::test]
async fn estate_owner_message_refresh_map_visibility_posts_the_call() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"refreshmapvisibility".to_vec();
    // The case reads no parameter block: none travel with the packet.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    // A mismatched AgentData never reaches the handler.
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The matching packet posts the call, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // One trailing NUL drops with the name (Utils.BytesToString); two do
    // not, and the doubled name posts nothing.
    message.method_data.method = b"refreshmapvisibility\0".to_vec();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.method_data.method = b"refreshmapvisibility\0\0".to_vec();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name the switch does not act on posts nothing. `getinfo`
    // is not one any more: Q715 gave it the pin's case (11024-11029), so it
    // posts `EstateInfoRequest`, which `estate_info_request_posts_the_invoice`
    // below carries on its own.
    message.method_data.method = b"unknownmethod".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        seen.len(),
        2,
        "the matching and the NUL-dropped packets post"
    );
    assert!(matches!(seen[0], SceneCall::RefreshMapVisibility));
    assert!(matches!(seen[1], SceneCall::RefreshMapVisibility));
}

/// The 260 `terrain`/`bake` packet (Q739) posts the parameterless bake call:
/// the case (`LLClientView.cs` 11235-11262) reads the method name and the
/// first parameter block only, and the handler carries no parameter of the
/// packet onward (`InterfaceBakeTerrain(null)`, TerrainModule.cs 1553). The
/// gate at 11236 is the region's, so this posts for any client whose
/// AgentData matches. The method's other parameter words post nothing for
/// this call: `download filename` is Q737's and the test below carries its
/// own post, `upload filename` is Q738's and carries one in its own test
/// below, and a lone `download filename` posts nothing for either until its
/// second block arrives. Neither does a doubled NUL in the name or the parameter, a packet
/// with no block, or another method name carrying the same word.
#[tokio::test]
async fn estate_owner_message_terrain_bake_posts_the_call() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"terrain".to_vec();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"bake".to_vec(),
        });
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The matching packet posts the call.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // One trailing NUL drops with the name (Utils.BytesToString); the
    // parameter's own NULs follow the same rule, and two of them leave a
    // word the pin's comparison does not match.
    message.method_data.method = b"terrain\0".to_vec();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.method_data.method = b"terrain".to_vec();
    message.param_list[0].parameter = b"bake\0\0".to_vec();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The `terrain` case's other parameter words post nothing for the bake
    // call: `download filename` needs the second block 11248 reads and this
    // message does not carry one, and `upload filename` is Q738's and needs
    // the one 11254 reads.
    message.param_list[0].parameter = b"download filename".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.param_list[0].parameter = b"upload filename".to_vec();
    let bytes = wire(&message, 9, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // No parameter block: the case reads the first at 11240 and finds none.
    message.param_list.clear();
    let bytes = wire(&message, 10, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name carrying the same word posts nothing: `bake` is
    // the `terrain` case's parameter, not a command of its own.
    message.method_data.method = b"setregionterrain".to_vec();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"bake".to_vec(),
        });
    let bytes = wire(&message, 11, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        seen.len(),
        2,
        "only the matching and the NUL-dropped-name packets post"
    );
    assert!(matches!(seen[0], SceneCall::BakeTerrain));
    assert!(matches!(seen[1], SceneCall::BakeTerrain));
}

/// The 260 `terrain`/`download filename` packet (Q737) posts the download
/// call with the viewer's own file name: the case (`LLClientView.cs`
/// 11235-11262) reads the method name and the first parameter block, then
/// reads the second at 11248 only when the list is longer than one, and
/// fires `OnRequestTerrain` with the client and
/// `Utils.BytesToString(ParamList[1])`. `EstateManagementModule` subscribes
/// that event at 2352 and runs `HandleTerrainRequest` (1858-1891), whose
/// save, registration and `InitiateDownload` are the scene's, so what this
/// witness carries is the post and the name on it. The gate at 11236 is the
/// region's, so this posts for any client whose AgentData matches. No other
/// parameter word of the case posts a download: `upload filename` is Q738's
/// and `bake` is Q739's, and the word list below posts each as its own call
/// and nothing of this one — the three arms stay disjoint.
#[tokio::test]
async fn estate_owner_message_terrain_download_posts_the_call() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"terrain".to_vec();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"download filename".to_vec(),
        });
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"my terrain".to_vec(),
        });
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The matching packet posts the call, and the second block's own
    // trailing NUL drops with the name it carries (Utils.BytesToString).
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.param_list[1].parameter = b"my terrain\0".to_vec();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The method name's trailing NUL drops too, and the case still reads its
    // two parameters.
    message.method_data.method = b"terrain\0".to_vec();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Blocks past the second ride along unseen: only ParamList[1] is the
    // name, so the post carries the same one.
    message.method_data.method = b"terrain".to_vec();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"not the name".to_vec(),
        });
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The switch compares the decoded first block exactly (11243-11257): a
    // doubled NUL, another case, a name of another case and a prefix are all
    // the `default`'s nothing. Two words in the list are other arms of the
    // case: `bake` posts Q739's call and `upload filename` posts Q738's, each
    // and no download, which is what keeps the three arms apart.
    //
    // Each row carries its own sequence number. The circuit notes a reliable
    // packet's sequence and drops a repeat of one (`circuit.rs` 3220), so a
    // loop that re-sent a single sequence would post its first row and drop
    // the five after it — the five rows below would then prove nothing about
    // the arms they name, and Q738's `upload filename` row in particular would
    // have looked like a word the case ignores.
    for (index, word) in [
        b"bake".as_slice(),
        b"upload filename".as_slice(),
        b"download filename\0\0",
        b"Download filename",
        b"download",
        b"",
    ]
    .iter()
    .enumerate()
    {
        message.param_list[0].parameter = word.to_vec();
        let bytes = wire(&message, 20 + index as u32, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    // 11248 reads the second block only when the list is longer than one: a
    // lone `download filename` falls to the case's end (11262) and fires
    // nothing. The word is set here because the loop above leaves the first
    // block at its last word, the empty one, and an empty first block is the
    // `default`'s nothing rather than this case's — which is what the loop's
    // own last row already sends, with the second block still attached.
    message.param_list[0].parameter = b"download filename".to_vec();
    message.param_list.truncate(1);
    let bytes = wire(&message, 9, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.param_list.clear();
    let bytes = wire(&message, 10, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name carrying the same word posts nothing: `download
    // filename` is the `terrain` case's parameter, not a command of its own.
    message.method_data.method = b"setregionterrain".to_vec();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"download filename".to_vec(),
        });
    let bytes = wire(&message, 11, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        seen.len(),
        5,
        "the three matching packets post the download, the word list's `bake` \
         posts Q739's call and its `upload filename` posts Q738's"
    );
    let mut downloads = 0;
    let mut bakes = 0;
    let mut uploads = 0;
    for call in seen.iter() {
        match call {
            SceneCall::RequestTerrain(name) => {
                downloads += 1;
                assert_eq!(name, "my terrain", "the post carries the viewer's name");
            }
            SceneCall::BakeTerrain => bakes += 1,
            SceneCall::UploadTerrain(name) => {
                uploads += 1;
                assert_eq!(
                    name, "my terrain",
                    "the upload's post carries the same second block, which is \
                     the viewer's own file name and nothing the download arm read"
                );
            }
            other => panic!("a call this case does not have posted: {other:?}"),
        }
    }
    assert_eq!(downloads, 3, "each matching packet posts the download once");
    assert_eq!(bakes, 1, "the list's `bake` posts the bake once");
    assert_eq!(
        uploads, 1,
        "the list's `upload filename` posts the upload once"
    );
}

/// The 260 `estatechangecovenantid` packet posts the converted covenant ids.
/// The case in `HandleEstateOwnerMessage` (`LLClientView.cs` 11137-11146)
/// gates on `CanIssueEstateCommand` at 11138 — the region's login-scene
/// closure owns that gate, not the circuit — then walks the packet's
/// parameter blocks in order (`foreach` at 11140), converts each with
/// `new UUID(Utils.BytesToString(block.Parameter))` (11142) and fires the
/// event once per block (11143). A block that throws ends the walk: the
/// exception escapes the `foreach` to the job queue, so the blocks after it
/// never fire, and the handler's own assignments run once per surviving
/// block — the last id the walk converts is the one the model holds.
/// A packet whose AgentData does not name this circuit is dropped before the
/// handler (the pin's `NeedValidateIDs` check, `LLUDPServer.cs` 1327-1331),
/// an empty packet posts nothing (the `foreach` fires the handler zero
/// times), and another method name posts nothing.
#[tokio::test]
async fn estate_owner_message_estatechangecovenantid_posts_converted_ids() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"estatechangecovenantid".to_vec();
    // The oracle's `covenant260 uuid [hyphenated]` row's id, which the
    // `[plain]` row shows the same bytes convert to without the hyphens.
    let hyphenated = Uuid::parse_str("b8d3965a-ad78-bf43-699b-bff8eca6c975").unwrap();
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"b8d3965a-ad78-bf43-699b-bff8eca6c975".to_vec(),
        });
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The matching packet posts the one converted id.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // A second block posts both ids in packet order, the plain form and the
    // hyphenated one converting to the same id.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"b8d3965aad78bf43699bbff8eca6c975".to_vec(),
        });
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // A block that throws ends the walk: the two good blocks post, and the
    // block after the throwing one never does.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"not-a-uuid".to_vec(),
        });
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"00000000-0000-0000-0000-0000000000d3".to_vec(),
        });
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // An empty packet posts nothing: the pin's `foreach` fires the handler
    // zero times.
    message.param_list.clear();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing. `getinfo` is not one any more: Q715
    // gave it the pin's case (11024-11029), so it posts `EstateInfoRequest`,
    // which `estate_info_request_posts_the_invoice` below carries on its own.
    message.method_data.method = b"unknownmethod".to_vec();
    let bytes = wire(&message, 9, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 3, "the matching packets post, one each");
    let SceneCall::ChangeEstateCovenant(ids) = &seen[0] else {
        panic!("not a ChangeEstateCovenant post");
    };
    assert_eq!(ids.as_slice(), &[hyphenated]);
    let SceneCall::ChangeEstateCovenant(ids) = &seen[1] else {
        panic!("not a ChangeEstateCovenant post");
    };
    assert_eq!(ids.as_slice(), &[hyphenated, hyphenated]);
    let SceneCall::ChangeEstateCovenant(ids) = &seen[2] else {
        panic!("not a ChangeEstateCovenant post");
    };
    assert_eq!(
        ids.as_slice(),
        &[hyphenated, hyphenated],
        "the walk stopped at the throwing block"
    );
}

/// The (203) `EstateCovenantRequest` posts for any client: the pin's
/// `HandleEstateCovenantRequest` (`LLClientView.cs` 11358-11362, registered
/// at 8642) casts the packet and reads nothing of it — no estate gate and no
/// permission check runs before `SendEstateCovenantInformation` answers — and
/// the frame's request path is likewise ungated. The packet's
/// `NeedValidateIDs` check still runs (`LLUDPServer.cs` 1327-1331): a packet
/// whose AgentData does not name this circuit is dropped before the handler.
#[tokio::test]
async fn estate_covenant_request_posts_for_any_client() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut request = ferroan_protocol::msgs::EstateCovenantRequest::default();
    // A mismatched session never reaches the handler.
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = Uuid::nil();
    let bytes = wire(&request, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a mismatched session must not reach the scene"
    );
    // The matching packet posts the request.
    request.agent_data.session_id = expect.session_id;
    let bytes = wire(&request, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(
        matches!(seen.as_slice(), [SceneCall::EstateCovenantRequest]),
        "the request posted, got {seen:?}"
    );
}

/// `RequestRegionInfo` (141, Q714) posts the call and carries nothing else.
///
/// `HandleRequestRegionInfo` (`LLClientView.cs` 11352-11356) casts the packet
/// to reach `AgentData` and then invokes `OnRegionInfoRequest` with the client
/// alone, so no field of the packet reaches the region and the post is empty.
/// The template gives this message an `AgentData` block holding both ids, so
/// `NeedValidateIDs` is true and `LLUDPServer.cs` 1327-1331 drops a packet
/// whose ids are not this circuit's before the handler runs; the two rows below
/// are those two halves, agent alone and session alone, and a handler that
/// read the packet's own ids instead of the circuit's would post on the first
/// of them.
#[tokio::test]
async fn request_region_info_posts_the_call_and_drops_a_mismatch() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::RequestRegionInfo::default();

    // Neither id matches: dropped before the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 1, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The agent matches and the session does not: still dropped.
    message.agent_data.agent_id = expect.agent_id;
    let bytes = wire(&message, 2, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a packet whose ids are not this circuit's never reaches the handler"
    );

    // Both match: the call posts, and it carries no field of the packet.
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 3, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post for one request");
    // The post names the circuit's agent, which is also what the reply is
    // addressed to: `post_scene` carries `expect.agent_id`, never an id read
    // from the packet.
    assert_eq!(seen[0].0, expect.agent_id, "the requesting circuit's agent");
    assert!(matches!(seen[0].1, SceneCall::RequestRegionInfo));
}

/// The (260) `setregiondebug` packet (Q741) posts the three converted words,
/// and every case the pin does not act on posts nothing: a mismatched
/// AgentData, fewer than three parameter blocks (the pin's
/// `IndexOutOfRangeException` at `ParamList[2]`, `LLClientView.cs` 11209,
/// which the job queue drops), and the other method name — the two cases are
/// mutually exclusive, and `setregioninfo` wants nine blocks.
/// `HandleEstateOwnerMessage`'s `setregiondebug` case is
/// `LLClientView.cs` 11202–11214. The post is awaited on the circuit's own
/// task, and the answer's flag is what records it: `post_scene` drops the
/// answer unpolled, so a post that discards it never runs the write at all.
#[tokio::test]
async fn estate_owner_message_set_region_debug_posts_converted_words() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    // The answer records that the circuit polled it. `post_scene` drops the
    // answer unpolled and a future that is never polled never runs, so a
    // discarded post leaves this false; the frame owns the three flags and the
    // work *is* the answer, so this request has to be awaited.
    let awaited = Arc::new(AtomicBool::new(false));
    let polled = Arc::clone(&awaited);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        let polled = Arc::clone(&polled);
        SceneAnswer::wait(async move {
            polled.store(true, Ordering::Relaxed);
            Ok(SceneReply::Applied)
        })
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"setregiondebug".to_vec();
    for parameter in ["1", "y", "TRUE"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The ids this circuit expects, and the three words post.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        awaited.load(Ordering::Relaxed),
        "the circuit awaits this post: a discarded answer would never run it"
    );
    // Fewer than three blocks post nothing: the pin reads `ParamList[2]` and
    // throws, and the job queue logs and continues.
    message.param_list.pop();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.param_list.pop();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len(),
        1,
        "two and one block post nothing"
    );
    // The other method name posts nothing either: three blocks are fewer than
    // the nine `setregioninfo` reads, and this case does not run for it.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"1".to_vec(),
        });
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"1".to_vec(),
        });
    message.method_data.method = b"setregioninfo".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len(),
        1,
        "setregioninfo with three blocks posts nothing"
    );
    // Back to this method with refusing words, and the post carries false.
    message.method_data.method = b"setregiondebug".to_vec();
    message.param_list.clear();
    for parameter in ["0", "no", ""] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 9, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 2);
    // "1", "y" and "TRUE" are the table's accepting forms, whatever their
    // case; "0", "no" and the empty field are not.
    assert_eq!(
        set_region_debug_words(&seen, 0),
        (true, true, true),
        "the accepting words"
    );
    assert_eq!(
        set_region_debug_words(&seen, 1),
        (false, false, false),
        "the refusing words"
    );
}

/// The three words are `convertParamStringToBool`'s, not `bool.TryParse`'s:
/// the packet's table takes `"1"`, `"y"`, `"t"` and `"true"` and refuses
/// `" true"` and `"FALSE"`, where `bool.TryParse` — the console key's
/// function (`SceneCommandsModule.cs` 188-193) — takes the second pair and
/// refuses the first. A debug request that parsed with `TryParse` would flip
/// all three flags the wrong way on these three words, so the recording
/// separates the two.
#[tokio::test]
async fn estate_owner_message_set_region_debug_uses_the_param_table() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"setregiondebug".to_vec();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    for parameter in ["1", " true", "t"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        set_region_debug_words(&seen.lock().unwrap_or_else(|poison| poison.into_inner()), 0),
        (true, false, true),
        "the packet's table, not bool.TryParse"
    );
}

/// The one `SetRegionDebug` post at `index`, as its three flags.
fn set_region_debug_words(seen: &[SceneCall], index: usize) -> (bool, bool, bool) {
    let Some(SceneCall::SetRegionDebug(debug)) = seen.get(index) else {
        panic!("post {index} is not a SetRegionDebug");
    };
    (
        debug.disable_scripts,
        debug.disable_collisions,
        debug.disable_physics,
    )
}

/// The 260 `texturecommit` packet (Q623) posts the parameterless commit call:
/// `HandleEstateOwnerMessage`'s case (LLClientView.cs 11092–11094) reads no
/// field of the packet beyond the method name and, unlike `texturedetail` and
/// `textureheights`, carries no `CanIssueEstateCommand` gate, so the packet
/// carries no parameter blocks and any client's commit posts. The pin fires
/// `OnCommitEstateTerrainTextureRequest` into an empty handler
/// (EstateManagementModule.cs 715–718); the region's arm is that empty handler,
/// so this post changes no setting and resends no handshake. A packet whose
/// AgentData does not name this circuit is dropped before the handler, and
/// another method name posts nothing — the switch's `default` (11329–11341)
/// logs the unknown method and answers nothing.
#[tokio::test]
async fn estate_owner_message_texture_commit_posts_the_call() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"texturecommit".to_vec();
    // The case reads no parameter block: none travel with the packet.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    // A mismatched AgentData never reaches the handler.
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The matching packet posts the call, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // One trailing NUL drops with the name (Utils.BytesToString); two do not.
    message.method_data.method = b"texturecommit\0".to_vec();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    message.method_data.method = b"texturecommit\0\0".to_vec();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing; `texturedetail` with no block that
    // converts posts no write either (11059), so neither rides the commit call.
    message.method_data.method = b"texturedetail".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        seen.len(),
        2,
        "the matching and the NUL-dropped packets post, and only they"
    );
    assert!(matches!(seen[0], SceneCall::CommitEstateTerrainTexture));
    assert!(matches!(seen[1], SceneCall::CommitEstateTerrainTexture));
}

/// The 260 `getinfo` packet posts the invoice and nothing else (Q715).
/// `HandleEstateOwnerMessage`'s `getinfo` case (`LLClientView.cs`
/// 11024–11029) reads the method name and `MethodData.Invoice`, gates on
/// `CanIssueEstateCommand` — which is the region's, where the staff state
/// lives, and not this circuit's — and raises `OnDetailedEstateDataRequest`
/// with the invoice. It reads no parameter block, so a `getinfo` carrying none
/// still posts; a packet whose AgentData does not name this circuit is dropped
/// before the handler, as the pin's `NeedValidateIDs` check
/// (`LLUDPServer.cs` 1327–1331) drops it.
#[tokio::test]
async fn estate_info_request_posts_the_invoice() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let invoice = Uuid::from_u128(0x715);
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"getinfo".to_vec();
    message.method_data.invoice = invoice;
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(seen.len(), 1);
        let SceneCall::EstateInfoRequest { invoice: posted } = &seen[0] else {
            panic!("not an EstateInfoRequest post");
        };
        assert_eq!(*posted, invoice, "the packet's own invoice, unchanged");
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len(),
        1,
        "the mismatched packet posted nothing"
    );
    // No parameter blocks at all: the case at 11024–11029 reads none, so this
    // posts where `setregioninfo` would refuse.
    message.agent_data.agent_id = expect.agent_id;
    message.param_list.clear();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 2, "a getinfo with no blocks still posts");
    assert!(matches!(seen[1], SceneCall::EstateInfoRequest { .. }));
}

/// The 260 `simulatormessage` packet posts the three values the case reads
/// (`LLClientView.cs` 11165–11174, Q664): parameter 2 is the `UUID(string)`
/// constructor — the spellings the fixture's `uuid260` rows carry — and
/// parameters 3 and 4 are `Utils.BytesToString` text, the terminated blocks
/// the viewer writes. Parameters 0 and 1 go by unread, exactly as the pin's
/// indexed reads leave them. The gate at 11166 is the region's, where the
/// staff state lives, and not this circuit's.
///
/// What posts nothing: a packet whose AgentData does not name this circuit
/// (the pin's `NeedValidateIDs` check, `LLUDPServer.cs` 1327–1331), another
/// method name, fewer than five blocks — the case indexes `ParamList[2]`,
/// `[3]` and `[4]` with no length check of its own, so a short list throws
/// `IndexOutOfRangeException` into the job queue — and a sender parameter
/// the constructor throws on.
#[tokio::test]
async fn simulator_blue_box_packet_posts_the_converted_sender_and_text() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let sender = Uuid::parse_str("00000000-0000-0000-0000-00000000002b").unwrap();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"simulatormessage\0".to_vec();
    message.method_data.invoice = Uuid::from_u128(0x664);
    for parameter in [
        "ignored",
        "ignored",
        "00000000-0000-0000-0000-00000000002b\0",
        "Region Owner\0",
        "The estate meeting starts\0",
    ] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(seen.len(), 1);
        let SceneCall::SimulatorBlueBox(bluebox) = &seen[0] else {
            panic!("not a SimulatorBlueBox post");
        };
        assert_eq!(bluebox.sender_id, sender);
        assert_eq!(bluebox.sender_name, "Region Owner");
        assert_eq!(bluebox.message, "The estate meeting starts");
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"nosuchmethod".to_vec();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Fewer than five blocks post nothing: the pin throws
    // `IndexOutOfRangeException` and the job queue drops it.
    message.method_data.method = b"simulatormessage".to_vec();
    message.param_list.pop();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The sender parameter the constructor throws on posts nothing: the
    // fixture's `uuid260` rows' one-character-short body, with the fifth
    // block back so the length is not what refuses it.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"The estate meeting starts\0".to_vec(),
        });
    message.param_list[2].parameter = b"00000000-0000-0000-0000-00000000002".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
            == 1,
        "the mismatched packet, the other name, the four-block list and the \
         refused sender posted nothing"
    );
}

/// The 260 `instantmessage` packet posts under the case's two forms
/// (`LLClientView.cs` 11175–11201, Q664): two to four blocks are the short
/// form, whose sender is the circuit's own agent id (11187 — which
/// `valid_packet_ids` already proved equal to the packet's) and whose name
/// and text are parameters 0 and 1 (11188–11189), and five or more are the
/// long form, all three from parameters 2, 3 and 4 (11193–11195) with
/// parameters 0 and 1 gone by unread. The case's own floor is one block
/// (11178–11179), and the gate at 11176 is the region's.
///
/// What posts nothing: a packet whose AgentData does not name this circuit,
/// another method name, a list of zero or one blocks, and a long form whose
/// parameter 2 the constructor throws on. The short form runs no conversion,
/// so nothing in its blocks can refuse.
#[tokio::test]
async fn instant_message_packet_posts_the_short_and_long_forms() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let sender = Uuid::parse_str("00000000-0000-0000-0000-00000000002b").unwrap();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"instantmessage".to_vec();
    message.method_data.invoice = Uuid::from_u128(0x664);
    // The short form: two blocks, the case's own floor.
    for parameter in ["Bob\0", "hi\0"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Four blocks are still the short form: the split is at five (11185).
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"unread".to_vec(),
        });
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"unread".to_vec(),
        });
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The long form: five blocks, all three read from 2, 3 and 4.
    message.param_list.clear();
    for parameter in [
        "ignored",
        "ignored",
        "00000000-0000-0000-0000-00000000002b\0",
        "Region Owner\0",
        "The meeting starts\0",
    ] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(seen.len(), 3);
        let SceneCall::EstateBlueBox(short) = &seen[0] else {
            panic!("not an EstateBlueBox post");
        };
        assert_eq!(short.sender_id, expect.agent_id, "11187: the circuit's own");
        assert_eq!(short.sender_name, "Bob");
        assert_eq!(short.message, "hi");
        let SceneCall::EstateBlueBox(four) = &seen[1] else {
            panic!("not an EstateBlueBox post");
        };
        assert_eq!(four.sender_id, expect.agent_id);
        assert_eq!(four.sender_name, "Bob");
        assert_eq!(four.message, "hi");
        let SceneCall::EstateBlueBox(long) = &seen[2] else {
            panic!("not an EstateBlueBox post");
        };
        assert_eq!(long.sender_id, sender);
        assert_eq!(long.sender_name, "Region Owner");
        assert_eq!(long.message, "The meeting starts");
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"nosuchmethod".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The case's own floor: one block posts nothing (11178–11179). A four-
    // block list would not be the floor — two to four blocks are the short
    // form, and it posts.
    message.method_data.method = b"instantmessage".to_vec();
    message.param_list.truncate(1);
    let bytes = wire(&message, 9, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The long form's sender the constructor throws on posts nothing: five
    // blocks again, parameter 2 one character short.
    message.param_list.clear();
    for parameter in [
        "ignored",
        "ignored",
        "00000000-0000-0000-0000-00000000002",
        "Region Owner",
        "The meeting starts",
    ] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    let bytes = wire(&message, 10, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
            == 3,
        "the mismatched packet, the other name, the one-block list and the \
         refused sender posted nothing"
    );
}

/// The 260 `estateaccessdelta` packet posts the three values the case reads
/// (`LLClientView.cs` 11148–11152): the invoice rides along, parameter 1 is
/// `Convert.ToInt16` and parameter 2 the `UUID(string)` constructor — the
/// spellings the fixture's `uuid260` rows carry. A packet whose AgentData
/// does not name this circuit is dropped before the handler (the pin's
/// `NeedValidateIDs` check), another method name posts nothing, and fewer
/// than three blocks post nothing: the case indexes `ParamList[1]` and
/// `ParamList[2]` and the pin throws on the short list.
#[tokio::test]
async fn estate_owner_message_estate_access_delta_posts_converted_values() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"estateaccessdelta".to_vec();
    message.method_data.invoice = Uuid::from_u128(7);
    for parameter in ["ignored", "256", "00000000-0000-0000-0000-00000000002b"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"setregioninfo".to_vec();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Fewer than three blocks post nothing: the pin throws
    // `IndexOutOfRangeException` and the job queue drops it.
    message.method_data.method = b"estateaccessdelta".to_vec();
    message.param_list.pop();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    // The third block goes back and the packet posts the converted values.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"00000000-0000-0000-0000-00000000002b".to_vec(),
        });
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1);
    let SceneCall::EstateAccessDelta(delta) = &seen[0] else {
        panic!("not an EstateAccessDelta post");
    };
    assert_eq!(delta.invoice, Uuid::from_u128(7), "the packet's invoice");
    assert_eq!(delta.access_type, 256, "`Convert.ToInt16` of parameter 1");
    assert_eq!(
        delta.user,
        Uuid::parse_str("00000000-0000-0000-0000-00000000002b").unwrap(),
        "the `UUID(string)` constructor of parameter 2"
    );
}

/// The 260 `estateexperiencedelta` packet posts the three values the case reads
/// (`LLClientView.cs` 11156–11164, Q720): the invoice rides along, parameter 1
/// is `Convert.ToInt16` and parameter 2 the `UUID(string)` constructor - the
/// same two calls the access case at 11148–11152 makes, over the bits the
/// fixture's `experience` rows record (`bits=5`, `owner-fanout-adds-key`, the
/// key add beside the do-other-estates modifier). The two cases share one
/// switch and one gate, so the access packet posted beside this one must post
/// the access call and not this one, and a packet whose AgentData does not name
/// this circuit is dropped before either handler (the pin's `NeedValidateIDs`
/// check). Fewer than three blocks post nothing: the case indexes
/// `ParamList[1]` and `ParamList[2]` and the pin throws
/// `IndexOutOfRangeException` into the job queue.
#[tokio::test]
async fn estate_owner_message_estate_experience_delta_posts_converted_values() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.method_data.method = b"estateexperiencedelta".to_vec();
    message.method_data.invoice = Uuid::from_u128(7);
    for parameter in ["ignored", "5", "00000000-0000-0000-0000-00000000002d"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.as_bytes().to_vec(),
            });
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The neighbouring case's name posts the access call and not this one, so
    // the pair cannot be confused for each other on one switch.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"estateaccessdelta".to_vec();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let before = {
        let posted = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert!(
            posted
                .iter()
                .any(|call| matches!(call, SceneCall::EstateAccessDelta(_))),
            "the access packet posted the access call"
        );
        assert!(
            !posted
                .iter()
                .any(|call| matches!(call, SceneCall::EstateExperienceDelta(..))),
            "the access packet posted nothing on this case's arm"
        );
        posted.len()
    };
    // Fewer than three blocks post nothing: the pin throws
    // `IndexOutOfRangeException` and the job queue drops it.
    message.method_data.method = b"estateexperiencedelta".to_vec();
    message.param_list.pop();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The third block goes back and the packet posts the converted values.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"00000000-0000-0000-0000-00000000002d".to_vec(),
        });
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), before + 1, "the short list posted nothing");
    let SceneCall::EstateExperienceDelta(delta, circuit) = &seen[seen.len() - 1] else {
        panic!("not an EstateExperienceDelta post");
    };
    // The circuit's own session and generation ride beside the packet's three
    // fields, as the pin's request carries its `remote_client` beside them
    // (`EstateManagementModule.cs` 1271–1277 at Pin10 `7dbaf74dd6`). The packet's
    // own `AgentData` names the same session — `NeedValidateIDs` refuses a
    // packet whose two ids are not this circuit's — so what this witnesses is
    // that the call carries the circuit at all and not a nil, which is the pair
    // the region's dequeue liveness test, the owed reply's key and its flush's
    // reply are read against. Both halves are named because they move apart: a
    // replayed admission keeps the session id and replaces the circuit.
    assert_eq!(circuit.session, expect.session_id, "this circuit's session");
    assert_eq!(
        circuit.generation, expect.generation,
        "this circuit's generation"
    );
    assert_eq!(delta.invoice, Uuid::from_u128(7), "the packet's invoice");
    assert_eq!(delta.access_type, 5, "`Convert.ToInt16` of parameter 1");
    assert_eq!(
        delta.experience,
        Uuid::parse_str("00000000-0000-0000-0000-00000000002d").unwrap(),
        "the `UUID(string)` constructor of parameter 2"
    );
}

/// The 260 `estatechangeinfo` packet posts the invoice and the two converted
/// words (Q716). `HandleEstateOwnerMessage`'s case (`LLClientView.cs`
/// 11264–11271) gates on `CanIssueEstateCommand` — the region's, where the
/// staff state lives, and not this circuit's — then converts `ParamList[1]`
/// and `ParamList[2]` with `Convert.ToUInt32` over `Utils.BytesToString` and
/// raises `OnEstateChangeInfo` with both, so the circuit carries both even
/// though nothing on the estate side reads the second. A packet whose
/// AgentData does not name this circuit is dropped before the handler (the
/// pin's `NeedValidateIDs` check, `LLUDPServer.cs` 1327–1331), another method
/// name posts nothing, fewer than three blocks post nothing where the pin
/// throws `IndexOutOfRangeException` into the job queue, and a word that will
/// not converts posts nothing where the pin throws `FormatException`.
#[tokio::test]
async fn estate_owner_message_estate_change_info_posts_the_invoice_and_words() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let invoice = Uuid::from_u128(0x716);
    let mut message = ferroan_protocol::msgs::EstateOwnerMessage::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"estatechangeinfo".to_vec();
    message.method_data.invoice = invoice;
    for parameter in [b"ignored".as_slice(), b"1401979424", b"0"] {
        message
            .param_list
            .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
                parameter: parameter.to_vec(),
            });
    }
    // A mismatched AgentData never reaches the handler.
    message.agent_data.agent_id = Uuid::nil();
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Another method name posts nothing, ids and all.
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = b"setregioninfo".to_vec();
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // Fewer than three blocks post nothing: 11267–11268 index past the end of
    // the array and the pin's throw escapes to the job queue.
    message.method_data.method = b"estatechangeinfo".to_vec();
    message.param_list.pop();
    let bytes = wire(&message, 6, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The third block goes back, and a word that will not convert posts
    // nothing: the pin raises `FormatException` and the write does not happen.
    message
        .param_list
        .push(ferroan_protocol::msgs::estate_owner_message::ParamList {
            parameter: b"0".to_vec(),
        });
    message.param_list[1].parameter = b"abc".to_vec();
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "the four refused packets posted nothing"
    );
    // The good packet posts the invoice and both words: `1401979424` is the
    // recording's `nine-word`, the OR of the nine masks.
    message.param_list[1].parameter = b"1401979424".to_vec();
    let bytes = wire(&message, 8, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1);
    let SceneCall::EstateChangeInfo(change) = &seen[0] else {
        panic!("not an EstateChangeInfo post");
    };
    assert_eq!(
        change.invoice, invoice,
        "the packet's own invoice, unchanged"
    );
    assert_eq!(
        change.flags, 1_401_979_424,
        "`Convert.ToUInt32` of parameter 1, the nine masks' word"
    );
    assert_eq!(change.parms2, 0, "`Convert.ToUInt32` of parameter 2");
}
/// `ObjectSaleInfo` posts every block in packet order, and a packet whose
/// AgentData does not name this circuit is dropped: the pin's
/// `NeedValidateIDs` check (`LLUDPServer.cs` 1327–1331) runs on the packet's
/// ids before the handler, and `HandleObjectSaleInfo`
/// (`LLClientView.cs` 11443–11457) then reads the client's own agent and
/// session, never the packet's.
#[tokio::test]
async fn object_sale_info_posts_every_block_and_drops_a_mismatch() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut sale = ferroan_protocol::msgs::ObjectSaleInfo::default();
    sale.agent_data.agent_id = expect.agent_id;
    sale.agent_data.session_id = Uuid::nil();
    sale.object_data
        .push(ferroan_protocol::msgs::object_sale_info::ObjectData {
            local_id: 7,
            sale_type: 1,
            sale_price: 100,
        });
    let bytes = wire(&sale, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a mismatched session must not reach the scene"
    );

    sale.agent_data.session_id = expect.session_id;
    sale.object_data
        .push(ferroan_protocol::msgs::object_sale_info::ObjectData {
            local_id: 9,
            sale_type: 2,
            sale_price: -5,
        });
    let bytes = wire(&sale, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectSaleInfo(blocks)] => {
            assert_eq!(blocks.as_slice(), &[(7, 1, 100), (9, 2, -5)]);
        }
        other => panic!("expected the sale info, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectSaleInfo`:
/// `fixtures/oracle/packet/ObjectSaleInfo.bin`, generated from the
/// libopenmetaverse revision REFERENCES.md names as the OpenMetaverse build
/// Tranquillity ships (NuGet `UtopiaSkye.OpenMetaverse` 1.2.9). Its AgentData
/// and its one block carry the generator's fill values — agent and session
/// `00112233-…-eeff`, local id and price `0x04030201`, sale type `42` — so
/// the circuit must post exactly those blocks and no others. A field mapped
/// to the wrong slot cannot pass: the three values differ.
#[tokio::test]
async fn the_pinned_object_sale_info_datagram_posts_its_blocks() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectSaleInfo.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectSaleInfo(blocks)] => {
            // The fixture fills LocalID and SalePrice with the bytes
            // 04 03 02 01. The wire is little-endian, so the production
            // decoder reads 0x01020304; the protocol crate's rebuild test
            // holds the same bytes.
            let local = u32::from_le_bytes([0x04, 0x03, 0x02, 0x01]);
            assert_eq!(blocks.as_slice(), &[(local, 42, local as i32)]);
        }
        other => panic!("expected the sale info, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectGrab`:
/// `fixtures/oracle/packet/ObjectGrab.bin`, generated from the same
/// libopenmetaverse revision as the sale info's, zerocoded and reliable
/// (flags 192). Its AgentData and its one SurfaceInfo block carry the
/// generator's fill values — agent and session `00112233-…-eeff`, local id
/// and face index `0x04030201`, every vector `1 2 3` — so the circuit must
/// post exactly those, the first block only, as `ProcessObjectGrab`
/// (`Scene.PacketHandlers.cs` 328–330) takes `surfaceArgs[0]`, and the
/// circuit's own agent, which the id check has already proved equal to the
/// packet's.
#[tokio::test]
async fn the_pinned_object_grab_datagram_posts_its_first_surface() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectGrab.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectGrab { local_id, surface }] => {
            // The fixture fills LocalID and FaceIndex with the bytes
            // 04 03 02 01. The wire is little-endian, so the production
            // decoder reads 0x01020304; the protocol crate's rebuild test
            // holds the same bytes.
            assert_eq!(*local_id, u32::from_le_bytes([0x04, 0x03, 0x02, 0x01]));
            assert_eq!(
                *surface,
                Some(ObjectSurface {
                    uv_coord: [1.0, 2.0, 3.0],
                    st_coord: [1.0, 2.0, 3.0],
                    face_index: i32::from_le_bytes([0x04, 0x03, 0x02, 0x01]),
                    position: [1.0, 2.0, 3.0],
                    normal: [1.0, 2.0, 3.0],
                    binormal: [1.0, 2.0, 3.0],
                })
            );
        }
        other => panic!("expected the grab, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectGrabUpdate`
/// (`fixtures/oracle/packet/ObjectGrabUpdate.bin`, flags 192): the same
/// fill values, the object by UUID, and the two offsets and the position
/// all `1 2 3`. The arm carries the grab position and the first surface
/// block; `GrabOffsetInitial` and `TimeSinceLast` ride to the movement the
/// pin runs here and the row leaves out, so the post does not carry them.
#[tokio::test]
async fn the_pinned_object_grab_update_datagram_posts_the_grab_position() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectGrabUpdate.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [
            SceneCall::ObjectGrabUpdate {
                object_id,
                grab_position,
                surface,
            },
        ] => {
            assert_eq!(*object_id, fill);
            assert_eq!(*grab_position, [1.0, 2.0, 3.0]);
            assert_eq!(
                *surface,
                Some(ObjectSurface {
                    uv_coord: [1.0, 2.0, 3.0],
                    st_coord: [1.0, 2.0, 3.0],
                    face_index: i32::from_le_bytes([0x04, 0x03, 0x02, 0x01]),
                    position: [1.0, 2.0, 3.0],
                    normal: [1.0, 2.0, 3.0],
                    binormal: [1.0, 2.0, 3.0],
                })
            );
        }
        other => panic!("expected the grab update, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectDeGrab`
/// (`fixtures/oracle/packet/ObjectDeGrab.bin`, reliable and not zerocoded,
/// flags 64): the same fill values, the part by local id, one surface
/// block. The post carries the id and the first block only.
#[tokio::test]
async fn the_pinned_object_de_grab_datagram_posts_its_first_surface() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectDeGrab.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectDeGrab { local_id, surface }] => {
            assert_eq!(*local_id, u32::from_le_bytes([0x04, 0x03, 0x02, 0x01]));
            assert_eq!(
                *surface,
                Some(ObjectSurface {
                    uv_coord: [1.0, 2.0, 3.0],
                    st_coord: [1.0, 2.0, 3.0],
                    face_index: i32::from_le_bytes([0x04, 0x03, 0x02, 0x01]),
                    position: [1.0, 2.0, 3.0],
                    normal: [1.0, 2.0, 3.0],
                    binormal: [1.0, 2.0, 3.0],
                })
            );
        }
        other => panic!("expected the de-grab, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectSpinStart`
/// (`fixtures/oracle/packet/ObjectSpinStart.bin`, reliable and not zerocoded,
/// flags 64): the same fill values, agent and session first and then the
/// object by uuid. `HandleObjectSpinStart` (`LLClientView.cs` 9973–9979)
/// checks the two ids against the circuit's own and invokes `OnSpinStart`
/// with `ObjectData.ObjectID` alone, so the post carries the uuid and nothing
/// else.
#[tokio::test]
async fn the_pinned_object_spin_start_datagram_posts_the_object_uuid() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectSpinStart.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectSpinStart { object_id }] => assert_eq!(*object_id, fill),
        other => panic!("expected the spin start, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectSpinUpdate`
/// (`fixtures/oracle/packet/ObjectSpinUpdate.bin`, flags 192): the same fill
/// values, the object by uuid, and the `LLQuaternion` after it. The generator
/// fills that quaternion with zeroes, so the three fields the wire carries are
/// zero and the decoder reconstructs `w` as 1 — which is the witness this test
/// wants: the arm reads `ObjectData.Rotation` at its own offset, and a reader
/// pointed anywhere else in the 60-byte body would report the fill uuid's own
/// bytes rather than zeroes. `HandleObjectSpinUpdate`
/// (`LLClientView.cs` 9981–9990) checks neither id and passes the quaternion
/// on in the wire's own order, leaving the normalisation to the scene.
#[tokio::test]
async fn the_pinned_object_spin_update_datagram_posts_the_rotation() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectSpinUpdate.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [
            SceneCall::ObjectSpinUpdate {
                object_id,
                rotation,
            },
        ] => {
            assert_eq!(*object_id, fill);
            assert_eq!(*rotation, [0.0, 0.0, 0.0, 1.0]);
        }
        other => panic!("expected the spin update, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectSpinStop`
/// (`fixtures/oracle/packet/ObjectSpinStop.bin`, flags 64): the same fill
/// values and the object by uuid. `HandleObjectSpinStop`
/// (`LLClientView.cs` 9992–9998) checks the session and the agent as
/// `HandleObjectSpinStart` does and invokes `OnSpinStop` with the uuid alone.
#[tokio::test]
async fn the_pinned_object_spin_stop_datagram_posts_the_object_uuid() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectSpinStop.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectSpinStop { object_id }] => assert_eq!(*object_id, fill),
        other => panic!("expected the spin stop, got {other:?}"),
    }
}

/// A spin packet whose AgentData does not name this circuit posts nothing, for
/// all three. `HandleObjectSpinUpdate` checks neither id itself
/// (`LLClientView.cs` 9981–9990), but all three templates declare `AgentData`
/// with both ids, so `NeedValidateIDs` (`LLUDPServer.cs` 1327–1331) holds the
/// packet's own two against the circuit before any handler runs and the packet
/// never reaches one. The packets are the oracle's own bytes; only the
/// circuit's expectation of the session differs.
#[tokio::test]
async fn a_spin_packet_from_another_session_posts_nothing() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: Uuid::from_u128(99),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    for name in ["ObjectSpinStart", "ObjectSpinUpdate", "ObjectSpinStop"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/oracle/packet")
            .join(format!("{name}.bin"));
        let bytes = std::fs::read(path).expect("the packet oracle fixture");
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a mismatched session must not reach the scene"
    );
}

/// A grab packet whose AgentData does not name this circuit posts nothing:
/// `NeedValidateIDs` (`LLUDPServer.cs` 1327–1331) holds the packet's
/// AgentID and SessionID against the circuit before the handler, and all
/// three grab templates declare `IdCheck { agent: 0, session: 16 }`. The
/// packets are the oracle's own bytes; only the circuit's expectation of
/// the session differs, so the gate exercised is the circuit's.
#[tokio::test]
async fn a_grab_packet_from_another_session_posts_nothing() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: Uuid::from_u128(99),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    for name in ["ObjectGrab", "ObjectGrabUpdate", "ObjectDeGrab"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/oracle/packet")
            .join(format!("{name}.bin"));
        let bytes = std::fs::read(path).expect("the packet oracle fixture");
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a mismatched session must not reach the scene"
    );
}

/// The six fields of a decoded `SurfaceInfo` block, each carrying its own
/// value. The pin library's three grab datagrams fill every vector with
/// `1 2 3`, so the tests above cannot tell `UVCoord` from `STCoord` and a swap
/// in this mapping would pass them. The pin copies the two by name —
/// `HandleObjectGrab` (`LLClientView.cs` 9890–9915) takes `STCoord` to
/// `STCoord` and `UVCoord` to `UVCoord` — and `DetectParams`' write-only
/// `SurfaceTouchArgs` setter then takes `STCoord` to `touchST` and `UVCoord`
/// to `touchUV` (`Helpers.cs` 169–188, at 181–182), so the two must stay apart
/// from the wire to the record.
#[test]
fn the_grab_surface_maps_each_packet_field_to_its_own() {
    let surface = object_surface(
        glam::Vec3::new(1.0, 2.0, 3.0),
        glam::Vec3::new(4.0, 5.0, 6.0),
        7,
        glam::Vec3::new(8.0, 9.0, 10.0),
        glam::Vec3::new(11.0, 12.0, 13.0),
        glam::Vec3::new(14.0, 15.0, 16.0),
    );
    assert_eq!(
        surface,
        ObjectSurface {
            uv_coord: [1.0, 2.0, 3.0],
            st_coord: [4.0, 5.0, 6.0],
            face_index: 7,
            position: [8.0, 9.0, 10.0],
            normal: [11.0, 12.0, 13.0],
            binormal: [14.0, 15.0, 16.0],
        }
    );
}

/// `ObjectBuy` posts every block in packet order with the packet's own
/// category, and a packet whose AgentData does not name this circuit is
/// dropped: the pin's `NeedValidateIDs` check (`LLUDPServer.cs` 1327–1331)
/// runs on the packet's ids before the handler, and `HandleObjectBuy`
/// (`LLClientView.cs` 11460–11477) then hands the packet's AgentData to the
/// money module, which reads the category alone and posts it.
#[tokio::test]
async fn object_buy_posts_every_block_and_drops_a_mismatch() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut buy = ferroan_protocol::msgs::ObjectBuy::default();
    buy.agent_data.agent_id = expect.agent_id;
    buy.agent_data.session_id = Uuid::nil();
    buy.agent_data.group_id = Uuid::from_u128(4);
    buy.agent_data.category_id = Uuid::from_u128(3);
    buy.object_data
        .push(ferroan_protocol::msgs::object_buy::ObjectData {
            object_local_id: 7,
            sale_type: 1,
            sale_price: 100,
        });
    let bytes = wire(&buy, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty(),
        "a mismatched session must not reach the scene"
    );

    buy.agent_data.session_id = expect.session_id;
    buy.object_data
        .push(ferroan_protocol::msgs::object_buy::ObjectData {
            object_local_id: 9,
            sale_type: 2,
            sale_price: -5,
        });
    let bytes = wire(&buy, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectBuy { category, blocks }] => {
            // Every slot carries a distinct uuid and every block a distinct
            // triple, so a field mapped to the wrong slot cannot pass.
            assert_eq!(*category, Uuid::from_u128(3));
            assert_eq!(blocks.as_slice(), &[(7, 1, 100), (9, 2, -5)]);
        }
        other => panic!("expected the object buy, got {other:?}"),
    }
}

/// The pin library's own datagram for `ObjectBuy`:
/// `fixtures/oracle/packet/ObjectBuy.bin`, generated from the
/// libopenmetaverse revision REFERENCES.md names as the OpenMetaverse build
/// Tranquillity ships (NuGet `UtopiaSkye.OpenMetaverse` 1.2.9), the packet
/// oracle family PROTOCOL.md documents. Its four AgentData uuids and its one
/// block carry the generator's fill values — agent, session, group and
/// category `00112233-…-eeff`, the block's object local id and price the
/// bytes `04 03 02 01`, its sale type `42` — so the circuit must post that
/// category and exactly those blocks. The uniform fill cannot tell the
/// category apart from the other three id slots;
/// `object_buy_posts_every_block_and_drops_a_mismatch` gives every slot a
/// distinct uuid and pins the mapping beside it.
#[tokio::test]
async fn the_pinned_object_buy_datagram_posts_its_blocks() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ObjectBuy.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    match seen.as_slice() {
        [SceneCall::ObjectBuy { category, blocks }] => {
            // The fixture fills the block's ObjectLocalID and SalePrice with
            // the bytes 04 03 02 01. The wire is little-endian, so the
            // production decoder reads 0x01020304; the protocol crate's
            // re-encode check holds the same bytes.
            let local = u32::from_le_bytes([0x04, 0x03, 0x02, 0x01]);
            assert_eq!(*category, fill);
            assert_eq!(blocks.as_slice(), &[(local, 42, local as i32)]);
        }
        other => panic!("expected the object buy, got {other:?}"),
    }
}

#[tokio::test]
async fn a_local_teleport_without_a_scene_cannot_be_processed() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let request = teleport_request(expect, 0, [40.0, 200.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    state.maintain(&io).await.unwrap();
    assert_eq!(
        message_ids(&io),
        vec![ferroan_protocol::msgs::TeleportFailed::ID]
    );
}

#[tokio::test]
async fn the_scene_flags_go_on_the_local_teleport_packets() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    state.login_scene = Some(Arc::new(|_agent, call| match call {
        SceneCall::Teleport(request) => {
            assert_eq!(request.flags, crate::teleport::VIA_LOCATION);
            Ok(SceneReply::Moved(SceneMove {
                position: [41.0, 201.0, 31.0],
                look_at: [1.0, 0.0, 0.0],
                flags: request.flags | crate::teleport::IS_FLYING,
            }))
            .into()
        }
        _ => Err(crate::circuit::SceneRefused).into(),
    }));
    let request = teleport_request(expect, 0, [40.0, 200.0, 30.0], 2);
    handle_packet(&mut state, &io, &expect, &request).await;
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap();
    let flags: Vec<u32> = sent
        .iter()
        .filter_map(|bytes| {
            let packet = parse_packet(bytes).unwrap();
            if packet.id == ferroan_protocol::msgs::TeleportStart::ID {
                Some(
                    packet
                        .decode::<ferroan_protocol::msgs::TeleportStart>()
                        .unwrap()
                        .info
                        .teleport_flags,
                )
            } else if packet.id == ferroan_protocol::msgs::TeleportLocal::ID {
                let local = packet
                    .decode::<ferroan_protocol::msgs::TeleportLocal>()
                    .unwrap();
                assert_eq!(local.info.position.to_array(), [41.0, 201.0, 31.0]);
                Some(local.info.teleport_flags)
            } else {
                None
            }
        })
        .collect();
    let expected = crate::teleport::VIA_LOCATION | crate::teleport::IS_FLYING;
    assert_eq!(flags, vec![expected, expected]);
}

#[tokio::test]
async fn a_refused_always_run_is_kept_and_sent_again_before_the_next_update() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let full = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, refuse) = (Arc::clone(&seen), Arc::clone(&full));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if refuse.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(crate::circuit::SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    for (always_run, sequence) in [(true, 4), (false, 5), (true, 6)] {
        let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
        run.agent_data.agent_id = expect.agent_id;
        run.agent_data.session_id = expect.session_id;
        run.agent_data.always_run = always_run;
        let bytes = wire(&run, sequence, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    // Only the latest refused value waits.
    assert_eq!(state.always_run, Some((expect.agent_id, true)));
    full.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut message = ferroan_protocol::msgs::AgentUpdate::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 7, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert_eq!(state.always_run, None);
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 2);
    assert!(matches!(seen[0], SceneCall::AlwaysRun(true)));
    assert!(matches!(seen[1], SceneCall::AgentUpdate(_)));
}

#[tokio::test]
async fn an_update_waits_while_the_always_run_before_it_is_refused() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let refuse_run = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, refuse) = (Arc::clone(&seen), Arc::clone(&refuse_run));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if matches!(call, SceneCall::AlwaysRun(_))
            && refuse.load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(crate::circuit::SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
    run.agent_data.agent_id = expect.agent_id;
    run.agent_data.session_id = expect.session_id;
    run.agent_data.always_run = true;
    let bytes = wire(&run, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    for sequence in [5, 6] {
        let mut message = ferroan_protocol::msgs::AgentUpdate::default();
        message.agent_data.agent_id = expect.agent_id;
        message.agent_data.session_id = expect.session_id;
        let bytes = wire(&message, sequence, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
    }
    // The frame would take the update, but not ahead of the always-run.
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(
        state.pending_update.map(|(_, update)| update.sequence),
        Some(6)
    );
    refuse_run.store(false, std::sync::atomic::Ordering::Relaxed);
    state.maintain(&io).await.unwrap();
    assert!(state.always_run.is_none() && state.pending_update.is_none());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(matches!(seen[0], SceneCall::AlwaysRun(true)));
    assert!(matches!(&seen[1], SceneCall::AgentUpdate(update) if update.sequence == 6));
}

/// The region's own crossing word reaches the frame from the hop and from the
/// settlement, and no viewer packet carries either (Q511c).
///
/// The pin raises `IsInTransit` inside
/// `EntityTransferModule.TeleportAgentWithinRegion` (`EntityTransferModule.cs`
/// 1007) and clears it at every exit of that transfer, 1103 being the failure
/// exit before `SendTeleportFailed`. The frame reads the word through the door a
/// script reaches, so a viewer that stops moving after a crossing must not leave
/// it stale in the admitting direction, and a transfer that fails must not leave
/// it stale in the other one.
#[tokio::test(start_paused = true)]
async fn a_source_hop_posts_both_crossing_transitions_to_the_frame() {
    let expect = identity(Uuid::from_u128(1));
    let hop = crate::source_hop::SourceHop::new(|_request, _out| Box::pin(async {}));
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            source_hop: Some(hop),
            ..ArrivalConfig::default()
        },
    );
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    let region = state.arrival.teleport.clone().unwrap();
    state.begin_hop_for(
        &expect,
        256,
        [10.0, 10.0, 30.0],
        [1.0, 0.0, 0.0],
        crate::teleport::VIA_LOCATION,
        peer(),
        &region,
    );
    assert!(
        state.in_transit,
        "the circuit's own copy is raised with the hop"
    );
    let raised = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert!(
        raised
            .iter()
            .any(|call| matches!(call, SceneCall::InTransit(true))),
        "and the frame hears the raise at once, before any movement update arrives: {raised:?}"
    );
    state.apply_hop(&io, HopCommand::Settle).await.unwrap();
    assert!(!state.in_transit, "and is cleared on the settle");
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(
        matches!(seen.last(), Some(SceneCall::InTransit(false))),
        "the settle posts the clear last, so the frame's copy cannot be left marked by a viewer that sends nothing further: {seen:?}"
    );
}

/// A refused `SetAlwaysRun` holds the update behind it and not the crossing word
/// (Q511c).
///
/// The always-run's refusal used to return from `flush_motion` early, which would
/// now also swallow the crossing transition posted behind it. The hold is a flag
/// on the update alone, so the region's word — which is not a viewer's and does
/// not wait on a packet — still goes out, and an update carrying a stale word
/// still cannot land after the transition that supersedes it.
#[tokio::test(start_paused = true)]
async fn a_refused_always_run_holds_the_update_but_not_the_crossing_word() {
    let expect = identity(Uuid::from_u128(1));
    let hop = crate::source_hop::SourceHop::new(|_request, _out| Box::pin(async {}));
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            source_hop: Some(hop),
            ..ArrivalConfig::default()
        },
    );
    state.peer = Some(peer());
    let refuse_run = Arc::new(AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, refuse) = (Arc::clone(&seen), Arc::clone(&refuse_run));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if matches!(call, SceneCall::AlwaysRun(_)) && refuse.load(Ordering::Relaxed) {
            return Err(crate::circuit::SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
    run.agent_data.agent_id = expect.agent_id;
    run.agent_data.session_id = expect.session_id;
    run.agent_data.always_run = true;
    let bytes = wire(&run, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let mut message = ferroan_protocol::msgs::AgentUpdate::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(state.always_run.is_some() && state.pending_update.is_some());
    assert!(seen.lock().unwrap().is_empty(), "both are held");
    let region = state.arrival.teleport.clone().unwrap();
    state.begin_hop_for(
        &expect,
        256,
        [10.0, 10.0, 30.0],
        [1.0, 0.0, 0.0],
        crate::teleport::VIA_LOCATION,
        peer(),
        &region,
    );
    let raised = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert!(
        matches!(raised.last(), Some(SceneCall::InTransit(true))),
        "the crossing word went out behind the hop's own departure and while both viewer posts were still held: {raised:?}"
    );
    assert!(
        !raised
            .iter()
            .any(|call| matches!(call, SceneCall::AlwaysRun(_) | SceneCall::AgentUpdate(_))),
        "and neither of them went out ahead of it"
    );
    assert!(
        state.always_run.is_some() && state.pending_update.is_some(),
        "and the hold is on the two viewer posts, not on the region's own"
    );
    refuse_run.store(false, Ordering::Relaxed);
    state.maintain(&io).await.unwrap();
    let drained = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        drained.len(),
        4,
        "the hop's departure, the crossing word already posted, and the two waits draining behind it: {drained:?}"
    );
    assert!(matches!(drained[1], SceneCall::InTransit(true)));
    assert!(matches!(drained[2], SceneCall::AlwaysRun(true)));
    assert!(
        matches!(
            &drained[3],
            SceneCall::AgentUpdate(update) if update.sequence == 5 && update.in_transit
        ),
        "and the update lands behind the always-run it was held for, carrying the word the hop raised and not the one its packet was stamped with"
    );
}

/// A movement update the viewer sends inside the transfer window is dropped, and
/// the crossing's own two notifications still go out (Q511c).
///
/// The pin takes the drop off the presence at the moment it handles the update:
/// `LLClientView.HandleAgentUpdate` returns on `SceneAgent.IsInTransit`
/// (`LLClientView.cs` 8833-8845 at Pin10 `7dbaf74dd6`), so a packet that arrives
/// while the avatar is on its way to another region is never handled and the
/// movement waits for the next update the viewer sends after the crossing.
/// Holding that update instead and posting it when the transfer settles lands it
/// *behind* the crossing it arrived during: the word the frame's guard reads is
/// the circuit's at post time, the settle has cleared it, and the movement takes
/// effect after a transfer that may have failed. The pin's own failure exit sends
/// `SendTeleportFailed` and clears `IsInTransit` on the next line
/// (`EntityTransferModule.cs` 1102-1103), so a held update posts behind both.
///
/// The two notifications are the region's own and not the viewer's, so they go
/// out whatever the movement does: the raise at the hop's start and the clear at
/// the settle, the second covering a transfer that ends without one.
#[tokio::test]
async fn a_movement_update_received_during_a_crossing_is_discarded() {
    let expect = identity(Uuid::from_u128(1));
    let hop = crate::source_hop::SourceHop::new(|_request, _out| Box::pin(async {}));
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            source_hop: Some(hop),
            ..ArrivalConfig::default()
        },
    );
    state.peer = Some(peer());
    let refuse_run = Arc::new(AtomicBool::new(true));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, refuse) = (Arc::clone(&seen), Arc::clone(&refuse_run));
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if matches!(call, SceneCall::AlwaysRun(_)) && refuse.load(Ordering::Relaxed) {
            return Err(crate::circuit::SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    // The always-run hold is what keeps an update off the frame past the hop.
    // Without it the update would post where it arrived and this case would be
    // about a post that is never held.
    let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
    run.agent_data.agent_id = expect.agent_id;
    run.agent_data.session_id = expect.session_id;
    run.agent_data.always_run = true;
    let bytes = wire(&run, 4, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(state.always_run.is_some(), "the always-run is held");

    // The transfer starts and the frame hears the raise at once.
    let region = state.arrival.teleport.clone().unwrap();
    state.begin_hop_for(
        &expect,
        256,
        [10.0, 10.0, 30.0],
        [1.0, 0.0, 0.0],
        crate::teleport::VIA_LOCATION,
        peer(),
        &region,
    );
    assert!(state.in_transit, "the circuit carries the hop");

    // Sequence 5 arrives inside the transfer window, behind that hold.
    let mut message = ferroan_protocol::msgs::AgentUpdate::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 5, &[]);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();

    // The transfer settles however it ended, and the hold is released.
    state.apply_hop(&io, HopCommand::Settle).await.unwrap();
    assert!(!state.in_transit, "and the circuit's copy is cleared");
    refuse_run.store(false, Ordering::Relaxed);
    state.maintain(&io).await.unwrap();

    let drained = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    let landed = drained
        .iter()
        .filter_map(|call| match call {
            SceneCall::AgentUpdate(update) if update.sequence == 5 => Some(update.in_transit),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        landed.is_empty(),
        "the frame never receives sequence 5, which arrived during the crossing; it landed \
         carrying the crossing word {landed:?}: {drained:?}"
    );
    assert!(
        state.pending_update.is_none(),
        "and the drop is at receipt, not a hold the settle later drains"
    );
    assert!(
        drained
            .iter()
            .any(|call| matches!(call, SceneCall::InTransit(true))),
        "and the raise still goes out, the region's own and not the viewer's: {drained:?}"
    );
    assert!(
        drained
            .iter()
            .any(|call| matches!(call, SceneCall::InTransit(false))),
        "and so does the clear the settle posts: {drained:?}"
    );
}

#[tokio::test]
async fn a_refused_update_is_held_and_posted_by_maintenance() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        assert!(matches!(call, SceneCall::AgentUpdate(_)));
        if counted.fetch_add(1, Ordering::Relaxed) == 0 {
            Err(crate::circuit::SceneRefused).into()
        } else {
            Ok(SceneReply::Applied).into()
        }
    }));
    let mut message = ferroan_protocol::msgs::AgentUpdate::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    let bytes = wire(&message, 4, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(state.pending_update.is_some());
    state.maintain(&io).await.unwrap();
    assert!(state.pending_update.is_none());
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn a_refused_always_run_is_sent_again_by_maintenance() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        assert!(matches!(call, SceneCall::AlwaysRun(true)));
        // The first post is refused, the second is taken.
        if counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
            Err(crate::circuit::SceneRefused).into()
        } else {
            Ok(SceneReply::Applied).into()
        }
    }));
    let mut run = ferroan_protocol::msgs::SetAlwaysRun::default();
    run.agent_data.agent_id = expect.agent_id;
    run.agent_data.session_id = expect.session_id;
    run.agent_data.always_run = true;
    let bytes = wire(&run, 4, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(state.always_run.is_some());
    state.maintain(&io).await.unwrap();
    assert!(state.always_run.is_none());
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
}

/// Every channel asks the scene, because the pin raises the script engine's
/// event before it returns on a channel the avatars do not hear:
/// `ChatModule.OnChatFromClient` triggers at 164 and returns at 167, at Pin10.
/// So a listen on a private channel is served, the count grows on every channel
/// and not on channel 0 alone. The viewer fan-out keeps the gate of its own
/// inside `ChatAudience::publish`, which
/// `typing_has_no_distance_cap_and_other_channels_are_dropped` in `chat.rs`
/// pins on that function — not the typed-chat cases, which pin
/// `deliver_object_chat`. The case below pins the same gate on this path, with
/// a seat that holds a pose. Q836 (P4.F3.3a) removed the circuit's gate.
#[tokio::test]
async fn every_chat_channel_asks_the_scene_so_a_script_hears_it() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    state.login_scene = Some(Arc::new(move |_agent, _call| {
        counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(SceneReply::Places(HashMap::new())).into()
    }));
    let io = FakeIo::default();
    for (channel, sequence, expected_calls) in [(5, 4, 1), (0, 5, 2), (i32::MAX, 6, 3)] {
        let mut message = ChatFromViewer::default();
        message.agent_data.agent_id = expect.agent_id;
        message.agent_data.session_id = expect.session_id;
        message.chat_data.channel = channel;
        message.chat_data.type_ = 1;
        message.chat_data.message = ferroan_protocol::str_field("hello");
        let bytes = wire(&message, sequence, &[]);
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&bytes).unwrap(),
                bytes.len(),
            )
            .await
            .unwrap();
        let asked = calls.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            asked, expected_calls,
            "the scene was asked {asked} times after the chat on channel {channel}"
        );
    }
}

/// `HandlerScriptDialogReply` (Q368, `LLClientView.cs` 9107–9124 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): a script dialog reply becomes
/// one client chat line typed `Region` (`ChatTypeEnum.cs` 39), carrying the
/// label the viewer pressed and the channel the dialog asked for, and it reaches
/// the same entry the viewer's own chat does. `Region` carries no distance cap —
/// `TrySendChatMessage`'s type switch (429–443) leaves it on its
/// `default: maxDistSQ = -1f` arm — so a reply is a line every seated viewer
/// hears, which is what the pin's own comment on 9113 says. The line and the
/// trigger the pin raises above it are one post, Q836's `SceneCall::ViewerChat`:
/// it carries the channel, the label and the type to the frame, which runs the
/// region's registrations over them and answers with the poses the fan-out needs.
#[tokio::test]
async fn a_script_dialog_reply_is_client_chat_on_its_own_channel() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&posted);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        recorded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Places(HashMap::from([(
            expect.agent_id,
            [128.0, 128.0, 23.0],
        )])))
        .into()
    }));
    let mut reply = ScriptDialogReply::default();
    reply.agent_data.agent_id = expect.agent_id;
    reply.agent_data.session_id = expect.session_id;
    reply.data.object_id = Uuid::from_u128(11);
    reply.data.chat_channel = 0;
    reply.data.button_index = 1;
    reply.data.button_label = ferroan_protocol::str_field("Two");
    let bytes = wire(&reply, 4, &[]);
    state
        .handle(
            &FakeIo::default(),
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    // The one `OnChatFromClient` reaches the scene as one post, Q836's: the
    // frame runs the region's registrations over the line and answers with the
    // poses the fan-out behind the gate (167) needs, so the trigger (164) is
    // served before the avatars rather than after them.
    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        1,
        "a dialog reply posts the line once: {calls:#?}"
    );
    let SceneCall::ViewerChat(chat, ids) = &calls[0] else {
        panic!(
            "the reply did not reach the frame's listens: it posted {:#?}",
            calls[0]
        );
    };
    assert_eq!(
        chat.kind, REGION_CHAT_TYPE,
        "the reply is not typed the way 9118 types it"
    );
    assert_eq!(
        chat.speaker, expect.agent_id,
        "the reply has another speaker than the circuit"
    );
    assert_eq!(
        chat.channel, 0,
        "the line carries another channel than the packet's"
    );
    assert_eq!(
        chat.message, "Two",
        "the line does not carry the label the viewer pressed"
    );
    assert_eq!(
        chat.name, "Test User",
        "the line does not carry the seat's name"
    );
    assert!(
        ids.contains(&expect.agent_id),
        "the pose query does not ask for the speaking seat: {ids:?}"
    );
    let crate::chat::ViewerBound::Chat(said) = state.chat.as_mut().unwrap().rx.try_recv().unwrap()
    else {
        panic!("a dialog reply on channel 0 did not become a chat line");
    };
    assert_eq!(
        said.chat_data.chat_type, REGION_CHAT_TYPE,
        "the reply is not typed the way 9118 types it"
    );
    assert_eq!(REGION_CHAT_TYPE, 7, "ChatTypeEnum.cs 39");
    assert_eq!(
        said.chat_data.source_id, expect.agent_id,
        "the reply has another speaker"
    );
    assert_eq!(
        said.chat_data.owner_id, expect.agent_id,
        "the line has another owner"
    );
    assert_eq!(
        ferroan_protocol::field_str(&said.chat_data.from_name),
        "Test User",
        "the line does not carry the seat's name"
    );
    assert_eq!(
        ferroan_protocol::field_str(&said.chat_data.message),
        "Two",
        "the line does not carry the label the viewer pressed"
    );
    assert_eq!(
        said.chat_data.position.to_array(),
        [128.0, 128.0, 23.0],
        "the line does not carry the speaker's pose"
    );
    // `chat_packet`'s own two constants: an agent source, audible in full.
    assert_eq!(
        said.chat_data.source_type, 1,
        "the line is not from an agent"
    );
    assert_eq!(said.chat_data.audible, 1, "the line is not audible in full");
}

/// The pin runs the listen trigger (`ChatModule.OnChatFromClient` 164) *before*
/// its channel gate (166–167), so a dialog reply on a private channel still
/// reaches the entry and only its fan-out is refused. That half is proved here:
/// the reply reaches the scene as `SceneCall::ViewerChat` on the packet's own
/// channel — the post the frame's listen manager waits on, and the reason a
/// private dialog channel is not a dead end — while no seat hears the line. The
/// viewer's own chat on a private channel is Q836's claim, and
/// `a_seated_viewer_hears_channel_zero_and_nothing_on_a_private_channel` carries
/// it, so this test does not repeat it.
#[tokio::test]
async fn a_dialog_reply_on_a_private_channel_reaches_the_entry_and_no_viewer() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&posted);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        recorded
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Places(HashMap::from([(
            expect.agent_id,
            [128.0, 128.0, 23.0],
        )])))
        .into()
    }));
    let mut reply = ScriptDialogReply::default();
    reply.agent_data.agent_id = expect.agent_id;
    reply.agent_data.session_id = expect.session_id;
    reply.data.chat_channel = 3;
    reply.data.button_label = ferroan_protocol::str_field("Two");
    let bytes = wire(&reply, 4, &[]);
    state
        .handle(
            &FakeIo::default(),
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        1,
        "a reply on a private channel posts the line once: {calls:#?}"
    );
    assert!(
        matches!(
            &calls[0],
            SceneCall::ViewerChat(line, _)
                if line.channel == 3 && line.message == "Two" && line.kind == REGION_CHAT_TYPE
        ),
        "the line is not the private channel's reply: {:#?}",
        calls[0]
    );
    assert!(
        matches!(
            state.chat.as_mut().unwrap().rx.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a reply on a private channel was fanned out to a seat"
    );
}

/// `NeedValidateIDs` — 191 is registered with `true` (`LLClientView.cs` 8545)
/// and its `AgentData` carries both ids — drops a reply whose agent or session
/// is not this circuit's before the handler runs, so a reply from another
/// circuit never reaches the chat entry.
#[tokio::test]
async fn a_dialog_reply_from_another_circuit_is_dropped() {
    let expect = identity(Uuid::from_u128(1));
    // `identity` seats session 2, so the stranger has to be neither id.
    let stranger = Uuid::from_u128(3);
    for (agent, session) in [(stranger, expect.session_id), (expect.agent_id, stranger)] {
        let mut state = State::new(captured_config(), ArrivalConfig::default());
        state.peer = Some(peer());
        let chat = RegionChat::new();
        state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        state.login_scene = Some(Arc::new(move |_agent, _call| {
            counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(SceneReply::Places(HashMap::new())).into()
        }));
        let mut reply = ScriptDialogReply::default();
        reply.agent_data.agent_id = agent;
        reply.agent_data.session_id = session;
        reply.data.chat_channel = 0;
        reply.data.button_label = ferroan_protocol::str_field("Two");
        let bytes = wire(&reply, 4, &[]);
        assert!(
            !state
                .handle(
                    &FakeIo::default(),
                    peer(),
                    &expect,
                    &parse_packet(&bytes).unwrap(),
                    bytes.len(),
                )
                .await
                .unwrap(),
            "a 191 from another circuit was served"
        );
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "a 191 from another circuit reached the chat entry"
        );
        assert!(
            matches!(
                state.chat.as_mut().unwrap().rx.try_recv(),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty)
            ),
            "a 191 from another circuit became a chat line"
        );
    }
}

/// The seat here holds a pose, so the fan-out is live on this path and the
/// channel gate inside `ChatAudience::publish` is the only thing that can
/// silence the private line: channel 5 asks the scene and tells the seat
/// nothing, and channel 0 asks it again and the seat hears the say. That is the
/// pin's own order and not two rules — `ChatModule.OnChatFromClient` triggers
/// the engine at 164 and returns at 167 before `DeliverChatToAvatars` serves
/// the presences at 185 — and the fan-out the seat's queue stands in for is
/// `TrySendChatMessage` (418-462 at Pin10), whose range test the speaker's own
/// zero distance passes, so the speaker hears its channel-0 line.
#[tokio::test]
async fn a_seated_viewer_hears_channel_zero_and_nothing_on_a_private_channel() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let speaker = expect.agent_id;
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    state.login_scene = Some(Arc::new(move |_agent, _call| {
        counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // The speaker's own pose, so a line that reaches `publish`'s fan-out is
        // delivered and the silence on the private channel is the gate's.
        Ok(SceneReply::Places(HashMap::from([(speaker, [0.0; 3])]))).into()
    }));
    let io = FakeIo::default();
    let speak = |channel: i32, sequence: u32| {
        let mut message = ChatFromViewer::default();
        message.agent_data.agent_id = expect.agent_id;
        message.agent_data.session_id = expect.session_id;
        message.chat_data.channel = channel;
        // Say, at the pin's own number (`ChatTypeEnum.cs` 30-42: Say 1).
        message.chat_data.type_ = 1;
        message.chat_data.message = ferroan_protocol::str_field("hello");
        wire(&message, sequence, &[])
    };

    // A private channel: the scene is asked, and no seat is told.
    let bytes = speak(5, 4);
    handle_packet(&mut state, &io, &expect, &bytes).await;
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::Relaxed),
        1,
        "a private channel still asks the scene, so a listen on it is served"
    );
    assert!(
        matches!(
            state.chat.as_mut().unwrap().rx.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ),
        "a private channel reaches no seat"
    );

    // Channel 0 through the same seat and the same pose: the say arrives, so
    // the silence above is the gate's and not a missing pose or a dead path.
    let bytes = speak(0, 5);
    handle_packet(&mut state, &io, &expect, &bytes).await;
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
    let crate::chat::ViewerBound::Chat(said) = state.chat.as_mut().unwrap().rx.try_recv().unwrap()
    else {
        panic!("channel 0 queued something other than a chat");
    };
    assert_eq!(said.chat_data.source_id, expect.agent_id);
    assert_eq!(said.chat_data.chat_type, 1);
    assert_eq!(
        ferroan_protocol::field_str(&said.chat_data.message),
        "hello"
    );
}

#[tokio::test]
async fn a_viewer_connecting_during_the_pose_lookup_does_not_hear_the_line() {
    let expect = identity(Uuid::from_u128(1));
    let late_id = Uuid::from_u128(2);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let chat = RegionChat::new();
    state.chat = Some(chat.seat(expect.agent_id, "Test User".into()));
    let late = Arc::new(Mutex::new(None));
    let (hub, slot) = (chat.clone(), Arc::clone(&late));
    state.login_scene = Some(Arc::new(move |_agent, _call| {
        *slot.lock().unwrap() = Some(hub.seat(late_id, "Chat Bot".into()));
        Ok(SceneReply::Places(HashMap::from([
            (expect.agent_id, [0.0; 3]),
            (late_id, [0.0; 3]),
        ])))
        .into()
    }));
    let mut message = ChatFromViewer::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.chat_data.type_ = 1;
    message.chat_data.message = ferroan_protocol::str_field("before connect");
    let bytes = wire(&message, 4, &[]);
    state
        .handle(
            &FakeIo::default(),
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    let mut seat = late.lock().unwrap().take().unwrap();
    assert!(matches!(
        seat.rx.try_recv(),
        Err(tokio::sync::mpsc::error::TryRecvError::Empty)
    ));
}

fn logout(expect: CircuitExpect, acks: &[u32]) -> Vec<u8> {
    let mut message = LogoutRequest::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    wire(&message, 2, acks)
}

#[tokio::test]
async fn initial_ack_and_configured_handshake_match_csharp_datagrams() {
    let io = FakeIo::default();
    let config = captured_config();
    let expect = identity(config.estate_owner);
    let mut state = State::new(config, ArrivalConfig::default());
    let request = use_circuit(expect);
    assert!(
        !state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&request).unwrap(),
                request.len()
            )
            .await
            .unwrap()
    );
    let sent = io.sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], IMMEDIATE_ACK);
    assert_eq!(sent[1], HANDSHAKE);
    assert_eq!(state.sequence.peek(), 2);
    assert!(state.unacked.contains(1));
}

#[tokio::test]
async fn queued_ack_matches_csharp_bytes_and_consumes_a_sequence() {
    let (state, io) = drive_captured_inbound(false).await;
    let sent = io.sent.lock().unwrap();
    let actual = sent.last().unwrap();
    captured_wire_except_scene_sequence(actual, ESTABLISHED_ACK);
    assert_eq!(parse_packet(actual).unwrap().sequence, 3);
    assert_eq!(state.sequence.peek(), 4);
    assert!(state.pending_acks.is_empty());
    assert!(state.unacked.is_empty());
}

fn captured_wire_except_scene_sequence(actual: &[u8], captured: &[u8]) {
    // C# emits terrain/appearance/world packets that this login-only region
    // does not yet produce. Compare every captured wire byte except the four
    // outbound sequence bytes, whose allocation is asserted from driven flow.
    assert_eq!(actual.len(), captured.len());
    assert_eq!(actual[..1], captured[..1]);
    assert_eq!(actual[5..], captured[5..]);
}

fn captured_circuit() -> Vec<ferroan_capture::Record> {
    ferroan_capture::read_capture(include_bytes!("../../../fixtures/circuit/sequence.cap")).unwrap()
}

async fn drive_captured_inbound(through_logout: bool) -> (State, FakeIo) {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    for record in captured_circuit() {
        let packet = parse_packet(&record.bytes).unwrap();
        if record.kind == ferroan_capture::Kind::UdpIn {
            if state
                .handle(&io, peer(), &expect, &packet, record.bytes.len())
                .await
                .unwrap()
            {
                assert!(through_logout);
                return (state, io);
            }
        } else if packet.id == PacketAck::ID && packet.sequence != 0 {
            // C# flushes this batch at the recorded point in the exchange.
            // Every queued ID must come from the captured incoming packets.
            state.flush_acks(&io, peer()).await.unwrap();
            if !through_logout {
                return (state, io);
            }
        }
    }
    panic!("capture lacks the requested established ACK/logout boundary");
}

#[tokio::test]
async fn logout_send_path_matches_csharp_bytes_and_finishes_without_ack() {
    let expect = identity(Uuid::from_u128(1));
    let (state, io) = drive_captured_inbound(true).await;
    {
        let sent = io.sent.lock().unwrap();
        let actual = sent.last().unwrap();
        captured_wire_except_scene_sequence(actual, LOGOUT);
        assert_eq!(parse_packet(actual).unwrap().sequence, 4);
        assert_eq!(state.sequence.peek(), 5);
        assert!(state.unacked.contains(4));
        assert!(sent.iter().all(|bytes| {
            let id = parse_packet(bytes).unwrap().id;
            id != ferroan_protocol::msgs::KickUser::ID
                && id != ferroan_protocol::msgs::DisableSimulator::ID
        }));
    }

    // With no incoming ACK at all, the real serving loop must still complete.
    let io = FakeIo::default();
    for record in captured_circuit()
        .into_iter()
        .filter(|record| record.kind == ferroan_capture::Kind::UdpIn)
    {
        let logout = parse_packet(&record.bytes).unwrap().id == LogoutRequest::ID;
        io.incoming.lock().unwrap().push_back(Ok(record.bytes));
        if logout {
            break;
        }
    }
    tokio::time::timeout(
        Duration::from_secs(1),
        serve_socket(
            &io,
            expect,
            captured_config(),
            ArrivalConfig::default(),
            crate::CircuitTiming::default(),
        ),
    )
    .await
    .expect("logout must not wait for an ACK")
    .unwrap();
    assert!(io.incoming.lock().unwrap().is_empty());
    let sent = io.sent.lock().unwrap();
    assert!(
        sent.iter()
            .any(|bytes| parse_packet(bytes).unwrap().id == LogoutReply::ID)
    );
    assert!(sent.iter().all(|bytes| {
        let id = parse_packet(bytes).unwrap().id;
        id != ferroan_protocol::msgs::KickUser::ID
            && id != ferroan_protocol::msgs::DisableSimulator::ID
    }));
}

#[test]
fn captured_disable_simulator_is_the_csharp_constructor_datagram() {
    let packet = parse_packet(include_bytes!(
        "../../../fixtures/circuit/disable-simulator.bin"
    ))
    .unwrap();
    assert_eq!(packet.id, ferroan_protocol::msgs::DisableSimulator::ID);
    assert_eq!(packet.flags, ferroan_protocol::PacketFlags::RELIABLE);
    assert_eq!(packet.sequence, 0);
    assert!(packet.body.is_empty());
}

#[test]
fn captured_kick_is_a_shutdown_notice_not_the_ordinary_logout_tail() {
    let kick = parse_packet(include_bytes!(
        "../../../fixtures/circuit/shutdown-kick-8583218.bin"
    ))
    .unwrap()
    .decode::<ferroan_protocol::msgs::KickUser>()
    .unwrap();
    assert_eq!(kick.user_info.reason, b"The simulator is going down.\0");
    // Scene.Close emits this exact notice during simulator shutdown. Ordinary
    // Scene.CloseAgent(false) does not call Kick; KillObject needs the avatar
    // LocalId/scene broadcast path planned in P2.0f.
}

#[tokio::test]
async fn receive_and_send_peer_errors_do_not_end_the_circuit() {
    let expect = identity(Uuid::from_u128(1));
    let io = FakeIo::default();
    io.incoming.lock().unwrap().extend([
        Err(io::ErrorKind::ConnectionReset),
        Err(io::ErrorKind::ConnectionRefused),
        Ok(use_circuit(expect)),
        Ok(logout(expect, &[])),
    ]);
    // Both the immediate ACK and reliable handshake fail. The authorized
    // circuit must remain available to receive logout and send its reply.
    io.send_errors.lock().unwrap().extend([
        Some(io::ErrorKind::ConnectionReset),
        Some(io::ErrorKind::ConnectionRefused),
    ]);
    serve_socket(
        &io,
        expect,
        captured_config(),
        ArrivalConfig::default(),
        crate::CircuitTiming::default(),
    )
    .await
    .unwrap();
    let sent = io.sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    let reply = parse_packet(&sent[0]).unwrap();
    assert_eq!(reply.id, LogoutReply::ID);
    assert!(reply.reliable());
}

#[tokio::test]
async fn failed_reliable_send_is_retained_and_retried() {
    let io = FakeIo::default();
    io.send_errors
        .lock()
        .unwrap()
        .extend([None, Some(io::ErrorKind::ConnectionRefused)]);
    let config = captured_config();
    let expect = identity(config.estate_owner);
    let mut state = State::new(config, ArrivalConfig::default());
    let request = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    assert!(state.unacked.contains(1));
    assert_eq!(
        io.sent.lock().unwrap().len(),
        1,
        "only the ACK reached its peer"
    );
    tokio::time::sleep(RESEND_AFTER + Duration::from_millis(10)).await;
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    let mut expected_resend = HANDSHAKE.to_vec();
    expected_resend[0] |= ferroan_protocol::PacketFlags::RESENT;
    assert_eq!(sent[1], expected_resend);
    let resent = parse_packet(&sent[1]).unwrap();
    assert_eq!(resent.id, ferroan_protocol::msgs::RegionHandshake::ID);
    assert_eq!(resent.sequence, 1);
    assert!(resent.resent());
    assert!(state.unacked.contains(1));
}

#[tokio::test]
async fn wrong_agent_or_session_cannot_acknowledge_the_window() {
    let io = FakeIo::default();
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let request = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&request).unwrap(),
            request.len(),
        )
        .await
        .unwrap();
    assert!(state.unacked.contains(1));
    for wrong in [
        CircuitExpect {
            agent_id: Uuid::from_u128(99),
            ..expect
        },
        CircuitExpect {
            session_id: Uuid::from_u128(99),
            ..expect
        },
    ] {
        let request = logout(wrong, &[1]);
        assert!(
            !state
                .handle(
                    &io,
                    peer(),
                    &expect,
                    &parse_packet(&request).unwrap(),
                    request.len()
                )
                .await
                .unwrap()
        );
        assert!(state.unacked.contains(1));
        assert!(state.pending_acks.is_empty());
    }
    assert_eq!(io.sent.lock().unwrap().len(), 2);
    let request = logout(expect, &[1]);
    assert!(
        state
            .handle(
                &io,
                peer(),
                &expect,
                &parse_packet(&request).unwrap(),
                request.len()
            )
            .await
            .unwrap()
    );
    assert!(!state.unacked.contains(1));
}

#[tokio::test]
async fn login_arrival_reads_the_pose_back_from_the_scene() {
    let expect = identity(Uuid::from_u128(7));
    let config = ArrivalConfig {
        position: [10.0, 20.0, 30.0],
        avatar: Some(crate::AvatarWire::standing(
            expect.agent_id,
            1,
            "Test",
            "User",
        )),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let io = Arc::new(FakeIo::default());
    let during = Arc::clone(&io);
    let order = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&order);
    state.login_scene = Some(Arc::new(move |agent, call| {
        // The fresh login is the arrival, then the parcel element. No
        // separate pose and release. The parcel call runs after
        // AgentMovementComplete is already on the socket.
        let mut steps = seen.lock().unwrap();
        match call {
            SceneCall::Arrive(pose, look_at) => {
                assert!(steps.is_empty(), "{steps:?}");
                assert!(during.sent.lock().unwrap().is_empty());
                steps.push("arrive");
                assert_eq!(agent, expect.agent_id);
                assert_eq!(look_at, [0.99, 0.042, 0.0]);
                assert_eq!(pose.position, [10.0, 20.0, 30.0]);
                assert_eq!(pose.rotation, LOGIN_ROTATION);
                assert_eq!(pose.velocity, [0.0, 0.0, 0.0]);
                assert_eq!(pose.control_flags, 0);
                assert_eq!(pose.draw_distance, LOGIN_DRAW_DISTANCE);
                let mut stored = pose;
                stored.position[2] = 41.5;
                Ok(SceneReply::Pose(stored)).into()
            }
            SceneCall::InitialLand => {
                assert_eq!(steps.as_slice(), ["arrive"]);
                steps.push("land");
                drop(steps);
                let sent = during.sent.lock().unwrap();
                assert!(
                    sent.iter().any(|bytes| {
                        parse_packet(bytes).ok().is_some_and(|packet| {
                            packet.id == ferroan_protocol::msgs::AgentMovementComplete::ID
                        })
                    }),
                    "AgentMovementComplete is already sent"
                );
                Ok(SceneReply::Applied).into()
            }
            _ => Err(crate::circuit::SceneRefused).into(),
        }
    }));
    state
        .send_arrival(io.as_ref(), peer(), &expect)
        .await
        .unwrap();
    assert_eq!(order.lock().unwrap().as_slice(), ["arrive", "land"]);
    release_throttled(&mut state, &io).await;
    assert_eq!(state.arrival.position, [10.0, 20.0, 30.0]);
    let sent = io.sent.lock().unwrap();
    let mut movement_z = None;
    let mut avatar_z = None;
    for bytes in sent.iter() {
        let packet = parse_packet(bytes).unwrap();
        if packet.id == ferroan_protocol::msgs::AgentMovementComplete::ID {
            let message = packet
                .decode::<ferroan_protocol::msgs::AgentMovementComplete>()
                .unwrap();
            movement_z = Some(message.data.position.z);
        }
        if packet.id == ferroan_protocol::msgs::ObjectUpdate::ID {
            let message = packet
                .decode::<ferroan_protocol::msgs::ObjectUpdate>()
                .unwrap();
            if let Some(object) = message
                .object_data
                .iter()
                .find(|object| object.p_code == 47)
            {
                let z = f32::from_le_bytes([
                    object.object_data[24],
                    object.object_data[25],
                    object.object_data[26],
                    object.object_data[27],
                ]);
                avatar_z = Some(z);
            }
        }
    }
    assert_eq!(movement_z, Some(41.5));
    assert_eq!(avatar_z, Some(41.5));
}

/// Ready viewer updates and the budgets supplied by the circuit.
#[derive(Default)]
struct BlockFeed {
    full: Mutex<Option<ferroan_protocol::msgs::object_update::ObjectData>>,
    blocks: Mutex<Vec<[u8; crate::AVATAR_TERSE_LEN]>>,
    materials: Mutex<Vec<Vec<u8>>>,
    probes: Mutex<Vec<(u32, u32, u32)>>,
    budgets: Mutex<Vec<i32>>,
    packets: Mutex<Vec<crate::AvatarPacket>>,
}

impl crate::EntityUpdates for BlockFeed {
    fn has_updates(&self) -> bool {
        !self.blocks.lock().unwrap().is_empty()
            || self.full.lock().unwrap().is_some()
            || !self.materials.lock().unwrap().is_empty()
            || !self.probes.lock().unwrap().is_empty()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        self.budgets.lock().unwrap().push(batch.budget());
        {
            let mut probes = self.probes.lock().unwrap();
            while !probes.is_empty() && batch.accepts(true) {
                let (id, crc, flags) = probes.remove(0);
                batch.push_probe(id, crc, flags);
            }
        }
        let mut blocks = self.blocks.lock().unwrap();
        while batch.has_room() && !blocks.is_empty() {
            batch.push_terse(&blocks.remove(0));
        }
        if batch.has_room()
            && let Some(full) = self.full.lock().unwrap().take()
        {
            batch.push_full(&full, None);
            for body in self.materials.lock().unwrap().drain(..) {
                batch.push_material(body);
            }
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<crate::AvatarPacket> {
        let mut packets = self.packets.lock().unwrap();
        let count = max.min(packets.len());
        packets.drain(..count).collect()
    }
}

/// The material body is the Pin8 datagram after its 6-byte header.
fn captured_material_payload() -> Vec<u8> {
    let bytes = include_bytes!("../../../fixtures/material-overrides/control.cap");
    let records = ferroan_capture::read_capture(bytes).unwrap();
    assert_eq!(records.len(), 1);
    let datagram = &records[0].bytes;
    let packet = parse_packet(datagram).unwrap();
    assert!(packet.reliable());
    assert!(!packet.resent());
    assert_eq!(packet.flags & ferroan_protocol::PacketFlags::ZEROCODED, 0);
    assert!(packet.acks.is_empty());
    datagram[ferroan_protocol::packet::HEADER_SIZE..].to_vec()
}

fn pin8_material_faces() -> [crate::Face<'static>; 2] {
    [
        crate::Face {
            te_index: 0,
            data: "{'bc':[r1,r0,r0,r1]}",
        },
        crate::Face {
            te_index: 2,
            data: "{'ds':1}",
        },
    ]
}

#[test]
fn the_encoder_matches_the_pin8_material_body() {
    let faces = pin8_material_faces();
    assert_eq!(
        crate::material_packet(1, 9, Some(&faces)).unwrap(),
        captured_material_payload()
    );
}

/// A full update, a terse block and the captured material body stay queued,
/// reliable, in that order. The material body is plain. Flipping its reliable
/// flag or its coding changes this result.
#[tokio::test]
async fn a_queued_material_payload_is_reliable_plain_and_follows_full_and_terse() {
    use ferroan_protocol::msgs::{
        GenericStreamingMessage, ImprovedTerseObjectUpdate, ObjectUpdate,
    };

    let faces = pin8_material_faces();
    let captured = crate::material_packet(1, 9, Some(&faces)).unwrap();
    assert_eq!(captured, captured_material_payload());
    let source = Arc::new(BlockFeed::default());
    *source.full.lock().unwrap() = Some(ferroan_protocol::msgs::object_update::ObjectData {
        id: 1,
        ..Default::default()
    });
    let mut block = [0u8; crate::AVATAR_TERSE_LEN];
    block[0..4].copy_from_slice(&1u32.to_le_bytes());
    source.blocks.lock().unwrap().push(block);
    source.materials.lock().unwrap().push(captured.clone());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();
    let ids: Vec<_> = state
        .pending_task
        .iter()
        .map(|payload| ferroan_protocol::MsgId::decode(&payload.bytes).unwrap().0)
        .collect();
    let material = ids
        .iter()
        .rposition(|id| *id == GenericStreamingMessage::ID)
        .unwrap();
    let terse = ids
        .iter()
        .rposition(|id| *id == ImprovedTerseObjectUpdate::ID)
        .unwrap();
    assert_eq!(material, ids.len() - 1);
    assert!(terse < material);
    assert!(!ids[..terse].is_empty());
    assert!(ids[..terse].iter().all(|id| *id == ObjectUpdate::ID));
    assert!(
        ids[terse..material]
            .iter()
            .all(|id| *id == ImprovedTerseObjectUpdate::ID)
    );
    for (index, payload) in state.pending_task.iter().enumerate() {
        assert!(payload.reliable);
        let coding = if index < terse {
            Coding::Preencoded
        } else if index < material {
            Coding::Zero
        } else {
            Coding::Plain
        };
        assert!(payload.coding == coding);
    }
    assert_eq!(state.pending_task.back().unwrap().bytes, captured);
}

/// Q572: the `HealthMessage` the heal tick, `setHealthWithUpdate` and the damage
/// door send leaves the task outbox as the pinned capture's packet.
///
/// `fixtures/oracle/packet/HealthMessage.bin` is the OpenMetaverse oracle's
/// datagram for the template's `HealthMessage Low 138 Trusted Zerocoded`
/// (`message_template.msg` 2905), and `LLClientView.SendHealth`
/// (`LLClientView.cs` 3439–3445) writes it through `OutPacket` on the task
/// category. The capture's header is reliable, sequence 0 and unencoded: the
/// template declares the message zerocoded and the send path keeps the plain
/// form when the coded one is not shorter, which for one float it is not.
/// `crates/ferroan-protocol/tests/oracle_fixtures.rs` already re-encodes the
/// capture through the generated struct, so what this covers is the half that
/// file cannot reach — the arm of `take_avatar_packets` that builds the message
/// from the `f32` the frame queues, and the two payload flags it gives it. An
/// arm that cleared `reliable` the way `Coarse` and `SimStats` do, or that
/// carried `Coding::Plain`, or that hardcoded the capture's health instead of
/// the number it was handed, fails here.
#[tokio::test]
async fn the_health_packet_leaves_the_outbox_as_the_captured_packet() {
    use ferroan_protocol::Msg;
    use ferroan_protocol::msgs::HealthMessage;

    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/oracle/packet/HealthMessage.bin"
    ))
    .unwrap();
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(packet.id, <HealthMessage as Msg>::ID);
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(138));
    assert!(packet.reliable(), "`OutPacket` writes a reliable packet");
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the send path kept the plain form"
    );

    // The health the capture holds, read back through the generated struct. This
    // is the one number the capture can fix; the second packet is one step past
    // it and is checked against the arm's own encoding.
    let health = HealthMessage::decode(&packet.body)
        .unwrap()
        .health_data
        .health;

    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        // The capture's own number and one step past it. Two is the point: an
        // arm that hardcoded the capture's number would answer the first and
        // hand the second back as the first's bytes.
        packets.push(crate::AvatarPacket::Health(health));
        packets.push(crate::AvatarPacket::Health(health + 1.0));
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(HealthMessage::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both health packets left the outbox");
    // Feed order: `take_avatar_packets` drains the queue front to back and the
    // outbox keeps that order behind what was already there.
    let (first, second) = (&queued[0], &queued[1]);
    for payload in [&queued[0], &queued[1]] {
        assert!(payload.reliable, "`SendHealth` is reliable");
        assert!(
            payload.coding == Coding::Zero,
            "the template declares it zerocoded"
        );
    }
    // The first is the capture's own message number and body, byte for byte past
    // the capture's six-byte header.
    assert_eq!(
        first.bytes,
        bytes[ferroan_protocol::packet::HEADER_SIZE..],
        "the coded part of the capture"
    );

    // The second carries its own number, read back off the wire the way the
    // viewer reads it and compared as bits, so a `-0` against a `0` fails and so
    // does an arm that answered both packets with the capture's number.
    let (_, id_len) = ferroan_protocol::MsgId::decode(&second.bytes).unwrap();
    let stepped = HealthMessage::decode(&second.bytes[id_len..]).unwrap();
    assert_eq!(
        stepped.health_data.health.to_bits(),
        (health + 1.0).to_bits()
    );
    assert_ne!(second.bytes, first.bytes);
}

/// Q621: the resent terrain handshake leaves the outbox with the bytes the
/// login send writes.
///
/// `handshake.rs`'s `region_handshake_matches_the_csharp_capture_byte_for_byte`
/// ties `HandshakeConfig::build` to `fixtures/circuit/region-handshake.bin`
/// through `send_message`, and nothing else checked the other encoder the
/// resend rides: `take_avatar_packets`'s arm, which encodes with
/// `encode_payload` onto the task outbox. The template declares
/// `RegionHandshake Low 148 Trusted Zerocoded` (`message_template.msg` 3101)
/// and the pin's own header is reliable and zero-coded
/// (`LLClientView.cs` 922-928), written with `SendUDPPacket` on the `Unknown`
/// category (1049), so an arm that dropped the packet, left `reliable` off the
/// way `Coarse` and `SimStats` do, carried `Coding::Plain`, or answered the
/// capture's terrain instead of the packet it was handed fails here. The two
/// packets carry different terrain, so an arm that encoded one message twice
/// fails too.
#[tokio::test]
async fn the_terrain_handshake_leaves_the_outbox_with_the_login_bytes() {
    use ferroan_protocol::Msg;

    let capture = HANDSHAKE;
    let packet = parse_packet(capture).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::msgs::RegionHandshake::ID,
        "the capture is the packet this arm encodes"
    );
    assert!(packet.reliable(), "the pin's header is reliable");
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        ferroan_protocol::PacketFlags::ZEROCODED,
        "the pin's header is zero-coded"
    );

    // The message the login send builds for the capture's own viewer, and one
    // carrying terrain no login send can produce: the resend's whole point is
    // that it reads the live settings (934-1010) while the config keeps the
    // startup snapshot.
    let config = captured_config();
    let logged = config.build(true, false);
    let mut written = logged.clone();
    written.region_info.terrain_detail0 = Uuid::from_u128(0x6210);
    written.region_info.terrain_start_height00 = 11.5;
    written.region_info.terrain_height_range11 = 4000.0;

    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::RegionHandshake(Box::new(logged)));
        packets.push(crate::AvatarPacket::RegionHandshake(Box::new(written)));
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ferroan_protocol::msgs::RegionHandshake::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both handshakes left the outbox");
    for payload in &queued {
        assert!(payload.reliable, "the pin's header is reliable");
        assert!(
            payload.coding == Coding::Zero,
            "the template declares the message zerocoded"
        );
    }
    // The first, framed the way `send_payload` frames it, is the captured C#
    // datagram byte for byte: the same message the login send writes, by the
    // other encoder. The outbox holds the raw body and the coding flag rather
    // than a datagram, so the comparison goes through the circuit's own `wire`
    // (this file has a differently typed test helper of the same name), the
    // function that actually puts the packet on the socket. That covers the
    // six-byte header as well as the body, so an arm that lost `reliable` or
    // carried `Coding::Plain` fails here and not only on the flag assertions.
    assert_eq!(
        super::wire(queued[0], packet.sequence, true, false),
        capture.to_vec(),
        "the resent handshake on the wire is the captured datagram"
    );
    // The second carries the terrain it was handed, read back off the wire the
    // way the viewer reads it.
    let (_, id_len) = ferroan_protocol::MsgId::decode(&queued[1].bytes).unwrap();
    let decoded =
        ferroan_protocol::msgs::RegionHandshake::decode(&queued[1].bytes[id_len..]).unwrap();
    assert_eq!(decoded.region_info.terrain_detail0, Uuid::from_u128(0x6210));
    assert_eq!(decoded.region_info.terrain_start_height00, 11.5);
    assert_eq!(decoded.region_info.terrain_height_range11, 4000.0);
    assert_ne!(queued[1].bytes, queued[0].bytes);
}

/// Q647: the outbound `SendParcelOverlay` chunk leaves as a `ParcelOverlay`
/// packet — the `take_avatar_packets` arm the client README claims ("the
/// chunk's sequence number and its 1,024 cell bytes"), and the row's one new
/// encode path without a test until now.
///
/// The template declares `ParcelOverlay Low 196 Trusted Zerocoded`
/// (`message_template.msg` 4400), and the pin writes the chunk through
/// `remote_client.SendLandParcelOverlay(byteArray, sequenceID)` on the task
/// category with `LAND_BLOCKS_PER_PACKET = 1024`
/// (`LandManagementModule.cs` 1434-1439). The frame's `send_parcel_overlay`
/// makes the chunks and its test covers their contents scene-side
/// (`a_sound_local_edit_resends_the_overlay_to_every_presence`), and
/// `crates/ferroan-protocol/tests/oracle_fixtures.rs` re-encodes the
/// manifest's `packet/ParcelOverlay.bin` capture — whose three-cell payload
/// cannot carry the pin's chunk size. What this covers is the half neither
/// reaches: the arm that builds the message from the sequence number and the
/// bytes the frame queued. An arm that drops the sequence number, copies a
/// truncated or padded chunk, hardcodes the size, or picks the wrong payload
/// flags fails here; the two chunks carry different sequence numbers and
/// different patterns, so an arm that answered both from one packet fails too.
#[tokio::test]
async fn the_parcel_overlay_chunks_leave_the_outbox_whole() {
    use ferroan_protocol::Msg;

    // The pin's chunk size, with patterns that hold no zero byte in the data
    // itself, so a shifted or truncated copy cannot zero-expand into place.
    let first: Vec<u8> = (0..1024).map(|index| (index % 253 + 1) as u8).collect();
    let second: Vec<u8> = (0..1024)
        .map(|index| ((index * 31 + 17) % 251 + 1) as u8)
        .collect();
    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::ParcelOverlay {
            sequence_id: 2,
            data: first.clone(),
        });
        packets.push(crate::AvatarPacket::ParcelOverlay {
            sequence_id: 9,
            data: second.clone(),
        });
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // Exhaust the task bucket so both chunks stay in the outbox for
    // inspection, the way the health test holds its two packets.
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ferroan_protocol::msgs::ParcelOverlay::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both overlay chunks left the outbox");
    for (payload, sequence, data) in [(&queued[0], 2_i32, &first), (&queued[1], 9_i32, &second)] {
        assert!(
            payload.reliable,
            "`SendLandParcelOverlay` is written reliable"
        );
        assert!(
            payload.coding == Coding::Zero,
            "the template declares ParcelOverlay zerocoded"
        );
        let (id, id_len) = ferroan_protocol::MsgId::decode(&payload.bytes).unwrap();
        assert_eq!(id, ferroan_protocol::msgs::ParcelOverlay::ID, "the id");
        assert_eq!(
            id,
            ferroan_protocol::MsgId::Low(196),
            "the template's number"
        );
        let message =
            ferroan_protocol::msgs::ParcelOverlay::decode(&payload.bytes[id_len..]).unwrap();
        assert_eq!(
            message.parcel_data.sequence_id, sequence,
            "the chunk's own sequence number"
        );
        assert_eq!(
            message.parcel_data.data.len(),
            1024,
            "the pin's 1024-cell chunk"
        );
        assert_eq!(
            message.parcel_data.data, *data,
            "all 1024 cell bytes, in order"
        );
        // The framed datagram fits one UDP packet: the size the throttle
        // charges and `MAX_DATAGRAM` bounds. `encode_payload` refuses anything
        // over the bound, so a chunk that reached here already fit; this pins
        // the arithmetic instead.
        let wire = ferroan_protocol::packet::raw_len(&payload.bytes, true);
        assert!(
            wire <= ferroan_protocol::packet::MAX_DATAGRAM,
            "the chunk's datagram is {wire} bytes"
        );
    }
}

/// The scene's `ForceObjectSelect` (Q705) leaves the circuit zero-coded and
/// reliable on the task outbox with the pin's header: `ResetList` on the packet
/// and the local ids as data blocks, as `SendForceClientSelectObjects`
/// (LLClientView.cs 6920-6962) writes it with the runtime
/// `Header.Zerocoded = true` (6959) the template's "Unencoded" does not carry.
/// The pin never sets `Header.Reliable`, so the reliable bit is the one the
/// pinned assembly constructs; `SendPacketData` tests that bit out of the flag
/// byte to install `ResendUnacked` (LLUDPServer.cs 820-821), and
/// `the_force_object_select_header_is_reliable_like_the_pins` records the bit
/// from the pin's own assembly.
#[tokio::test]
async fn the_force_object_select_packet_leaves_the_outbox_zero_coded() {
    use ferroan_protocol::Msg;
    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::ForceObjectSelect {
            reset_list: true,
            local_ids: vec![100, 101, 250],
        });
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // Exhaust the task bucket so the packet stays in the outbox for inspection.
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ferroan_protocol::msgs::ForceObjectSelect::ID)
        })
        .collect();
    assert_eq!(queued.len(), 1, "the select packet left the outbox");
    let payload = queued[0];
    assert!(
        payload.coding == Coding::Zero,
        "the circuit zero-codes it as the pin's runtime header does"
    );
    // Reliable as well: the pin's three lines never clear the constructed
    // header's reliable bit, and `build_raw` writes `PacketFlags::RELIABLE`
    // from it, the bit `SendPacketData` tests. An unreliable queueing would
    // send the ids without the resend the pin gives them.
    assert!(payload.reliable, "the pin sends it reliable");
    let (id, id_len) = ferroan_protocol::MsgId::decode(&payload.bytes).unwrap();
    assert_eq!(id, ferroan_protocol::msgs::ForceObjectSelect::ID);
    let message =
        ferroan_protocol::msgs::ForceObjectSelect::decode(&payload.bytes[id_len..]).unwrap();
    assert!(
        message.header.reset_list,
        "the packet resets the viewer's list"
    );
    let ids: Vec<u32> = message.data.iter().map(|block| block.local_id).collect();
    assert_eq!(
        ids,
        vec![100, 101, 250],
        "the local ids leave as data blocks"
    );
}

/// The header of the packet `SendForceClientSelectObjects` writes, recorded
/// from the pinned assembly by `cargo xtask parcel-select generate` rather than
/// read off the call site. The pin sets only `_Header.ResetList` (6932, 6937),
/// `Data` (6958) and `Header.Zerocoded` (6959) and never touches
/// `Header.Reliable`, so the reliable bit on the wire is the one
/// `Packet.BuildPacket` constructs — and `LLUDPServer.SendPacketData` decides
/// the packet's fate by testing `MSG_RELIABLE` out of the flag byte, installing
/// `ResendUnacked` when it is set (LLUDPServer.cs 820-821). The packet is never
/// recycled either: `PacketPool.ReturnPacket` pools four types and
/// `ForceObjectSelect` is not one of them, so every `GetPacket` cold-builds and
/// no stale header can arrive (PacketPool.cs 195-231).
///
/// `the_force_object_select_packet_leaves_the_outbox_zero_coded` asserts the
/// same reliable bit on the payload the circuit queues, which `build_raw`
/// writes as `PacketFlags::RELIABLE` — the bit recorded here.
#[test]
fn the_force_object_select_header_is_reliable_like_the_pins() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/parcel-select/observations.json");
    let text = std::fs::read_to_string(&path).expect("the parcel-select fixture");
    let fixture: serde_json::Value =
        serde_json::from_str(&text).expect("the parcel-select fixture is JSON");
    let header = &fixture["header"];
    assert!(
        header["reliableAsBuilt"]
            .as_bool()
            .expect("the recorded reliable bit"),
        "the pinned assembly constructs the packet with the reliable bit set"
    );
    assert!(
        !header["zerocodedAsBuilt"]
            .as_bool()
            .expect("the recorded zero-code bit"),
        "the template is Unencoded; the pin sets the bit at runtime (6959)"
    );
    // The recorded packet is Ferroan's own message: the template declares
    // `ForceObjectSelect Low 205 Trusted Unencoded` under its `// reliable`
    // line (`crates/ferroan-protocol/message_template.msg` 4683-4687) and the
    // pin's constructed packet carries id 205 at Low.
    assert_eq!(header["id"].as_u64().expect("the recorded packet id"), 205);
    assert_eq!(
        header["frequency"]
            .as_str()
            .expect("the recorded frequency"),
        "Low"
    );
    assert_eq!(
        <ferroan_protocol::msgs::ForceObjectSelect as ferroan_protocol::Msg>::ID,
        ferroan_protocol::MsgId::Low(205),
        "Ferroan writes the message the pin's packet is"
    );
    // The pin's constants are the bits Ferroan's wire layer writes, so the
    // recorded flag byte can be read against `PacketFlags`.
    assert_eq!(
        header["msgReliable"]
            .as_u64()
            .expect("the recorded MSG_RELIABLE"),
        u64::from(ferroan_protocol::PacketFlags::RELIABLE)
    );
    assert_eq!(
        header["msgZerocoded"]
            .as_u64()
            .expect("the recorded MSG_ZEROCODED"),
        u64::from(ferroan_protocol::PacketFlags::ZEROCODED)
    );
    assert_eq!(
        header["msgResent"]
            .as_u64()
            .expect("the recorded MSG_RESENT"),
        u64::from(ferroan_protocol::PacketFlags::RESENT)
    );
    assert_eq!(
        header["msgAppendedAcks"]
            .as_u64()
            .expect("the recorded MSG_APPENDED_ACKS"),
        u64::from(ferroan_protocol::PacketFlags::ACK)
    );
    // Every chunk shape the pin's loop writes leaves with both bits set and no
    // resend or appended acks: the pin's three lines are the same on each
    // chunk, so the reliable bit belongs to the packet's construction and not
    // to the first chunk alone. A header recorded from one chunk only could not
    // tell those two apart.
    let chunks = header["chunks"]
        .as_array()
        .expect("the recorded chunk shapes");
    assert_eq!(chunks.len(), 3, "the first, a rest and a full chunk");
    for chunk in chunks {
        let name = chunk["name"].as_str().expect("the chunk name");
        assert!(
            chunk["reliable"].as_bool().expect("the chunk reliable bit"),
            "the {name} chunk is reliable"
        );
        assert!(
            chunk["zerocoded"]
                .as_bool()
                .expect("the chunk zero-code bit"),
            "the {name} chunk sets the zero-code bit at runtime"
        );
        assert!(
            !chunk["resent"].as_bool().expect("the chunk resent bit"),
            "a fresh {name} chunk is not a resend"
        );
        assert!(
            !chunk["appendedAcks"]
                .as_bool()
                .expect("the chunk appended-acks bit"),
            "a fresh {name} chunk carries no appended acks"
        );
        let flags = chunk["flags"].as_u64().expect("the chunk flag byte");
        assert_ne!(
            flags & u64::from(ferroan_protocol::PacketFlags::RELIABLE),
            0,
            "{name}: the bit SendPacketData tests is set on the wire"
        );
        assert_ne!(
            flags & u64::from(ferroan_protocol::PacketFlags::ZEROCODED),
            0,
            "{name}: the pin's runtime zero coding reaches the wire"
        );
    }
}

/// Q655's owners request: the packet's only field beyond the two ids is the
/// parcel's local id, and `HandleParcelObjectOwnersRequest`
/// (`LLClientView.cs` 10951-10955) reads nothing else from it, so the arm
/// posts that id and no reply. A mismatched session drops at the generic id
/// check, as the pin's registration table does before the handler runs (8630).
/// An arm that posted a different local id, posted for the wrong agent or
/// answered on its own fails here.
#[tokio::test]
async fn the_object_owners_request_posts_the_local_id_and_nothing_else() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut request = ferroan_protocol::msgs::ParcelObjectOwnersRequest::default();
    request.agent_data.agent_id = expect.agent_id;
    request.agent_data.session_id = expect.session_id;
    request.parcel_data.local_id = 3;
    let bytes = wire(&request, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1);
        match &calls[0] {
            SceneCall::ParcelObjectOwners { local_id } => {
                assert_eq!(*local_id, 3, "the parcel's local id");
            }
            other => panic!("expected an owners post, got {other:?}"),
        }
    }

    // A foreign session drops at the generic check before the arm runs.
    let mut foreign = ferroan_protocol::msgs::ParcelObjectOwnersRequest::default();
    foreign.agent_data.agent_id = expect.agent_id;
    foreign.agent_data.session_id = Uuid::from_u128(99);
    foreign.parcel_data.local_id = 4;
    let bytes = wire(&foreign, 2, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(!valid_packet_ids(&packet, &expect));
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the mismatch posted nothing");
    }
}

/// Q655's owners reply on the wire. `SendLandObjectOwners`
/// (`LLClientView.cs` 6975-7007) sets `Header.Zerocoded` at 7005 and writes
/// the packet with `OutPacket(pack, ThrottleOutPacketType.Task)` at 7006, and
/// the template marks 57 `Trusted Zerocoded`, so the payload is reliable,
/// zero-coded and on the task outbox. Every block goes out as the scene
/// stored it — owner, `IsGroupOwned`, `Count`, `OnlineStatus` — in order, and
/// an empty parcel still sends the packet with no blocks (7001-7003), which
/// encodes as the one zero count byte. An arm that dropped or reordered a
/// block, flipped a bit, lost the count, or queued the reply on the land
/// outbox fails here.
#[tokio::test]
async fn the_object_owners_reply_leaves_the_task_outbox_whole() {
    use ferroan_protocol::Msg;

    let mut full = ferroan_protocol::msgs::ParcelObjectOwnersReply::default();
    full.data
        .push(ferroan_protocol::msgs::parcel_object_owners_reply::Data {
            owner_id: Uuid::from_u128(0xa11ce),
            is_group_owned: false,
            count: 3,
            online_status: true,
        });
    full.data
        .push(ferroan_protocol::msgs::parcel_object_owners_reply::Data {
            owner_id: Uuid::from_u128(0xb11ce),
            is_group_owned: true,
            count: -1,
            online_status: true,
        });
    // The empty parcel: the pin sends `Array.Empty<DataBlock>()` at 7003.
    let empty = ferroan_protocol::msgs::ParcelObjectOwnersReply::default();

    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::ParcelObjectOwners(full));
        packets.push(crate::AvatarPacket::ParcelObjectOwners(empty));
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // Exhaust the task bucket so both replies stay in the outbox for
    // inspection, the way the overlay test holds its two chunks.
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ferroan_protocol::msgs::ParcelObjectOwnersReply::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both replies left the outbox");
    for payload in &queued {
        assert!(payload.reliable, "OutPacket writes it reliable");
        assert!(
            payload.coding == Coding::Zero,
            "SendLandObjectOwners sets Header.Zerocoded"
        );
        let wire = ferroan_protocol::packet::raw_len(&payload.bytes, true);
        assert!(
            wire <= ferroan_protocol::packet::MAX_DATAGRAM,
            "the reply's datagram is {wire} bytes"
        );
    }

    let (id, id_len) = ferroan_protocol::MsgId::decode(&queued[0].bytes).unwrap();
    assert_eq!(id, ferroan_protocol::msgs::ParcelObjectOwnersReply::ID);
    assert_eq!(
        id,
        ferroan_protocol::MsgId::Low(57),
        "the template's number"
    );
    let message =
        ferroan_protocol::msgs::ParcelObjectOwnersReply::decode(&queued[0].bytes[id_len..])
            .unwrap();
    assert_eq!(message.data.len(), 2, "both blocks, in order");
    assert_eq!(
        message.data,
        vec![
            ferroan_protocol::msgs::parcel_object_owners_reply::Data {
                owner_id: Uuid::from_u128(0xa11ce),
                is_group_owned: false,
                count: 3,
                online_status: true,
            },
            ferroan_protocol::msgs::parcel_object_owners_reply::Data {
                owner_id: Uuid::from_u128(0xb11ce),
                is_group_owned: true,
                count: -1,
                online_status: true,
            },
        ],
        "every field the pin stores, in the order it stored them"
    );

    // The empty parcel's reply: one zero count byte after the header and no
    // blocks, the shape the pin's `Array.Empty` branch writes.
    let (id, id_len) = ferroan_protocol::MsgId::decode(&queued[1].bytes).unwrap();
    assert_eq!(id, ferroan_protocol::msgs::ParcelObjectOwnersReply::ID);
    let message =
        ferroan_protocol::msgs::ParcelObjectOwnersReply::decode(&queued[1].bytes[id_len..])
            .unwrap();
    assert!(message.data.is_empty(), "no blocks");
    assert_eq!(
        &queued[1].bytes[id_len..id_len + 1],
        &[0u8],
        "the count byte the empty array encodes as"
    );
}

/// `ObjectUpdateCachedHeader` is reliable and not zero-coded. Changing the
/// queued payload to `Coding::Zero` or `reliable: false` fails this test.
#[tokio::test]
async fn a_queued_probe_payload_is_reliable_and_plain() {
    let source = Arc::new(BlockFeed::default());
    source.probes.lock().unwrap().push((9, 6502, 0x1002_093c));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();
    let payload = state
        .pending_task
        .iter()
        .find(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).unwrap().0
                == ferroan_protocol::msgs::ObjectUpdateCached::ID
        })
        .expect("probe datagram");
    assert!(payload.reliable);
    assert!(payload.coding == Coding::Plain);
}

/// A circuit whose reliable window is full takes no avatar packets: they stay
/// in the feed, where its bound applies. Freed room takes only that many.
#[tokio::test]
async fn a_stalled_circuit_leaves_avatar_packets_in_the_feed() {
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // Exhaust the task bucket so the waiting packets stay.
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    let mut ping = CompletePingCheck::default();
    ping.ping_id.ping_id = 1;
    for _ in 0..MAX_UNACKED {
        state.enqueue_task(&ping).unwrap();
    }
    {
        let mut packets = source.packets.lock().unwrap();
        for id in 0..5 {
            for kill in crate::kill_packets(&[id]) {
                packets.push(crate::AvatarPacket::Kill(kill));
            }
        }
    }
    state.maintain(&io).await.unwrap();
    assert_eq!(source.packets.lock().unwrap().len(), 5);
    assert_eq!(state.pending_task.len(), MAX_UNACKED);
    // Two slots free up: two packets move, the oldest first.
    state.pending_task.pop_back();
    state.pending_task.pop_back();
    state.maintain(&io).await.unwrap();
    assert_eq!(source.packets.lock().unwrap().len(), 3);
    assert_eq!(state.pending_task.len(), MAX_UNACKED);
    let crate::AvatarPacket::Kill(next) = &source.packets.lock().unwrap()[0] else {
        panic!("a kill");
    };
    assert_eq!(next.object_data[0].id, 2);
}

/// Another avatar's full update, appearance, animations and kill leave in
/// the order the region queued them, ahead of a terse block: the full update
/// reliable and zero-coded, the appearance the same, the animations
/// (`AvatarAnimationHeader`: reliable, High 20) and the kill reliable and
/// unencoded.
#[tokio::test]
async fn avatar_packets_leave_in_order_before_the_terse_blocks() {
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        region_handle: 0x0003_e800_0003_e800,
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let mut other = crate::AvatarWire::standing(Uuid::from_u128(9), 9, "Chat", "Bot");
    other.local_id = 77;
    let live = crate::LiveAvatar {
        collision_plane: [0.0, 0.0, 0.0, 1.0],
        position: [128.0, 128.0, 25.0],
        velocity: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        parent: 0,
    };
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::Full(other.live_update(
            0x0003_e800_0003_e800,
            &live,
            crate::EntityUpdates::time_dilation(source.as_ref()),
        )));
        packets.push(crate::AvatarPacket::Appearance(other.appearance()));
        packets.push(crate::AvatarPacket::Animation(crate::avatar_animation(
            Uuid::from_u128(1),
            Uuid::from_u128(9),
            &[crate::Anim {
                animation: Uuid::from_u128(5),
                object_id: Uuid::from_u128(9),
                sequence: 3,
            }],
        )));
        for kill in crate::kill_packets(&[77]) {
            packets.push(crate::AvatarPacket::Kill(kill));
        }
    }
    let mut block = [0u8; crate::AVATAR_TERSE_LEN];
    block[0..4].copy_from_slice(&77u32.to_le_bytes());
    source.blocks.lock().unwrap().push(block);
    state.maintain(&io).await.unwrap();
    // The task bucket holds the rest until it refills.
    for _ in 0..20 {
        if io.sent.lock().unwrap().len() >= 5 {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
        state.maintain(&io).await.unwrap();
    }
    let sent = io.sent.lock().unwrap().clone();
    let ids: Vec<_> = sent
        .iter()
        .map(|bytes| (bytes[0] & 0xc0, parse_packet(bytes).unwrap().id))
        .collect();
    assert_eq!(
        ids,
        [
            (0xc0, ferroan_protocol::msgs::ObjectUpdate::ID),
            (0xc0, ferroan_protocol::msgs::AvatarAppearance::ID),
            (0x40, ferroan_protocol::msgs::AvatarAnimation::ID),
            (0x40, ferroan_protocol::msgs::KillObject::ID),
            (0xc0, ferroan_protocol::msgs::ImprovedTerseObjectUpdate::ID),
        ]
    );
    // `AvatarAnimationHeader`: the flags, four sequence bytes, no extra
    // header, then message 20 in one byte.
    assert_eq!(sent[2][0], 0x40);
    assert_eq!(&sent[2][5..7], &[0, 20]);
    let kill = parse_packet(&sent[3])
        .unwrap()
        .decode::<ferroan_protocol::msgs::KillObject>()
        .unwrap();
    assert_eq!(kill.object_data[0].id, 77);
}

#[tokio::test]
async fn camera_constraints_leave_the_task_outbox_with_the_pinned_packet_bodies() {
    let recording = include_str!("../../../fixtures/jolt-file/camera/rays.txt");
    let source = Arc::new(BlockFeed::default());
    for line in recording
        .lines()
        .filter_map(|l| l.strip_prefix("constraint_plane "))
    {
        let mut fields = line.split_whitespace();
        let plane = std::array::from_fn(|_| {
            f32::from_bits(u32::from_str_radix(fields.next().unwrap(), 16).unwrap())
        });
        source
            .packets
            .lock()
            .unwrap()
            .push(crate::AvatarPacket::camera_constraint(plane));
    }
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..ArrivalConfig::default()
        },
    );
    state.peer = Some(peer());
    let io = FakeIo::default();
    for _ in 0..20 {
        state.maintain(&io).await.unwrap();
        if io.sent.lock().unwrap().len() == 2 {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
    }
    let sent = io.sent.lock().unwrap();
    let bodies: Vec<_> = recording
        .lines()
        .filter_map(|l| l.strip_prefix("constraint_body "))
        .collect();
    assert_eq!(sent.len(), 2);
    assert_eq!(bodies.len(), sent.len());
    for (datagram, expected) in sent.iter().zip(bodies) {
        let packet = parse_packet(datagram).unwrap();
        assert_eq!(packet.id, ferroan_protocol::msgs::CameraConstraint::ID);
        assert!(packet.reliable());
        let (pairs, remainder) = expected.as_bytes().as_chunks::<2>();
        assert!(remainder.is_empty());
        let bytes: Vec<u8> = pairs
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(packet.body, bytes);
    }
}

/// `SendCoarseLocationUpdate` writes its own header: no flags (unreliable,
/// not zero-coded), Medium 6, then the counts, `You` and `Prey` little
/// endian, and the agent ids. It waits behind a kill on the task outbox and
/// never enters the reliable window.
#[tokio::test]
async fn a_coarse_location_update_leaves_unreliable_with_the_csharp_layout() {
    use ferroan_protocol::msgs::coarse_location_update::{AgentData, Index, Location};
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let first = Uuid::from_u128(0x0102);
    let second = Uuid::from_u128(0x0304);
    let coarse = ferroan_protocol::msgs::CoarseLocationUpdate {
        location: vec![
            Location {
                x: 128,
                y: 128,
                z: 6,
            },
            Location {
                x: 131,
                y: 40,
                z: 6,
            },
        ],
        index: Index { you: 1, prey: -1 },
        agent_data: vec![
            AgentData { agent_id: first },
            AgentData { agent_id: second },
        ],
        omitted_trailing_blocks: 0,
    };
    {
        let mut packets = source.packets.lock().unwrap();
        for kill in crate::kill_packets(&[77]) {
            packets.push(crate::AvatarPacket::Kill(kill));
        }
        packets.push(crate::AvatarPacket::Coarse(coarse));
    }
    for _ in 0..20 {
        state.maintain(&io).await.unwrap();
        if io.sent.lock().unwrap().len() >= 2 {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
    }
    let sent = io.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        parse_packet(&sent[0]).unwrap().id,
        ferroan_protocol::msgs::KillObject::ID
    );
    let bytes = &sent[1];
    assert_eq!(bytes[0], 0, "unreliable, not zero-coded, no acks");
    assert_eq!(bytes[5], 0);
    let mut body = vec![0xff, 6, 2, 128, 128, 6, 131, 40, 6, 1, 0, 0xff, 0xff, 2];
    body.extend_from_slice(first.as_bytes());
    body.extend_from_slice(second.as_bytes());
    assert_eq!(&bytes[6..], &body[..]);
    assert_eq!(state.unacked.len(), 1, "only the kill waits for an ack");
}

/// The `UpdateCreateInventoryItem` reply's task-outbox arm (Q213): the
/// packet class's constructor sets both the reliable flag and zero coding,
/// as the template says, so the datagram carries both, the reliable window
/// holds it until its ack, and the one-block body decodes back to the
/// recipient, the item owner and the NUL-terminated text.
#[tokio::test]
async fn the_create_update_reply_rides_reliable_and_zero_coded() {
    use ferroan_protocol::msgs::UpdateCreateInventoryItem;
    use ferroan_protocol::msgs::update_create_inventory_item::{AgentData, InventoryData};
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let recipient = Uuid::from_u128(0x51);
    let owner = Uuid::from_u128(0x52);
    let name = b"box 41\0".to_vec();
    let description = b"first\0".to_vec();
    let message = UpdateCreateInventoryItem {
        agent_data: AgentData {
            agent_id: recipient,
            sim_approved: true,
            transaction_id: Uuid::nil(),
        },
        inventory_data: vec![InventoryData {
            item_id: Uuid::from_u128(0x100),
            folder_id: Uuid::from_u128(0x13),
            callback_id: 0,
            creator_id: Uuid::from_u128(0x53),
            owner_id: owner,
            group_id: Uuid::nil(),
            base_mask: 0x8e00f,
            owner_mask: 0x8e00f,
            group_mask: 0,
            everyone_mask: 0,
            next_owner_mask: 0x82000,
            group_owned: false,
            asset_id: Uuid::from_u128(0x200),
            type_: 6,
            inv_type: 6,
            flags: 0,
            sale_type: 0,
            sale_price: 0,
            name: name.clone(),
            description: description.clone(),
            creation_date: 1_700_000_000,
            crc: 1109,
        }],
        omitted_trailing_blocks: 0,
    };
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::CreateUpdate(Box::new(message)));
    }
    for _ in 0..20 {
        state.maintain(&io).await.unwrap();
        if !io.sent.lock().unwrap().is_empty() {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
    }
    let sent = io.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "the one-block reply leaves as one datagram");
    let packet = parse_packet(&sent[0]).unwrap();
    assert_eq!(packet.id, UpdateCreateInventoryItem::ID);
    assert!(packet.reliable(), "the packet class's constructor sets it");
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the packet class's constructor sets it"
    );
    assert!(!packet.resent());
    assert!(packet.acks.is_empty());
    let decoded = packet.decode::<UpdateCreateInventoryItem>().unwrap();
    assert_eq!(decoded.agent_data.agent_id, recipient);
    assert_eq!(decoded.inventory_data.len(), 1);
    let block = &decoded.inventory_data[0];
    assert_eq!(block.owner_id, owner);
    assert_eq!(block.name, name);
    assert_eq!(block.description, description);
    assert_eq!(block.crc, 1109);
    assert_eq!(
        state.unacked.len(),
        1,
        "the reliable packet waits for its ack"
    );
}

/// `SendAgentAlertMessage` (Q181, `LLClientView.cs` 3232–3243): the feed arm
/// encodes the alert onto the task outbox behind the kill that is already
/// there — reliable and not zero-coded, like the chat seat's alert — and the
/// body carries the receiving viewer's own agent id with the slashed,
/// NUL-terminated text. The agent id is the frame test's owner: the region
/// glue stamps the viewer and this arm carries it out.
#[tokio::test]
async fn an_agent_alert_leaves_the_task_outbox_reliable_behind_what_is_there() {
    let source = Arc::new(BlockFeed::default());
    let agent = Uuid::from_u128(0x6180);
    {
        let mut packets = source.packets.lock().unwrap();
        for kill in crate::kill_packets(&[77]) {
            packets.push(crate::AvatarPacket::Kill(kill));
        }
        packets.push(crate::AvatarPacket::AgentAlert(crate::agent_alert(
            agent,
            "Object was too complex to be made physical: (4 of 3 convex hulls)",
            false,
        )));
    }
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..ArrivalConfig::default()
        },
    );
    state.peer = Some(peer());
    let io = FakeIo::default();
    for _ in 0..20 {
        state.maintain(&io).await.unwrap();
        if io.sent.lock().unwrap().len() == 2 {
            break;
        }
        state.advance_throttle(Duration::from_millis(200));
    }
    let sent = io.sent.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        parse_packet(&sent[0]).unwrap().id,
        ferroan_protocol::msgs::KillObject::ID,
        "the alert queues behind what is already on the task outbox"
    );
    let packet = parse_packet(&sent[1]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::msgs::AgentAlertMessage::ID);
    assert!(
        packet.reliable(),
        "the arm does not clear the reliable flag"
    );
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "`SendAgentAlertMessage` is not zero-coded"
    );
    let alert = packet
        .decode::<ferroan_protocol::msgs::AgentAlertMessage>()
        .unwrap();
    assert_eq!(alert.agent_data.agent_id, agent);
    assert!(!alert.alert_data.modal);
    assert_eq!(
        ferroan_protocol::field_str(&alert.alert_data.message),
        "/Object was too complex to be made physical: (4 of 3 convex hulls)"
    );
    assert_eq!(
        alert.alert_data.message.last(),
        Some(&0),
        "the field is NUL-terminated"
    );
}

#[tokio::test(start_paused = true)]
async fn the_circuit_sends_the_captured_full_before_terse_and_resends_the_same_body() {
    use ferroan_protocol::msgs::{ImprovedTerseObjectUpdate, ObjectUpdate};
    let capture = include_bytes!("../../../fixtures/prim-arrival/limited.cap");
    let records = ferroan_capture::read_capture(capture.as_slice()).unwrap();
    let datagram = |seq| {
        &records
            .iter()
            .find(|record| {
                record.kind == ferroan_capture::Kind::UdpOut
                    && parse_packet(&record.bytes).unwrap().sequence == seq
            })
            .unwrap()
            .bytes
    };
    let full = datagram(32);
    let terse = datagram(29);
    let mut update = parse_packet(full)
        .unwrap()
        .decode::<ObjectUpdate>()
        .unwrap();
    assert_eq!(update.object_data.len(), 1);
    let motion = parse_packet(terse)
        .unwrap()
        .decode::<ImprovedTerseObjectUpdate>()
        .unwrap();
    let source = Arc::new(BlockFeed::default());
    *source.full.lock().unwrap() = update.object_data.pop();
    source
        .blocks
        .lock()
        .unwrap()
        .push(motion.object_data[0].data.as_slice().try_into().unwrap());
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            region_handle: update.region_data.region_handle,
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..Default::default()
        },
    );
    state.peer = Some(peer());
    state.advance_throttle(Duration::from_secs(1));
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 0, now));
    let credit = state.throttle.balance(TASK);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 2);
    for (actual, captured) in sent.iter().zip([full, terse]) {
        assert_eq!(actual[0], 0xc0);
        assert_eq!(&actual[5..], &captured[5..]);
    }
    assert_eq!(
        credit - state.throttle.balance(TASK),
        (full.len() + terse.len()) as f32
    );
    tokio::time::advance(RESEND_AFTER + Duration::from_millis(20)).await;
    state.maintain(&io).await.unwrap();
    let all = io.sent.lock().unwrap();
    let resend = all[2..]
        .iter()
        .find(|packet| packet[1..5] == sent[0][1..5])
        .unwrap();
    assert_eq!(resend[0], 0xe0);
    assert_eq!(&resend[5..], &full[5..]);
}

#[tokio::test]
async fn a_waiting_terse_block_leaves_reliable_and_zero_coded_on_the_task_bucket() {
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        region_handle: 0x0003_e800_0003_e800,
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let mut block = [0u8; crate::AVATAR_TERSE_LEN];
    block[0..4].copy_from_slice(&0x0102_0304u32.to_le_bytes());
    block[5] = 1;
    source.blocks.lock().unwrap().push(block);
    state.maintain(&io).await.unwrap();
    let sent = io.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let bytes = &sent[0];
    // `terseUpdateHeader`: MSG_RELIABLE | MSG_ZEROCODED.
    assert_eq!(bytes[0] & 0xc0, 0xc0);
    let packet = parse_packet(bytes).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::msgs::ImprovedTerseObjectUpdate::ID
    );
    let message = packet
        .decode::<ferroan_protocol::msgs::ImprovedTerseObjectUpdate>()
        .unwrap();
    assert_eq!(message.region_data.region_handle, 0x0003_e800_0003_e800);
    assert_eq!(
        message.region_data.time_dilation,
        ferroan_types::float_zero_one_to_u16(crate::EntityUpdates::time_dilation(source.as_ref()))
    );
    assert_eq!(message.object_data.len(), 1);
    assert_eq!(message.object_data[0].data, block.to_vec());
    assert!(message.object_data[0].texture_entry.is_empty());
    // The budget is 30 ms of the default task rate, 18,500 bytes a second.
    assert_eq!(*source.budgets.lock().unwrap(), [555]);
    // The next ask waits 20 ms.
    source.blocks.lock().unwrap().push(block);
    state.maintain(&io).await.unwrap();
    assert_eq!(io.sent.lock().unwrap().len(), 1);
    assert!(state.time_until_work() <= Duration::from_millis(20));
}

#[tokio::test]
async fn a_region_handshake_reply_is_forwarded_and_a_refusal_waits() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let refuse = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let store = Arc::clone(&seen);
    let refusing = Arc::clone(&refuse);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        if refusing.load(Ordering::Acquire) {
            return Err(crate::circuit::SceneRefused).into();
        }
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let mut reply = ferroan_protocol::msgs::RegionHandshakeReply::default();
    reply.agent_data.agent_id = expect.agent_id;
    reply.agent_data.session_id = expect.session_id;
    reply.region_info.flags = 0x5;
    let bytes = wire(&reply, 3, &[]);
    let io = FakeIo::default();
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    assert!(seen.lock().unwrap().is_empty());
    refuse.store(false, Ordering::Release);
    state.maintain(&io).await.unwrap();
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1);
    assert!(matches!(seen[0], SceneCall::HandshakeReply(0x5)));
}

/// `DequeueOutgoing` reports the task category empty only below five
/// waiting packets, so a fuller outbox does not ask the feed.
#[tokio::test]
async fn the_feed_is_asked_only_below_five_waiting_task_packets() {
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // Exhaust the task bucket so the waiting packets stay.
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    let mut ping = CompletePingCheck::default();
    ping.ping_id.ping_id = 1;
    for _ in 0..5 {
        state.enqueue_task(&ping).unwrap();
    }
    source
        .blocks
        .lock()
        .unwrap()
        .push([0u8; crate::AVATAR_TERSE_LEN]);
    state.maintain(&io).await.unwrap();
    assert!(source.budgets.lock().unwrap().is_empty());
    assert_eq!(state.pending_task.len(), 5);
    state.pending_task.pop_back();
    state.maintain(&io).await.unwrap();
    assert_eq!(source.budgets.lock().unwrap().len(), 1);
    assert!(io.sent.lock().unwrap().is_empty());
}

/// The serve publishes the circuit tree before it reads a datagram. A child
/// blob stored ahead of that publish is applied at factor 1. No viewer packet
/// is sent. A later throttle write replaces the live rates, and `arm_child`
/// drops the stored blob.
#[tokio::test]
async fn a_stored_child_blob_is_applied_when_the_serve_publishes() {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/throttle/child.json")).unwrap();
    let blob = throttle_fixture_blob(document["packed_viewer"].as_str().unwrap());
    let defaults = throttle_fixture_blob(document["packed_defaults"].as_str().unwrap());
    let slot = crate::return_hop::ReturnSlot::new(true);
    slot.store_child_throttles(blob);
    let arrival = ArrivalConfig {
        return_slot: Some(slot.clone()),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(9));
    let circuit = CircuitServer::bind().await.unwrap();
    let serving_circuit = circuit.clone();
    let serving = tokio::spawn(async move {
        let _ = serving_circuit
            .serve_one_with_arrival(expect, arrival)
            .await;
    });
    let published = tokio::time::timeout(Duration::from_secs(2), async {
        while circuit.agent_throttle_drips(expect.agent_id).is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(
        published.is_ok(),
        "the serve did not apply the stored blob before any datagram"
    );
    let drips = circuit.agent_throttle_drips(expect.agent_id).unwrap();
    let rows = document["arrival"]["categories"].as_array().unwrap();
    assert!(rows.len() >= drips.len());
    for (index, drip) in drips.into_iter().enumerate() {
        let expected = rows[index]["requested_drip"].as_u64().unwrap() as u32;
        assert_eq!(drip.to_bits(), expected, "category {index}");
    }
    assert_eq!(slot.child_throttles(), Some(blob));
    assert!(circuit.set_agent_throttles(expect.agent_id, &defaults, 1.0));
    let replaced = circuit.agent_throttle_drips(expect.agent_id).unwrap();
    let arrival_drip = rows[0]["requested_drip"].as_u64().unwrap() as u32;
    assert_ne!(replaced[0].to_bits(), arrival_drip);
    slot.arm_child();
    assert!(slot.child_throttles().is_none());
    serving.abort();
}

fn throttle_fixture_blob(text: &str) -> [u8; 28] {
    let bytes = text.as_bytes();
    assert_eq!(bytes.len(), 56);
    let mut out = [0u8; 28];
    for (index, byte) in out.iter_mut().enumerate() {
        let nibble = |value: u8| match value {
            b'0'..=b'9' => value - b'0',
            b'a'..=b'f' => value - b'a' + 10,
            _ => panic!("bad hex"),
        };
        *byte = (nibble(bytes[index * 2]) << 4) | nibble(bytes[index * 2 + 1]);
    }
    out
}

fn wearables_request(expect: CircuitExpect, sequence: u32) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::AgentWearablesRequest::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    wire(&message, sequence, &[])
}

fn cached_query(expect: CircuitExpect, sequence: u32, serial: i32, id: Uuid, index: u8) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::AgentCachedTexture::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.serial_num = serial;
    message
        .wearable_data
        .push(ferroan_protocol::msgs::agent_cached_texture::WearableData {
            id,
            texture_index: index,
        });
    wire(&message, sequence, &[])
}

fn task_ids(state: &State) -> Vec<ferroan_protocol::MsgId> {
    state
        .pending_task
        .iter()
        .map(|payload| ferroan_protocol::MsgId::decode(&payload.bytes).unwrap().0)
        .collect()
}

fn decode_wearables(payload: &Payload) -> ferroan_protocol::msgs::AgentWearablesUpdate {
    let (id, len) = ferroan_protocol::MsgId::decode(&payload.bytes).unwrap();
    assert_eq!(id, ferroan_protocol::msgs::AgentWearablesUpdate::ID);
    ferroan_protocol::msgs::AgentWearablesUpdate::decode(&payload.bytes[len..]).unwrap()
}

fn decode_cached(payload: &Payload) -> ferroan_protocol::msgs::AgentCachedTextureResponse {
    let (id, len) = ferroan_protocol::MsgId::decode(&payload.bytes).unwrap();
    assert_eq!(id, ferroan_protocol::msgs::AgentCachedTextureResponse::ID);
    ferroan_protocol::msgs::AgentCachedTextureResponse::decode(&payload.bytes[len..]).unwrap()
}

fn hold_task(state: &mut State) {
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
}

async fn open_viewer(state: &mut State, io: &FakeIo, expect: CircuitExpect) {
    let bytes = use_circuit(expect);
    handle_packet(state, io, &expect, &bytes).await;
}

#[tokio::test(start_paused = true)]
async fn wearables_wait_four_seconds_and_then_list_the_seated_layers() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    assert!(state.bake.is_some());
    assert_eq!(state.bake.as_ref().unwrap().serial, 0);
    handle_packet(&mut state, &io, &expect, &wearables_request(expect, 2)).await;
    assert_eq!(state.wearables_due.len(), 1);
    state.maintain(&io).await.unwrap();
    assert!(task_ids(&state).is_empty());
    tokio::time::advance(crate::viewer_bakes::WEARABLES_DELAY).await;
    hold_task(&mut state);
    state.maintain(&io).await.unwrap();
    assert_eq!(
        task_ids(&state),
        vec![ferroan_protocol::msgs::AgentWearablesUpdate::ID]
    );
    let update = decode_wearables(&state.pending_task[0]);
    assert_eq!(update.agent_data.agent_id, expect.agent_id);
    assert_eq!(update.agent_data.session_id, expect.session_id);
    assert_eq!(update.agent_data.serial_num, 0);
    assert_eq!(update.wearable_data.len(), 6);
    assert_eq!(update.wearable_data[0].wearable_type, 0);
    assert_eq!(update.wearable_data[1].wearable_type, 1);
}

#[tokio::test(start_paused = true)]
async fn a_second_shirt_layer_and_a_negative_serial_are_sent() {
    let expect = identity(Uuid::from_u128(1));
    let mut snapshot = crate::viewer_bakes::BakeSnapshot::constructor();
    snapshot.serial = -1;
    snapshot.slots[4].push(crate::viewer_bakes::WornLayer {
        item: Uuid::from_u128(0x10),
        asset: Uuid::from_u128(0x11),
    });
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            bake: Some(snapshot),
            ..ArrivalConfig::default()
        },
    );
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    handle_packet(&mut state, &io, &expect, &wearables_request(expect, 2)).await;
    tokio::time::advance(crate::viewer_bakes::WEARABLES_DELAY).await;
    hold_task(&mut state);
    state.maintain(&io).await.unwrap();
    let update = decode_wearables(&state.pending_task[0]);
    assert_eq!(update.agent_data.serial_num, u32::MAX);
    assert_eq!(update.wearable_data.len(), 7);
    assert_eq!(update.wearable_data[4].wearable_type, 4);
    assert_eq!(update.wearable_data[5].item_id, Uuid::from_u128(0x10));
    assert_eq!(update.wearable_data[5].asset_id, Uuid::from_u128(0x11));
    assert_eq!(update.wearable_data[5].wearable_type, 4);
}

#[tokio::test(start_paused = true)]
async fn an_oversized_wearables_reply_is_refused_and_the_circuit_stays_up() {
    let expect = identity(Uuid::from_u128(1));
    let mut snapshot = crate::viewer_bakes::BakeSnapshot::constructor();
    snapshot.slots[4] = (0..130)
        .map(|index| crate::viewer_bakes::WornLayer {
            item: Uuid::from_u128(0x1000 + index),
            asset: Uuid::from_u128(0x2000 + index),
        })
        .collect();
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            bake: Some(snapshot),
            ..ArrivalConfig::default()
        },
    );
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    handle_packet(&mut state, &io, &expect, &wearables_request(expect, 2)).await;
    tokio::time::advance(crate::viewer_bakes::WEARABLES_DELAY).await;
    hold_task(&mut state);
    state.maintain(&io).await.unwrap();
    assert!(
        task_ids(&state)
            .iter()
            .all(|id| *id != ferroan_protocol::msgs::AgentWearablesUpdate::ID)
    );
}

#[tokio::test(start_paused = true)]
async fn a_far_hop_drops_the_wearables_reply_and_settle_does_not_restore_it() {
    let expect = identity(Uuid::from_u128(1));
    let hop = crate::source_hop::SourceHop::new(|_request, _out| Box::pin(async {}));
    let mut state = State::new(
        captured_config(),
        ArrivalConfig {
            teleport: Some(crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])),
            source_hop: Some(hop),
            ..ArrivalConfig::default()
        },
    );
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    handle_packet(&mut state, &io, &expect, &wearables_request(expect, 2)).await;
    assert_eq!(state.wearables_due.len(), 1);
    let region = state.arrival.teleport.clone().unwrap();
    state.begin_hop_for(
        &expect,
        256,
        [10.0, 10.0, 30.0],
        [1.0, 0.0, 0.0],
        crate::teleport::VIA_LOCATION,
        peer(),
        &region,
    );
    assert!(state.bake.is_none());
    assert_eq!(state.wearables_due.len(), 1);
    tokio::time::advance(crate::viewer_bakes::WEARABLES_DELAY).await;
    hold_task(&mut state);
    state.maintain(&io).await.unwrap();
    assert!(task_ids(&state).is_empty());
    assert!(state.wearables_due.is_empty());
    state.apply_hop(&io, HopCommand::Settle).await.unwrap();
    assert!(state.bake.is_none());
    assert!(!state.in_transit);
}

#[tokio::test(start_paused = true)]
async fn closing_the_circuit_drops_a_waiting_wearables_reply() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    handle_packet(&mut state, &io, &expect, &wearables_request(expect, 2)).await;
    let closed = state.finish_close(&io, &expect, CircuitStop::Quiet).await;
    assert!(closed.is_err());
    assert!(state.bake.is_none());
    assert!(state.wearables_due.is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_ninth_wearables_request_is_dropped() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    let before = limit_hits(UDP_WEARABLES_PENDING, "drop");
    for sequence in 2..11 {
        handle_packet(
            &mut state,
            &io,
            &expect,
            &wearables_request(expect, sequence),
        )
        .await;
    }
    assert_eq!(state.wearables_due.len(), 8);
    assert_eq!(limit_hits(UDP_WEARABLES_PENDING, "drop"), before + 1);
    tokio::time::advance(crate::viewer_bakes::WEARABLES_DELAY).await;
    hold_task(&mut state);
    state.maintain(&io).await.unwrap();
    assert_eq!(task_ids(&state).len(), 8);
}

#[tokio::test(start_paused = true)]
async fn a_wearables_due_is_visible_before_a_peer_exists() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state
        .wearables_due
        .push_back(Instant::now() + crate::viewer_bakes::WEARABLES_DELAY);
    state.resend_at = Instant::now() + Duration::from_secs(60);
    assert_eq!(
        state.time_until_work(),
        crate::viewer_bakes::WEARABLES_DELAY
    );
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    assert_eq!(state.wearables_due.len(), 1);
}

#[tokio::test]
async fn cached_textures_echo_the_serial_and_stay_quiet_without_a_presence() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    let cache_id = Uuid::from_u128(0xc8);
    let texture_id = Uuid::from_u128(0xd8);
    let mut items = vec![crate::viewer_bakes::CacheItem::default(); 45];
    items[8] = crate::viewer_bakes::CacheItem {
        cache_id,
        texture_id,
    };
    state.bake.as_mut().unwrap().cache = Some(items);
    hold_task(&mut state);
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query(expect, 2, -4, cache_id, 8),
    )
    .await;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query(expect, 3, 0, Uuid::from_u128(0xe8), 8),
    )
    .await;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query(expect, 4, 0, Uuid::nil(), 255),
    )
    .await;
    assert_eq!(task_ids(&state).len(), 3);
    let matched = decode_cached(&state.pending_task[0]);
    assert_eq!(matched.agent_data.serial_num, -4);
    assert_eq!(matched.agent_data.agent_id, expect.agent_id);
    assert_eq!(matched.wearable_data.len(), 1);
    assert_eq!(matched.wearable_data[0].texture_id, texture_id);
    assert_eq!(matched.wearable_data[0].texture_index, 8);
    assert!(matched.wearable_data[0].host_name.is_empty());
    assert!(matches!(state.pending_task[0].coding, Coding::Zero));
    let missed = decode_cached(&state.pending_task[1]);
    assert!(missed.wearable_data[0].texture_id.is_nil());
    let wide = decode_cached(&state.pending_task[2]);
    assert_eq!(wide.wearable_data[0].texture_index, 255);
    assert!(wide.wearable_data[0].texture_id.is_nil());
    state.bake = None;
    let before = state.pending_task.len();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query(expect, 5, 0, Uuid::nil(), 8),
    )
    .await;
    assert_eq!(state.pending_task.len(), before);
}

/// A viewer-sized `AgentCachedTexture` whose reply does not fit `udp.datagram`
/// is refused and the circuit stays up. `OutPacket` would split that reply.
#[tokio::test]
async fn an_oversized_cached_texture_reply_does_not_close_the_circuit() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    let io = FakeIo::default();
    open_viewer(&mut state, &io, expect).await;
    hold_task(&mut state);
    let count = viewer_query_whose_reply_passes_the_datagram(&expect);
    let before = limit_hits(UDP_DATAGRAM, "refuse");
    let queued = state.pending_task.len();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query_blocks(expect, 6, count),
    )
    .await;
    assert_eq!(state.pending_task.len(), queued);
    assert!(limit_hits(UDP_DATAGRAM, "refuse") > before);
    handle_packet(
        &mut state,
        &io,
        &expect,
        &cached_query(expect, 7, 0, Uuid::nil(), 8),
    )
    .await;
    assert_eq!(state.pending_task.len(), queued + 1);
}

/// The largest request that still fits one datagram, once its reply does not.
fn viewer_query_whose_reply_passes_the_datagram(expect: &CircuitExpect) -> usize {
    for count in 1..=255 {
        let mut queries = Vec::with_capacity(count);
        for _ in 0..count {
            queries.push((Uuid::nil(), 0u8));
        }
        let reply = crate::viewer_bakes::cached_texture_response(
            expect.agent_id,
            expect.session_id,
            0,
            None,
            &queries,
        );
        let reply_len = crate::viewer_bakes::message_bytes(&reply).len()
            + ferroan_protocol::packet::HEADER_SIZE;
        let request_len = cached_query_blocks(*expect, 1, count).len();
        if reply_len > ferroan_protocol::packet::MAX_DATAGRAM
            && request_len <= ferroan_protocol::packet::MAX_DATAGRAM
        {
            return count;
        }
    }
    panic!("no viewer-sized AgentCachedTexture overflows udp.datagram");
}

fn cached_query_blocks(expect: CircuitExpect, sequence: u32, count: usize) -> Vec<u8> {
    let mut message = ferroan_protocol::msgs::AgentCachedTexture::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.serial_num = 0;
    for _ in 0..count {
        message
            .wearable_data
            .push(ferroan_protocol::msgs::agent_cached_texture::WearableData {
                id: Uuid::nil(),
                texture_index: 0,
            });
    }
    wire(&message, sequence, &[])
}

/// One packet per call, so the circuit's retransmission dedup never eats one.
static DEREZ_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

fn derez(
    expect: &CircuitExpect,
    destination: u8,
    folder: Uuid,
    transaction: Uuid,
    count: u8,
    number: u8,
    ids: Vec<u32>,
) -> Vec<u8> {
    let sequence = DEREZ_SEQUENCE.fetch_add(1, Ordering::SeqCst) as u32 + 1;
    let mut message = ferroan_protocol::msgs::DeRezObject::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_block.destination = destination;
    message.agent_block.destination_id = folder;
    message.agent_block.transaction_id = transaction;
    message.agent_block.packet_count = count;
    message.agent_block.packet_number = number;
    message.object_data = ids
        .into_iter()
        .map(
            |object_local_id| ferroan_protocol::msgs::de_rez_object::ObjectData { object_local_id },
        )
        .collect();
    wire(&message, sequence, &[])
}

/// One posted DeRez call: the take-copy flag, the folder the packet carried
/// and the collected local ids. Every action carries the packet's
/// `DestinationID`; a delete reads it too, at `CreateItemForObject` 813–818
/// and 869–871.
#[derive(Debug, PartialEq, Eq)]
struct DerezCall {
    take_copy: bool,
    folder: Option<Uuid>,
    ids: Vec<u32>,
}

/// `HandlerDeRezObject` (`LLClientView.cs` 9218–9276): the destination picks
/// the action. TakeCopy (1) and Take (4) post one `DeRezTake` carrying that
/// packet's `DestinationID` as the folder and every collected local id; Delete
/// (6) posts `DeRezDelete` carrying its `DestinationID` the same way, because
/// the delete's folder decision reads it; SaveToExisting (0), GodTakeCopy (5)
/// and Return (9) have no Ferroan path and post nothing. A split take posts
/// once, when its last packet arrives, with the completing packet's fields.
#[tokio::test]
async fn the_derez_destination_selects_the_action_and_folder() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<DerezCall>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent, call| {
            let mut calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            match call {
                SceneCall::DeRezTake {
                    take_copy,
                    destination_id,
                    local_ids,
                } => calls.push(DerezCall {
                    take_copy,
                    folder: Some(destination_id),
                    ids: local_ids,
                }),
                SceneCall::DeRezDelete {
                    destination_id,
                    local_ids,
                } => calls.push(DerezCall {
                    take_copy: false,
                    folder: Some(destination_id),
                    ids: local_ids,
                }),
                _ => {}
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let folder = Uuid::from_u128(0x30);
    // TakeCopy and Take carry the action and the folder the packet sent.
    handle_packet(
        &mut state,
        &io,
        &expect,
        &derez(
            &expect,
            DEREZ_TAKE_COPY,
            folder,
            Uuid::from_u128(7),
            1,
            0,
            vec![7, 8],
        ),
    )
    .await;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &derez(
            &expect,
            DEREZ_TAKE,
            Uuid::nil(),
            Uuid::from_u128(8),
            1,
            0,
            vec![9],
        ),
    )
    .await;
    // Delete posts the delete call with the packet's destination, which its
    // folder decision reads.
    handle_packet(
        &mut state,
        &io,
        &expect,
        &derez(
            &expect,
            DEREZ_DELETE,
            folder,
            Uuid::from_u128(9),
            1,
            0,
            vec![10],
        ),
    )
    .await;
    assert_eq!(
        *calls.lock().unwrap_or_else(|poison| poison.into_inner()),
        vec![
            DerezCall {
                take_copy: true,
                folder: Some(folder),
                ids: vec![7, 8],
            },
            DerezCall {
                take_copy: false,
                folder: Some(Uuid::nil()),
                ids: vec![9],
            },
            DerezCall {
                take_copy: false,
                folder: Some(folder),
                ids: vec![10],
            },
        ]
    );

    // A split take posts once, on the completing packet's fields.
    calls
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
    let split = Uuid::from_u128(10);
    handle_packet(
        &mut state,
        &io,
        &expect,
        &derez(&expect, DEREZ_TAKE, Uuid::nil(), split, 2, 0, vec![11]),
    )
    .await;
    assert!(
        calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
    handle_packet(
        &mut state,
        &io,
        &expect,
        &derez(&expect, DEREZ_TAKE_COPY, folder, split, 2, 1, vec![12]),
    )
    .await;
    assert_eq!(
        *calls.lock().unwrap_or_else(|poison| poison.into_inner()),
        vec![DerezCall {
            take_copy: true,
            folder: Some(folder),
            ids: vec![11, 12],
        }]
    );

    // The destinations without a Ferroan path post nothing.
    calls
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clear();
    for destination in [0, 5, 9] {
        handle_packet(
            &mut state,
            &io,
            &expect,
            &derez(
                &expect,
                destination,
                folder,
                Uuid::from_u128(20 + destination as u128),
                1,
                0,
                vec![30 + destination as u32],
            ),
        )
        .await;
    }
    assert!(
        calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .is_empty()
    );
}

/// One packet per call, so the circuit's retransmission dedup never eats one.
static REZ_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

fn rez_packet(
    expect: &CircuitExpect,
    item_id: Uuid,
    group: Uuid,
    from_task_id: Uuid,
    selected: bool,
) -> Vec<u8> {
    let sequence = REZ_SEQUENCE.fetch_add(1, Ordering::SeqCst) as u32 + 1;
    let mut message = ferroan_protocol::msgs::RezObject::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.agent_data.group_id = group;
    message.inventory_data.item_id = item_id;
    message.rez_data.from_task_id = from_task_id;
    message.rez_data.ray_start = glam::Vec3::new(128.0, 128.0, 40.0);
    message.rez_data.ray_end = glam::Vec3::new(128.0, 128.0, 25.0);
    message.rez_data.ray_target_id = Uuid::from_u128(0xaa);
    message.rez_data.ray_end_is_intersection = true;
    message.rez_data.rez_selected = selected;
    // `RemoveItem` is not read by the pin's rez; the packet carries it anyway.
    message.rez_data.remove_item = true;
    wire(&message, sequence, &[])
}

/// `HandlerRezObject` (`LLClientView.cs` 9197–9208): the zero `FromTaskID`
/// path posts one `RezObject` carrying the packet's item, group, ray and
/// selection. The group passes through as the packet sent it: the pin's
/// handler zeroes a non-member group, and Ferroan's frame answers
/// `IsGroupMember` from the login rights at the same place it places the
/// object. A non-zero `FromTaskID` rezzes from a prim's inventory, which has
/// no Ferroan path yet and posts nothing.
#[tokio::test]
async fn the_rez_object_packet_posts_the_inventory_rez() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<crate::circuit::InventoryRez>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent, call| {
            let mut calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::RezObject(rez) = call {
                calls.push(rez);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let item_id = Uuid::from_u128(0x40);
    let group = Uuid::from_u128(0x41);
    handle_packet(
        &mut state,
        &io,
        &expect,
        &rez_packet(&expect, item_id, group, Uuid::nil(), true),
    )
    .await;
    // A prim-inventory rez posts nothing.
    handle_packet(
        &mut state,
        &io,
        &expect,
        &rez_packet(&expect, item_id, Uuid::nil(), Uuid::from_u128(0x42), false),
    )
    .await;

    let calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "only the zero FromTaskID posts");
    assert_eq!(
        calls[0],
        crate::circuit::InventoryRez {
            item_id,
            group,
            ray_start: [128.0, 128.0, 40.0],
            ray_end: [128.0, 128.0, 25.0],
            ray_target: Uuid::from_u128(0xaa),
            ray_end_is_intersection: true,
            rez_selected: true,
        }
    );
}

/// `HandlerImprovedInstantMessage` (`LLClientView.cs` 9126–9149) reads the
/// message off the packet and hands it to whatever the sender's client
/// subscribed; `InventoryTransferModule.OnNewClient` subscribes one (125–129).
/// The client-level `switch` answers five dialogs (161, 274, 294, 344-345):
/// the offer (Q625) posts [`SceneCall::InventoryOffer`], and the four accept
/// and decline dialogs (Q665) post [`SceneCall::InventoryResponse`] — tested
/// by `an_inventory_response_packet_posts_the_scene_call` below. The rest
/// fall through and post nothing, `TaskInventoryOffered` among them: the
/// module's task-offer arm (472-506) sits on the grid path, a separate entry
/// this circuit does not carry. The two text fields are read differently
/// (9132–9133): the name with `Util.FieldToString` — the last byte goes, then
/// the cut at the first NUL, CR or LF, and a field with any byte outside
/// printable ASCII, tab, CR, LF or NUL becomes a hex dump of the whole field
/// (`Util.cs` 1680-1740) — and the message with `Utils.BytesToString`, which
/// keeps an embedded one and drops one trailing one.
#[tokio::test]
async fn an_inventory_offer_packet_posts_the_scene_call() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<ferroan_scene::inventory_transfer::OfferPacket>>> = Arc::default();
    let responses: Arc<Mutex<Vec<ferroan_scene::inventory_transfer::ResponsePacket>>> =
        Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        let responses = Arc::clone(&responses);
        Arc::new(move |_agent, call| {
            let mut calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            let mut responses = responses
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            match call {
                SceneCall::InventoryOffer(offer) => calls.push(offer),
                SceneCall::InventoryResponse(response) => responses.push(response),
                _ => {}
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let recipient = Uuid::from_u128(0x625_0002);
    let item = Uuid::from_u128(0x625_0040);
    let mut bucket = vec![0u8; 17];
    bucket[0] = 6; // AssetType.Object
    bucket[1..].copy_from_slice(item.as_bytes());
    // Each packet carries its own sequence: a reliable packet whose sequence
    // the circuit has already noted is dropped as a resend (circuit.rs 2149).
    // Both packets below carried 1, so the second was dropped by that rule and
    // never reached the dialog gate this test exists to pin.
    let mut sequence = 1;
    let mut offer_packet = |dialog: u8, name: &[u8], message: &[u8]| {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = recipient;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.position = glam::Vec3::new(120.0, 130.0, 25.0);
        packet.message_block.dialog = dialog;
        packet.message_block.from_agent_name = name.to_vec();
        packet.message_block.message = message.to_vec();
        packet.message_block.binary_bucket = bucket.clone();
        let bytes = wire(&packet, sequence, &[]);
        sequence += 1;
        bytes
    };

    // The offer, then the task offer — a dialog the client-level switch does
    // not answer (its arm is the grid path's, 472-506).
    handle_packet(
        &mut state,
        &io,
        &expect,
        &offer_packet(4, b"Giver\0Resident\0\0", b"here\0you go\0"),
    )
    .await;
    handle_packet(
        &mut state,
        &io,
        &expect,
        &offer_packet(9, b"Giver\0", b"hello\0"),
    )
    .await;

    let calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
    let responses = responses
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        (calls.len(), responses.len()),
        (1, 0),
        "only the offer posts; the task offer posts nothing"
    );
    assert_eq!(calls[0].recipient, recipient);
    assert_eq!(
        calls[0].from_name, "Giver",
        "FieldToString drops the last byte, then cuts at the first NUL"
    );
    assert_eq!(
        calls[0].message, "here\0you go",
        "BytesToString keeps an embedded NUL and drops one trailing one"
    );
    assert_eq!(calls[0].position, [120.0, 130.0, 25.0]);
    assert!(!calls[0].from_group);
    assert_eq!(calls[0].bucket, bucket, "the bucket passes through whole");
}

/// Q665: the acceptor's answer posts [`SceneCall::InventoryResponse`] with
/// the packet's own fields. Each of the four dialogs the client-level switch
/// answers (161's neighbours: 274, 294, 344-345) posts one, addressed back to
/// the packet's `ToAgentID` — the offer's giver — with the session id from
/// `MessageBlock.ID`, the offline byte the pin's handler normalises (9143's
/// `!= 0` into the constructor's bool, `GridInstantMessage.cs` 88-91 — checked
/// below over a zero, a 1 and two bytes above it, where the offer's rewrite
/// forces 0 at 256/262 and the answers carry theirs), and the bucket whole.
/// The name and the message take the two inbound reads the offer test above
/// pins.
#[tokio::test]
async fn an_inventory_response_packet_posts_the_scene_call() {
    let expect = identity(Uuid::from_u128(1));
    let responses: Arc<Mutex<Vec<ferroan_scene::inventory_transfer::ResponsePacket>>> =
        Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let responses = Arc::clone(&responses);
        Arc::new(move |_agent, call| {
            let mut responses = responses
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryResponse(response) = call {
                responses.push(response);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let giver = Uuid::from_u128(0x625_0001);
    let copy = Uuid::from_u128(0x625_00a0);
    let mut bucket = vec![0u8; 17];
    bucket[0] = 6;
    bucket[1..].copy_from_slice(copy.as_bytes());
    // Each packet carries its own sequence: a reliable packet whose sequence
    // the circuit has already noted is dropped as a resend (circuit.rs 2149).
    let mut sequence = 1;
    let mut response_packet = |dialog: u8, offline: u8| {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = giver;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.position = glam::Vec3::new(120.0, 130.0, 25.0);
        packet.message_block.dialog = dialog;
        packet.message_block.from_agent_name = b"Acceptor\0".to_vec();
        packet.message_block.message = b"thanks\0".to_vec();
        packet.message_block.offline = offline;
        packet.message_block.id = copy;
        packet.message_block.binary_bucket = bucket.clone();
        let bytes = wire(&packet, sequence, &[]);
        sequence += 1;
        bytes
    };

    for dialog in [5u8, 6, 10, 11] {
        responses
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        handle_packet(&mut state, &io, &expect, &response_packet(dialog, 1)).await;
        let responses = responses
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(responses.len(), 1, "dialog {dialog} posts one response");
        let posted = &responses[0];
        assert_eq!(
            posted.giver, giver,
            "dialog {dialog}: the forward's address"
        );
        assert_eq!(posted.dialog, dialog, "dialog {dialog}: carried through");
        assert_eq!(
            posted.from_name, "Acceptor",
            "dialog {dialog}: FieldToString's read"
        );
        assert_eq!(
            posted.message, "thanks",
            "dialog {dialog}: BytesToString's read"
        );
        assert_eq!(posted.position, [120.0, 130.0, 25.0]);
        assert!(!posted.from_group);
        assert_eq!(
            posted.offline, 1,
            "dialog {dialog}: the viewer's offline byte 1 forwards as the pin's 1"
        );
        assert_eq!(posted.session, copy, "dialog {dialog}: the session id");
        assert_eq!(
            posted.bucket, bucket,
            "dialog {dialog}: the bucket passes through whole"
        );
    }

    // `LLClientView.cs` 9143's `MessageBlock.Offline != 0`, the bool the
    // constructor writes as 1 or 0 (`GridInstantMessage.cs` 88-91), so a
    // viewer byte above 1 forwards as 1 and the raw byte never reaches the
    // wire's `im.offline` write (1193). The loop above carries 1 and every
    // recorded response case carries `false`, so nothing else here could tell
    // the raw byte from the normalised one.
    for dialog in [5u8, 6, 10, 11] {
        for (sent, expected) in [(0u8, 0u8), (2, 1), (0xFF, 1)] {
            responses
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clear();
            handle_packet(&mut state, &io, &expect, &response_packet(dialog, sent)).await;
            let posted = responses
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(
                posted.len(),
                1,
                "dialog {dialog}: the offline byte {sent} posts one response"
            );
            assert_eq!(
                posted[0].offline, expected,
                "dialog {dialog}: the viewer's offline byte {sent} forwards as the pin's {expected}"
            );
        }
    }
}

/// Q854: the viewer's own inventory move posts [`SceneCall::InventoryMove`]
/// with the circuit's agent and every block the packet carried, in packet
/// order. `LLClientView.HandleMoveInventoryItem`
/// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10525-10545
/// at Pin10 `7dbaf74dd6`) builds one `InventoryItemBase` per `InventoryData`
/// block with `datablock.ItemID`, `c.m_agentId` as the owner, `datablock.FolderID`
/// and `Util.FieldToString(datablock.NewName)`, and raises `OnMoveInventoryItem`
/// once for the whole list; `Scene.SubscribeToClientInventoryEvents`
/// (`Scene.cs` 3670-3690) subscribed it and `Scene.MoveInventoryItem`
/// (`Scene.Inventory.cs` 1685-1700) moves with `remoteClient.AgentId`. So no id
/// in the packet can address another agent's inventory: the packet's
/// `AgentData.AgentID` is never read here, and `NeedValidateIDs` dropped a
/// mismatched packet before this switch ran.
///
/// The two counts are the wire format's and are not bounded twice: the block
/// list's count is one byte (`Reader::block_count`) and each `NewName` is a
/// `Variable 1` field whose length is one byte (`Reader::var1`). The name below
/// is read through `ferroan_protocol::field_to_string`, the port of
/// `Util.FieldToString` (`Util.cs` 1680-1740), and the unterminated block pins
/// that this is the read and not the simpler NUL-cut `field_str`: the pin drops
/// the last byte whatever terminated the field, and the move still carries the
/// name it dropped to — the handler's own comment at 10540 records that it
/// often comes out empty.
#[tokio::test]
async fn an_inventory_move_packet_posts_the_scene_call() {
    let expect = identity(Uuid::from_u128(1));
    let moves: Arc<Mutex<Vec<(Uuid, ferroan_scene::inventory_ops::MoveItems)>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let moves = Arc::clone(&moves);
        Arc::new(move |agent, call| {
            let mut moves = moves.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryMove(items) = call {
                moves.push((agent, items));
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let first = Uuid::from_u128(0x854_0001);
    let second = Uuid::from_u128(0x854_0002);
    let folder = Uuid::from_u128(0x854_00f0);
    let other = Uuid::from_u128(0x854_00f1);

    let mut packet = ferroan_protocol::msgs::MoveInventoryItem::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    packet.inventory_data = vec![
        ferroan_protocol::msgs::move_inventory_item::InventoryData {
            item_id: first,
            folder_id: folder,
            new_name: b"Renamed\0".to_vec(),
        },
        ferroan_protocol::msgs::move_inventory_item::InventoryData {
            item_id: second,
            folder_id: other,
            // No terminator: `FieldToString` still drops the last byte, so this
            // reads "Lea" and not "Leaf" as `field_str` would.
            new_name: b"Leaf".to_vec(),
        },
    ];
    let bytes = wire(&packet, 1, &[]);
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let moves = moves.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(moves.len(), 1, "one packet posts one move");
    let (agent, posted) = &moves[0];
    assert_eq!(
        *agent, expect.agent_id,
        "the move is addressed to the circuit's agent"
    );
    assert_eq!(
        posted.items.len(),
        2,
        "both blocks survive, in packet order"
    );
    assert_eq!(posted.items[0].id, first, "the block's own item id");
    assert_eq!(posted.items[0].folder, folder, "the block's own folder id");
    assert_eq!(posted.items[0].name, "Renamed", "FieldToString's read");
    assert_eq!(posted.items[1].id, second);
    assert_eq!(posted.items[1].folder, other);
    assert_eq!(
        posted.items[1].name, "Lea",
        "an unterminated name loses its last byte, as FieldToString does and field_str would not"
    );
}

/// A packet with no `InventoryData` blocks still posts, with an empty list:
/// the pin's handler builds `items` outside its `foreach` (10532-10543) and
/// raises `OnMoveInventoryItem` whatever the packet carried, and
/// `Scene.MoveInventoryItem` then runs `MoveItems` and the read-back loop over
/// the empty list. Ferroan's worker skips the service call for an empty list —
/// the one divergence `docs/found/Q854.md` records — but the door still posts,
/// so the region sees the packet and answers nothing rather than dropping it
/// where the viewer cannot tell the difference.
#[tokio::test]
async fn an_inventory_move_packet_with_no_blocks_still_posts() {
    let expect = identity(Uuid::from_u128(1));
    let moves: Arc<Mutex<Vec<ferroan_scene::inventory_ops::MoveItems>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let moves = Arc::clone(&moves);
        Arc::new(move |_agent, call| {
            let mut moves = moves.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryMove(items) = call {
                moves.push(items);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let mut packet = ferroan_protocol::msgs::MoveInventoryItem::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    let bytes = wire(&packet, 1, &[]);
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let moves = moves.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(moves.len(), 1, "an empty packet still posts one move");
    assert!(moves[0].items.is_empty(), "with no blocks in it");
}

/// Q855: the viewer's three removal packets post [`SceneCall::InventoryRemove`]
/// with the circuit's agent and the ids each packet carried, in packet order and
/// nil among them. `LLClientView.HandleRemoveInventoryItem`
/// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10547-10559 at
/// Pin10 `7dbaf74dd6`) reads every `InventoryData.ItemID` into a `List<UUID>` and
/// raises `OnRemoveInventoryItem` once for the whole list;
/// `HandleRemoveInventoryFolder` (10561-10573) is the same over
/// `FolderData.FolderID`; `HandleRemoveInventoryObjects` (10575-10590) carries
/// both lists in one packet and raises the two events folders first, clearing the
/// one list between them at 10586. `Scene.SubscribeToClientInventoryEvents`
/// (`Scene.cs` 3670-3690) binds all three and `Scene.RemoveInventoryItem` /
/// `Scene.RemoveInventoryFolder` (`Scene.Inventory.cs` 1855-1863, 1871-1875)
/// delete with `remoteClient.AgentId`. So no id in a packet addresses another
/// agent's inventory: `AgentData.AgentID` is never read by any of the three arms,
/// and `NeedValidateIDs` dropped a mismatched packet before this switch ran.
///
/// The nil ids are carried and not filtered here. A nil `ItemID` reaches
/// `DeleteItems` (`XInventoryService.cs` 724-753) and matches no row, and a nil
/// `FolderID` is the region's rule (`inventory.remove-nil-folder`) and not the
/// circuit's.
#[tokio::test]
async fn the_three_removal_packets_post_the_circuits_agent_and_the_packet_ids() {
    let expect = identity(Uuid::from_u128(1));
    let posts: Arc<Mutex<Vec<(Uuid, ferroan_scene::inventory_ops::RemoveItems)>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let posts = Arc::clone(&posts);
        Arc::new(move |agent, call| {
            let mut posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryRemove(items) = call {
                posts.push((agent, items));
            }
            Ok(SceneReply::Applied).into()
        })
    });

    // 270, `RemoveInventoryItem`: the items leg alone, so `folders` is empty and
    // a nil id is carried among the real ones.
    let first = Uuid::from_u128(0x855_0040);
    let second = Uuid::from_u128(0x855_0041);
    let mut packet = ferroan_protocol::msgs::RemoveInventoryItem::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    packet.inventory_data = vec![
        ferroan_protocol::msgs::remove_inventory_item::InventoryData { item_id: first },
        ferroan_protocol::msgs::remove_inventory_item::InventoryData {
            item_id: Uuid::nil(),
        },
        ferroan_protocol::msgs::remove_inventory_item::InventoryData { item_id: second },
    ];
    handle_packet(&mut state, &io, &expect, &wire(&packet, 1, &[])).await;

    // 276, `RemoveInventoryFolder`: the folders leg alone.
    let purged = Uuid::from_u128(0x855_0010);
    let mut packet = ferroan_protocol::msgs::RemoveInventoryFolder::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    packet.folder_data = vec![
        ferroan_protocol::msgs::remove_inventory_folder::FolderData { folder_id: purged },
        ferroan_protocol::msgs::remove_inventory_folder::FolderData {
            folder_id: Uuid::from_u128(0x855_0011),
        },
    ];
    handle_packet(&mut state, &io, &expect, &wire(&packet, 2, &[])).await;

    // 284, `RemoveInventoryObjects`: both lists in one packet, which is the shape
    // the worker keeps separate so it can delete folders before items.
    let mut packet = ferroan_protocol::msgs::RemoveInventoryObjects::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    packet.folder_data = vec![
        ferroan_protocol::msgs::remove_inventory_objects::FolderData { folder_id: purged },
        ferroan_protocol::msgs::remove_inventory_objects::FolderData {
            folder_id: Uuid::nil(),
        },
    ];
    packet.item_data = vec![
        ferroan_protocol::msgs::remove_inventory_objects::ItemData { item_id: first },
        ferroan_protocol::msgs::remove_inventory_objects::ItemData { item_id: second },
    ];
    handle_packet(&mut state, &io, &expect, &wire(&packet, 3, &[])).await;

    let posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(posts.len(), 3, "one packet posts one removal, each");
    for (index, (agent, _)) in posts.iter().enumerate() {
        assert_eq!(
            *agent, expect.agent_id,
            "removal {index} is addressed to the circuit's agent"
        );
    }
    assert_eq!(
        posts[0].1.items,
        vec![first, Uuid::nil(), second],
        "270 carries its item ids in packet order, the nil among them"
    );
    assert!(posts[0].1.folders.is_empty(), "270 carries no folder");
    assert_eq!(
        posts[1].1.folders,
        vec![purged, Uuid::from_u128(0x855_0011)],
        "276 carries its folder ids in packet order"
    );
    assert!(posts[1].1.items.is_empty(), "276 carries no item");
    assert_eq!(
        posts[2].1.folders,
        vec![purged, Uuid::nil()],
        "284 carries its folder ids, nil among them"
    );
    assert_eq!(
        posts[2].1.items,
        vec![first, second],
        "and its item ids after them"
    );
    // The two event bits are the packet's id's and not the lists', so each packet
    // posts the pair its own handler raises: 10549-10558 the item event alone,
    // 10562-10572 the folder event alone, and 10584 then 10589 both.
    assert!(
        !posts[0].1.folder_event && posts[0].1.item_event,
        "270 raises the item event alone"
    );
    assert!(
        posts[1].1.folder_event && !posts[1].1.item_event,
        "276 raises the folder event alone and builds no item list"
    );
    assert!(
        posts[2].1.folder_event && posts[2].1.item_event,
        "284 raises both, folders first"
    );
}

/// The packet's own agent id is not the remover. All three removal packets carry
/// `AgentData` with both ids, so `NeedValidateIDs` is the gate on each and a
/// packet naming another agent never reaches the switch at all: the pin's
/// `LLUDPServer.PacketReceived` (`LLUDPServer.cs` 1327-1331) returns without
/// calling the handler when `ValidIDs(lclient.m_sessionId, lclient.m_agentId)`
/// fails, and Ferroan's `valid_packet_ids` is that check. Both ids are probed, on
/// the one packet that carries two lists, so a mismatch of either drops it.
#[tokio::test]
async fn a_removal_packet_naming_another_agent_posts_nothing() {
    let expect = identity(Uuid::from_u128(1));
    let posts: Arc<Mutex<Vec<ferroan_scene::inventory_ops::RemoveItems>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let posts = Arc::clone(&posts);
        Arc::new(move |_agent, call| {
            let mut posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryRemove(items) = call {
                posts.push(items);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let mut packet = ferroan_protocol::msgs::RemoveInventoryObjects::default();
    packet.agent_data.agent_id = Uuid::from_u128(0xdead);
    packet.agent_data.session_id = expect.session_id;
    packet.folder_data = vec![
        ferroan_protocol::msgs::remove_inventory_objects::FolderData {
            folder_id: Uuid::from_u128(0x855_0010),
        },
    ];
    packet.item_data = vec![ferroan_protocol::msgs::remove_inventory_objects::ItemData {
        item_id: Uuid::from_u128(0x855_0040),
    }];
    let bytes = wire(&packet, 1, &[]);
    assert!(
        !valid_packet_ids(&parse_packet(&bytes).unwrap(), &expect),
        "a foreign AgentID fails the template's own id check"
    );
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let mut packet = ferroan_protocol::msgs::RemoveInventoryObjects::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = Uuid::from_u128(97);
    packet.folder_data = vec![
        ferroan_protocol::msgs::remove_inventory_objects::FolderData {
            folder_id: Uuid::from_u128(0x855_0010),
        },
    ];
    packet.item_data = vec![ferroan_protocol::msgs::remove_inventory_objects::ItemData {
        item_id: Uuid::from_u128(0x855_0040),
    }];
    let bytes = wire(&packet, 2, &[]);
    assert!(
        !valid_packet_ids(&parse_packet(&bytes).unwrap(), &expect),
        "a foreign SessionID fails it too"
    );
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(posts.is_empty(), "neither mismatch posted a removal");
}

/// A removal packet with no blocks still posts, with both lists empty, for the
/// same reason the move's does: the pin's three handlers allocate one list for the
/// whole packet, fill it inside the `foreach` and raise the event once after it
/// (10547-10559, 10561-10573, 10575-10590), whatever the packet carried, so the
/// region sees the packet and answers nothing rather than dropping it where the
/// viewer cannot tell the difference. Ferroan's worker then spends both requests
/// anyway, one per event the packet raises and not one per id: the 284 decoder
/// sets `folder_event` and `item_event` unconditionally (`circuit.rs`
/// 5018-5056, the two literals at 5052-5053), so an idless packet still buys
/// `DELETEFOLDERS` and `DELETEITEMS`, each carrying no list term and each
/// answered `false` by the service, and the job carries on to the items.
/// `fixtures/give/cases.json`'s `remove-no-ids` case records exactly that pair,
/// and `a_removal_with_no_ids_spends_the_requests_its_events_raise` in
/// `crates/ferroan-region/src/inventory_ops_drive.rs` asserts the worker's half.
///
/// This one asserts the two bits and not only the two empty lists, because an
/// idless 284 is the one removal packet whose id count and whose list lengths
/// disagree, and it is therefore the only packet that can tell the two readings
/// apart. With the bits read off the lists instead — each literal becoming an
/// `is_empty` call on the packet's own block list — every other removal test
/// still passes, for one of the two reasons. The two that do reach the decoder
/// carry non-empty lists, so both bits stay true under the mutation as well:
/// the three-packet test above, and
/// `a_packet_284_over_a_real_circuit_is_spent_by_a_running_inventory_worker`
/// in `main.rs`. The frame's, `scene_call`'s and the worker's build their own
/// `RemoveItems` or `RemoveJob` with the bits set in the test and never reach
/// the decoder at all. So the pair of literals at `circuit.rs` 5052-5053 is the
/// whole of what stands between the pin spending both requests and Ferroan
/// spending neither, and this test is what reddens when it moves.
#[tokio::test]
async fn a_removal_packet_with_no_blocks_still_posts() {
    let expect = identity(Uuid::from_u128(1));
    let posts: Arc<Mutex<Vec<ferroan_scene::inventory_ops::RemoveItems>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let posts = Arc::clone(&posts);
        Arc::new(move |_agent, call| {
            let mut posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryRemove(items) = call {
                posts.push(items);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let mut packet = ferroan_protocol::msgs::RemoveInventoryObjects::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    handle_packet(&mut state, &io, &expect, &wire(&packet, 1, &[])).await;

    let posts = posts.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(posts.len(), 1, "an empty packet still posts one removal");
    assert!(posts[0].folders.is_empty() && posts[0].items.is_empty());
    assert!(
        posts[0].folder_event && posts[0].item_event,
        "both of 10584's and 10589's events, with neither list to raise them \
         from: `remove-no-ids` in `fixtures/give/cases.json` records the pin \
         spending both over two empty lists"
    );
}

/// Packet 271 (`ChangeInventoryItemFlags`, Unencoded) posts nothing, and the
/// recording is why that is parity rather than a gap.
/// `Scene.SubscribeToClientInventoryEvents`
/// (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3670-3690) binds eighteen
/// `IClientAPI` events and not `OnChangeInventoryItemFlags`, so the pin's own
/// handler (`LLClientView.cs` 11647-11655) finds no subscriber, returns, and no
/// viewer is told of a flag change. The eighteen are recorded in
/// `fixtures/give/cases.json`'s `inventorySubscriptions` and read by
/// `the_recorded_subscriptions_leave_the_flags_packet_unbound` in
/// `crates/ferroan-scene/src/inventory_transfer.rs`, so a pin move that
/// subscribes the event reddens that test and this one becomes the gap to close.
///
/// The packet still clears `valid_packet_ids` (7138-7151): its `AgentData`
/// carries both ids, so a mismatched agent is dropped before this and a matching
/// one reaches the dispatch, which has no arm for it.
#[tokio::test]
async fn a_flags_packet_posts_no_scene_call() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<SceneCall>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent, call| {
            calls
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(call);
            Ok(SceneReply::Applied).into()
        })
    });

    let mut packet = ferroan_protocol::msgs::ChangeInventoryItemFlags::default();
    packet.agent_data.agent_id = expect.agent_id;
    packet.agent_data.session_id = expect.session_id;
    packet.inventory_data = vec![
        ferroan_protocol::msgs::change_inventory_item_flags::InventoryData {
            item_id: Uuid::from_u128(0x854_0011),
            flags: 0x0001_e000,
        },
    ];
    let bytes = wire(&packet, 1, &[]);
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(
        calls.is_empty(),
        "the flags packet reaches no scene call: {calls:?}"
    );
}

/// The name read the way `Util.FieldToString` reads it, through the real path:
/// a packet through `handle_packet` to the posted `OfferPacket`. The three
/// inputs the review of Q625 named — a non-ASCII name, an embedded LF, an
/// unterminated name — plus the printable branch's other edges. The pin's own
/// output for these is recorded in `fixtures/give/cases.json`'s `fieldToString`
/// block and compared by
/// `the_recorded_field_to_string_is_the_pinned_decoder` in
/// `crates/ferroan-scene/src/inventory_transfer.rs`; this test is the circuit's
/// wiring to that function, and `an_inventory_offer_packet_posts_the_scene_call`
/// above is the dialog gate.
#[tokio::test]
async fn the_offer_name_takes_field_to_string() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<ferroan_scene::inventory_transfer::OfferPacket>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent, call| {
            let mut calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryOffer(offer) = call {
                calls.push(offer);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let recipient = Uuid::from_u128(0x625_0002);
    let mut bucket = vec![0u8; 17];
    bucket[0] = 6; // AssetType.Object
    bucket[1..].copy_from_slice(Uuid::from_u128(0x625_0040).as_bytes());
    // Each packet carries its own sequence: a reliable packet whose sequence
    // the circuit has already noted is dropped as a resend (circuit.rs 2149).
    let mut sequence = 1;
    let mut offer_packet = |name: &[u8]| {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = recipient;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.dialog = 4;
        packet.message_block.from_agent_name = name.to_vec();
        packet.message_block.message = b"here\0you go\0".to_vec();
        packet.message_block.binary_bucket = bucket.clone();
        let bytes = wire(&packet, sequence, &[]);
        sequence += 1;
        bytes
    };

    // (input bytes, the string FieldToString returns for them).
    let cases: &[(&[u8], &str)] = &[
        // The printable branch: the last byte goes whatever it is.
        (b"Fixture Sender\0", "Fixture Sender"),
        (b"Giver", "Give"),
        // The cut at the first NUL, CR or LF.
        (b"Giver\nX\0", "Giver"),
        (b"a\rb", "a"),
        (b"ab\0cd\0", "ab"),
        (b"\0", ""),
        (b"", ""),
        // The hex-dump branch: a non-ASCII name dumps the whole field.
        (
            "Zoë Resident\0".as_bytes(),
            "5A 6F C3 AB 20 52 65 73 69 64 65 6E 74 00       Zo.. Resident.",
        ),
    ];
    for (name, expected) in cases {
        calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        handle_packet(&mut state, &io, &expect, &offer_packet(name)).await;
        let calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "{expected:?}: the offer posts");
        assert_eq!(
            calls[0].from_name, *expected,
            "{name:?}: the name FieldToString returns"
        );
    }
}

/// The offer's message is the second of the two inbound text reads
/// `HandlerImprovedInstantMessage` makes (`LLClientView.cs` 9132-9133): the
/// name through `Util.FieldToString`, which `the_offer_name_takes_field_to_string`
/// above and the recording's `fieldToString` block pin, and the message through
/// `Utils.BytesToString`. Every expected value in this table was read off
/// `OpenMetaverse.Utils.BytesToString(byte[])` — `OpenMetaverse.Types.dll`, the
/// assembly 9133 reads through — by running the pin over the input, so the
/// expectation is the C#'s and not `message_str`'s own answer. The two-trailing-
/// NUL case is what separates the pin dropping exactly one trailing NUL from
/// dropping all of them, and the `0xFF` case separates its lossy decode from one
/// that rejects or truncates invalid UTF-8. The expectation is not only this
/// table: `fixtures/give/cases.json`'s `bytesToString` block is what
/// `tools/give-oracle` records from the pin's own `Utils.BytesToString` over the
/// same ten inputs, and the test compares the packet it posts against that
/// recorded value. The table stays as the wiring check beside it and is asserted
/// equal to the recording, so neither side can drift from the pin alone.
#[tokio::test]
async fn the_offer_message_takes_the_pins_bytes_to_string() {
    let expect = identity(Uuid::from_u128(1));
    let calls: Arc<Mutex<Vec<ferroan_scene::inventory_transfer::OfferPacket>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent, call| {
            let mut calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::InventoryOffer(offer) = call {
                calls.push(offer);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    let recipient = Uuid::from_u128(0x625_0002);
    let mut bucket = vec![0u8; 17];
    bucket[0] = 6; // AssetType.Object
    bucket[1..].copy_from_slice(Uuid::from_u128(0x625_0040).as_bytes());
    // Each packet carries its own sequence: a reliable packet whose sequence
    // the circuit has already noted is dropped as a resend (circuit.rs 2149).
    let mut sequence = 1;
    let mut offer_packet = |message: &[u8]| {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = recipient;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.dialog = 4;
        packet.message_block.from_agent_name = b"Giver\0".to_vec();
        packet.message_block.message = message.to_vec();
        packet.message_block.binary_bucket = bucket.clone();
        let bytes = wire(&packet, sequence, &[]);
        sequence += 1;
        bytes
    };

    // (input bytes, the string Utils.BytesToString returns for them). Every
    // one of these is asserted equal to the recording's `bytesToString` block
    // below, and the packet posted through `handle_packet` is asserted against
    // the same block, so the table cannot drift from the pin on its own and the
    // probe that produced it is not needed to re-check it.
    let cases: &[(&[u8], &str)] = &[
        // No trailing NUL: the field is the text.
        (b"plain", "plain"),
        // Empty, and a lone NUL: that one NUL is the terminator, so both decode
        // to the empty string.
        (b"", ""),
        (b"\0", ""),
        // An embedded NUL is kept, and with no trailing one nothing is dropped.
        (b"ab\0cd", "ab\0cd"),
        // The fixture's own message: embedded NUL kept, one trailing NUL dropped.
        (b"here\0you go\0", "here\0you go"),
        // TWO trailing NULs: the pin drops exactly one and the other stays, so a
        // port that stripped every trailing NUL answers "here\0you go" and fails.
        (b"here\0you go\0\0", "here\0you go\0"),
        (b"trailing\0", "trailing"),
        // A leading NUL is just an embedded one: kept, the trailing one dropped.
        (b"\0lead\0", "\0lead"),
        // 0xFF is not valid UTF-8: the decode is lossy and replaces it with
        // U+FFFD rather than rejecting or truncating the field.
        (b"a\xFFb\0", "a\u{FFFD}b"),
        // A multi-byte character survives the UTF-8 decode and the trailing NUL
        // still drops.
        ("é\0".as_bytes(), "é"),
    ];
    // The pin's own decode as tools/give-oracle recorded it. The key is the
    // input's hex, so a recording field and a table entry are the same input and
    // nothing has to agree by position; the recording carries the output as UTF-8
    // hex because the decode is not always valid JSON text (U+FFFD, a kept NUL).
    let recorded: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
            .expect("the give fixture parses");
    let fields = recorded["bytesToString"]["fields"]
        .as_array()
        .expect("the recording carries the block's fields");
    assert_eq!(
        fields.len(),
        cases.len(),
        "the recording covers every input driven"
    );
    let mut by_hex: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for field in fields {
        let hex = field["hex"]
            .as_str()
            .expect("each field carries its input hex");
        let out_hex = field["output"]
            .as_str()
            .expect("each field carries its output hex");
        let bytes: Vec<u8> = out_hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let s = std::str::from_utf8(pair).expect("the hex is ascii");
                u8::from_str_radix(s, 16).expect("valid hex")
            })
            .collect();
        let prior = by_hex.insert(
            hex.to_owned(),
            String::from_utf8(bytes).expect("the pin's decode is UTF-8"),
        );
        assert!(
            prior.is_none(),
            "the recording names one input twice: {hex}"
        );
    }
    for (message, expected) in cases {
        let key: String = message.iter().map(|b| format!("{b:02X}")).collect();
        let pinned = by_hex
            .get(&key)
            .unwrap_or_else(|| panic!("the recording has no field for {message:?}"));
        assert_eq!(
            *expected, *pinned,
            "{message:?}: the table is the pin's recorded decode"
        );
        calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        handle_packet(&mut state, &io, &expect, &offer_packet(message)).await;
        let calls = calls.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "{expected:?}: the offer posts");
        assert_eq!(
            calls[0].message, *pinned,
            "{message:?}: the message the packet carries is what the pin decodes"
        );
    }
}

/// The captured server datagram of an `ImprovedInstantMessage` the pin sent
/// (`fixtures/trailing/`, redacted, 191 bytes). Its ten-byte header is the one
/// `LLClientView.SendInstantMessage` copies: reliable, zero-code skipped, and
/// message number 254 low.
const TRAILING_INSTANT_MESSAGE: &[u8] =
    include_bytes!("../../../fixtures/trailing/improved-instant-message.bin");

/// Q625: the rewritten offer leaves as a reliable and **unencoded** 254,
/// against the template's `Zerocoded`. `SendInstantMessage` does not use the
/// packet pool: it copies a fixed ten-byte header (`ImprovedInstantMessageHeader`,
/// `LLClientView.cs` 1160–1165, whose comment at 1161 reads "not doing spec
/// zeroencode on this") and writes the body after it. The typed encoder follows
/// the template and would set both bits, so `im_payload` takes the coding off
/// it; this test is what keeps that override from being dropped, and the
/// captured datagram is what says the header is right.
#[tokio::test]
async fn the_instant_message_leaves_reliable_and_unencoded() {
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    let mut message = ferroan_protocol::msgs::ImprovedInstantMessage::default();
    message.agent_data.agent_id = Uuid::from_u128(1);
    message.message_block.to_agent_id = Uuid::from_u128(2);
    message.message_block.dialog = ferroan_scene::inventory_transfer::DIALOG_INVENTORY_OFFERED;
    message.message_block.binary_bucket = vec![6u8; 17];

    // The template's own answer sets both bits, which is what the override is
    // for: without it this datagram differs from the capture at byte 0.
    let templated = encode_payload(&message).unwrap();
    assert!(
        matches!(templated.coding, Coding::Zero),
        "the template marks the message zerocoded"
    );

    let payload = im_payload(&message).unwrap();
    assert!(
        matches!(payload.coding, Coding::Plain),
        "the pin's hand-built header carries no zero coding"
    );
    assert!(payload.reliable);
    assert_eq!(payload.bytes, templated.bytes, "only the coding differs");

    let payload_len = payload.bytes.len();
    state
        .send_payload(&io, peer(), payload, true)
        .await
        .unwrap();
    let raw = io
        .sent
        .lock()
        .unwrap()
        .first()
        .cloned()
        .expect("the datagram");
    let captured = TRAILING_INSTANT_MESSAGE;
    assert!(
        raw.len() > ferroan_protocol::packet::HEADER_SIZE,
        "the header and a body"
    );
    assert_eq!(raw[0], 0x40, "reliable and not zero-coded");
    assert_eq!(raw[0], captured[0], "the capture's own flag byte");
    assert_eq!(
        &raw[5..10],
        &captured[5..10],
        "the extra byte and message 254"
    );
    assert_eq!(
        raw[0] & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the packet class's zero coding does not apply"
    );
    assert_ne!(raw[0] & ferroan_protocol::PacketFlags::RELIABLE, 0);
    // The datagram is the LLUDP header over the typed encoding. The capture's
    // own 191 bytes are a different message — its name, its text and its bucket
    // are longer than this one's — so what is compared against it here is the
    // flag byte and the extra-header byte over message 254. The body is not
    // pinned here: `im_payload` is `encode_payload` with the coding overridden,
    // so `payload.bytes == templated.bytes` above compares one encoder's output
    // against itself, and the length below only pins that the framing adds the
    // header and nothing else. The body is pinned elsewhere, and re-encoded
    // rather than only decoded. `ferroan-protocol`'s
    // `estate_block::a_default_message_writes_the_four_bytes_csharp_writes`
    // copies the captured C# message's fields into a default one — which is how
    // `instant_message` leaves `estate_block` and `omitted_trailing_blocks` —
    // and asserts the re-encoding is the captured bytes, so those two fields are
    // held to what the pin writes at 1246-1251 and nothing after them. Its
    // `the_captured_csharp_im_reads_estate_id_zero` and
    // `trailing_capture::captured_csharp_im_keeps_its_estate_block_and_nothing_after_it`
    // re-encode the same capture whole,
    // `estate_block::a_library_body_without_the_block_keeps_it_absent` re-encodes
    // `fixtures/oracle/packet/ImprovedInstantMessage.bin` (127 bytes, flag byte
    // `0x40`) and `oracle_fixtures::every_packet_matches_openmetaverse` re-encodes
    // all 478 packet fixtures beside it.
    assert_eq!(
        raw.len(),
        ferroan_protocol::packet::HEADER_SIZE + payload_len,
        "the header over the message number and the body"
    );
}

/// Q847: the packet the region's instant-message door builds is the packet the
/// pin sent, byte for byte.
///
/// The two tests above pin `im_payload`'s coding against the same capture and
/// compare only its flag byte, because they build an `ImprovedInstantMessage`
/// themselves. This one builds the message the way the door does — an
/// [`OutboundMessage`] of the fields `llInstantMessage` hands the transfer
/// module, through [`viewer_message`], which is `LLClientView.SendInstantMessage`'s
/// own field choices (`LLClientView.cs` 1167-1256 at Pin10) — and compares the
/// whole datagram. So what is pinned here is the mapping and not the encoder:
/// the agent block's session id is `UUID.Zero` whatever the session id is (1183,
/// under the pin's own `// sessionID zero?? TO check`), `MessageBlock.ID` is the
/// session id the body set (1196-1200, `// this is odd`), the estate block is
/// the four zero bytes 1248-1251 writes under its `// EstateBlock does not seem
/// in use TODO`, and the name and the message leave through the same
/// `Util.osUTF8Getbytes` cut the give's offer packet uses, NUL terminator
/// included and under their own one-byte and two-byte lengths.
///
/// Every field is the capture's own, read back out of it, so the comparison is
/// against bytes a C# server wrote and not against this side's arithmetic. One
/// field is not: `fixtures/trailing/manifest.json` names the redaction, and it
/// replaced the agent block's session id — which the server writes as zero —
/// with `Uuid::from_u128(2)` so a reader could see the field at all. The
/// capture's bytes at 26..42 are therefore undone to zero here, which is the
/// value 1183 dictates and the only window the redaction changed inside the
/// packet's own choices. The other four replaced ids are copied back unchanged,
/// and the message id needs no undo because the session id this test feeds is
/// the capture's own, so 1199-1200's `else` arm — the arm `llInstantMessage`
/// always takes, 1692 setting `imSessionID = m_host.UUID.Guid` — writes it back.
#[test]
fn the_captured_csharp_instant_message_is_the_packet_the_door_builds() {
    let captured_bytes = TRAILING_INSTANT_MESSAGE;
    let packet = parse_packet(captured_bytes).unwrap();
    let captured = packet
        .decode::<ferroan_protocol::msgs::ImprovedInstantMessage>()
        .unwrap();
    // The manifest's `session at 26 to 2`: `LLClientView.cs` 1183 writes
    // `UUID.Zero.ToBytes(data, 26)`, so the server's own byte there is zero.
    let mut expected = captured_bytes.to_vec();
    assert_eq!(
        &expected[26..42],
        &Uuid::from_u128(2).as_bytes()[..],
        "the capture's session field is the redaction's, not the server's"
    );
    expected[26..42].copy_from_slice(&[0; 16]);

    let outbound = ferroan_scene::instant_message::OutboundMessage {
        from_agent_id: captured.agent_data.agent_id,
        from_agent_name: message_str(&captured.message_block.from_agent_name),
        to_agent_id: captured.message_block.to_agent_id,
        dialog: captured.message_block.dialog,
        from_group: captured.message_block.from_group,
        message: message_str(&captured.message_block.message),
        im_session_id: captured.message_block.id,
        offline: captured.message_block.offline,
        position: captured.message_block.position.into(),
        binary_bucket: captured.message_block.binary_bucket.clone(),
        parent_estate_id: captured.message_block.parent_estate_id,
        region_id: captured.message_block.region_id,
        timestamp: captured.message_block.timestamp,
    };
    let payload = im_payload(&ferroan_scene::instant_message::viewer_message(&outbound)).unwrap();
    // `super::wire`, not this module's own `wire` of the same name: the local
    // one goes through `build_packet`, which follows the template and would set
    // the zero coding Q625's test above is about.
    let datagram = super::wire(&payload, packet.sequence, true, false);

    assert_eq!(datagram, expected, "the door's packet, byte for byte");
}

/// Q625, the other half of the same packet: the arm of `take_avatar_packets` that
/// builds it, driven through the circuit rather than through the function it calls.
/// The test above pins `im_payload` against the capture, but it calls `im_payload`
/// and `send_payload` directly, so it would still pass if `circuit.rs`'s arm asked
/// `encode_payload` instead -- and `encode_payload` follows the template, which
/// marks message 254 `Zerocoded` and sets `reliable` on every payload it builds
/// (`circuit.rs` 3453-3458), so the byte it would write is 0xC0 -- `ZEROCODED`
/// 0x80 over `RELIABLE` 0x40, `packet.rs` 82-83 -- where the pin's hand-built
/// header writes 0x40. The 0x60 this comment carried before is not a byte
/// either path writes: 0x60 is `RELIABLE` over `RESENT`, and `RESENT` is the
/// retry flag the header writer sets only for a resent packet
/// (`packet.rs` 336-341). Nothing else in the workspace can catch that
/// substitution:
/// `AvatarPacket::InstantMessage` is constructed in one place only, the region's
/// feed adapter at `main.rs` 2688-2689, which is production code, and the feed
/// adapters in this file queue `Animations`, `EconomyData`, `MoneyBalanceReply`,
/// `PayPriceReply` and `Health`. This is the test that fails on it. The Health arm
/// has the same shape at `the_health_packet_leaves_the_outbox_as_the_captured_packet`,
/// and this is the one arm of the drain whose coder is not the template's.
#[tokio::test]
async fn the_drain_sends_the_instant_message_unencoded() {
    use ferroan_protocol::Msg;
    use ferroan_protocol::msgs::ImprovedInstantMessage;

    let mut message = ImprovedInstantMessage::default();
    message.agent_data.agent_id = Uuid::from_u128(1);
    message.message_block.to_agent_id = Uuid::from_u128(2);
    message.message_block.dialog = ferroan_scene::inventory_transfer::DIALOG_INVENTORY_OFFERED;
    message.message_block.binary_bucket = vec![6u8; 17];

    // The template's own answer, taken before the message moves into the feed. It
    // sets both bits, which is what the arm overrides, so the byte asserted below
    // is a difference and not a default.
    let templated = encode_payload(&message).unwrap();
    assert!(
        matches!(templated.coding, Coding::Zero),
        "the template marks the message zerocoded, so the arm's coding is a choice"
    );

    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::InstantMessage(Box::new(message)));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    // No throttle priming here, unlike the Health test above: `drain_task` spends the
    // task budget itself, and a test that spends it first leaves the packet in
    // `pending_task` rather than on the socket. This test wants the socket.
    state.maintain(&io).await.unwrap();

    // The datagram that reached the socket, found by its message number rather than
    // by position: `maintain` also flushes acknowledgements, a ping and the initial
    // land pass, so the instant message is not the first thing written. A datagram
    // is what `parse_packet` takes, not a packet body -- `state.pending_task` holds
    // bodies and `io.sent` holds headers over them.
    let sent = io.sent.lock().unwrap().clone();
    let ours: Vec<Vec<u8>> = sent
        .iter()
        .filter(|d| parse_packet(d).is_ok_and(|p| p.id == <ImprovedInstantMessage as Msg>::ID))
        .cloned()
        .collect();
    assert_eq!(
        ours.len(),
        1,
        "exactly one instant message reached the socket"
    );
    let raw = &ours[0];
    let packet = parse_packet(raw).unwrap();
    assert!(
        raw.len() > ferroan_protocol::packet::HEADER_SIZE,
        "the header and a body"
    );
    assert_eq!(raw[0], 0x40, "reliable and not zero-coded");
    assert_eq!(
        raw[0], TRAILING_INSTANT_MESSAGE[0],
        "the capture's own flag byte"
    );
    assert!(
        packet.reliable(),
        "`SendInstantMessage` writes a reliable packet"
    );
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the packet class's zero coding does not apply"
    );
    // The body is not re-compared here. The test above compares `im_payload`'s bytes
    // against the template's own answer and its fields against the capture's, and
    // what this arm chooses is the coding: the one byte the capture fixes and the
    // one the template gets wrong.
}

/// The `AgentSetAppearance` datagrams the viewer-bakes oracle recorded from
/// the pinned C# (`tools/viewer-bakes-oracle`, Pin10): a baked texture entry
/// on faces 8..=11 with a repeat on face 8, and the same packet with an
/// empty texture entry — a size and slider change with no bake. Fed through
/// `State`, each reaches the frame as one `SceneCall::SetAppearance`
/// carrying the packet's size triple, its visual-parameter bytes and its
/// texture-entry bytes, which is what `HandlerAgentSetAppearance`
/// (`LLClientView.cs` 9332) reads: `AgentData.Size`, the `VisualParam` list
/// and the `ObjectData.TextureEntry` payload. `SerialNum` is not read and
/// `WearableData` is not ported (docs/found/Q52.md).
#[tokio::test(start_paused = true)]
async fn an_agent_set_appearance_packet_is_forwarded_to_the_frame() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/viewer-bakes/cases.json"
    ))
    .unwrap();
    let section = &serde_json::from_str::<serde_json::Value>(&text).unwrap()["set_appearance"];
    let unhex = |hex: &str| -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    };
    let pinned = unhex(section["packet_hex"].as_str().unwrap());
    let bare = unhex(section["packet_bare_hex"].as_str().unwrap());

    let sink: Arc<Mutex<Vec<ferroan_scene::set_appearance::SetAppearanceInput>>> =
        Arc::new(Mutex::new(Vec::new()));
    let recorder = {
        let sink = Arc::clone(&sink);
        Arc::new(move |_agent: Uuid, call: SceneCall| {
            if let SceneCall::SetAppearance(input) = call {
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(input);
            }
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }) as LoginScene
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(recorder);
    let io = FakeIo::default();
    let expect = identity(Uuid::from_u128(1));
    handle_packet(&mut state, &io, &expect, &pinned).await;
    handle_packet(&mut state, &io, &expect, &bare).await;

    let got = sink.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(got.len(), 2, "one post per packet");
    let size: [f32; 3] = section["size"]
        .as_array()
        .unwrap()
        .iter()
        .map(|axis| axis.as_f64().unwrap() as f32)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let params: Vec<u8> = section["visual_params"]
        .as_array()
        .unwrap()
        .iter()
        .map(|param| param.as_u64().unwrap() as u8)
        .collect();
    for (index, input) in got.iter().enumerate() {
        assert_eq!(input.size, size, "case {index}: the size triple");
        assert_eq!(
            input.visual_params, params,
            "case {index}: the visual parameters"
        );
    }
    assert_eq!(
        got[0].texture_entry,
        unhex(section["incoming_hex"].as_str().unwrap()),
        "case 0: the baked entry reaches the frame as sent"
    );
    assert!(
        got[1].texture_entry.is_empty(),
        "case 1: a packet with no texture entry forwards none"
    );
}

/// A full `region.scene-inbound` must not lose the bake. C#'s
/// `HandlerAgentSetAppearance` (`LLClientView.cs` 9332) invokes
/// `OnSetAppearance` from the packet handler and has no refusal path, and a
/// viewer sends `AgentSetAppearance` once per bake and does not resend it — so
/// a dropped post leaves the avatar grey or as Ruth until the next outfit
/// change. The circuit therefore keeps the latest post, as it keeps
/// `always_run` and `pending_update` (D39), and `maintain` sends it again. The
/// datagram is the viewer-bakes fixture's recorded packet, so what survives the
/// refusal is the entry C# puts on the wire.
#[tokio::test(start_paused = true)]
async fn a_refused_set_appearance_is_kept_and_posted_by_maintenance() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/viewer-bakes/cases.json"
    ))
    .unwrap();
    let section = &serde_json::from_str::<serde_json::Value>(&text).unwrap()["set_appearance"];
    let unhex = |hex: &str| -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    };
    let pinned = unhex(section["packet_hex"].as_str().unwrap());
    let entry = unhex(section["incoming_hex"].as_str().unwrap());
    assert!(
        !entry.is_empty(),
        "the recorded entry is the one under test"
    );

    let posted: Arc<Mutex<Vec<ferroan_scene::set_appearance::SetAppearanceInput>>> =
        Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    let recorder = {
        let posted = Arc::clone(&posted);
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent: Uuid, call: SceneCall| {
            if let SceneCall::SetAppearance(input) = call {
                posted
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(input);
            }
            // The first post meets the full inbound queue and is refused; the
            // retry from `maintain` is taken.
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                Err(crate::circuit::SceneRefused).into()
            } else {
                Ok(SceneReply::Applied).into()
            }
        }) as LoginScene
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(recorder);
    let io = FakeIo::default();
    let expect = identity(Uuid::from_u128(1));
    handle_packet(&mut state, &io, &expect, &pinned).await;

    let held = state
        .pending_set_appearance
        .as_ref()
        .expect("the refused post is kept, not dropped");
    assert_eq!(held.0, expect.agent_id, "the post is this circuit's agent");
    assert_eq!(
        held.1.texture_entry, entry,
        "the kept post carries the recorded baked entry"
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "the refused post was attempted once"
    );

    state.maintain(&io).await.unwrap();
    assert!(
        state.pending_set_appearance.is_none(),
        "the frame took the retry, so nothing is held"
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "one refusal and one retry"
    );
    let got = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        got.len(),
        2,
        "the refusal and the retry both reached the frame"
    );
    for (index, input) in got.iter().enumerate() {
        assert_eq!(
            input.texture_entry, entry,
            "post {index}: the same recorded entry both times"
        );
    }
}

/// D39 keeps "the latest only", so a second `AgentSetAppearance` while the
/// first is still refused replaces it: the circuit holds one post per agent,
/// not a queue that grows with every outfit change. The fixture's two recorded
/// datagrams differ in their texture entry — the baked one and the bare one a
/// size-and-slider change sends — so the replacement is observable.
#[tokio::test(start_paused = true)]
async fn a_second_refused_set_appearance_replaces_the_first() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/viewer-bakes/cases.json"
    ))
    .unwrap();
    let section = &serde_json::from_str::<serde_json::Value>(&text).unwrap()["set_appearance"];
    let unhex = |hex: &str| -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    };
    let baked = unhex(section["packet_hex"].as_str().unwrap());
    let bare = unhex(section["packet_bare_hex"].as_str().unwrap());
    let entry = unhex(section["incoming_hex"].as_str().unwrap());
    assert_ne!(
        section["packet_hex"].as_str(),
        section["packet_bare_hex"].as_str(),
        "the two recorded datagrams are different packets"
    );

    let posted: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    let recorder = {
        let posted = Arc::clone(&posted);
        let calls = Arc::clone(&calls);
        Arc::new(move |_agent: Uuid, call: SceneCall| {
            if let SceneCall::SetAppearance(input) = call {
                posted
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(input.texture_entry);
            }
            // The queue stays full for both packets, so neither post lands and
            // both have to be held; the retry from `maintain` is taken.
            if calls.fetch_add(1, Ordering::Relaxed) < 2 {
                Err(crate::circuit::SceneRefused).into()
            } else {
                Ok(SceneReply::Applied).into()
            }
        }) as LoginScene
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(recorder);
    let io = FakeIo::default();
    let expect = identity(Uuid::from_u128(1));
    handle_packet(&mut state, &io, &expect, &baked).await;
    assert_eq!(
        state
            .pending_set_appearance
            .as_ref()
            .unwrap()
            .1
            .texture_entry,
        entry,
        "the baked post is held first"
    );
    handle_packet(&mut state, &io, &expect, &bare).await;
    let held = state
        .pending_set_appearance
        .clone()
        .expect("the second post is held");
    assert_eq!(
        held.1.texture_entry,
        Vec::<u8>::new(),
        "the latest post replaced the baked one: one slot, not a queue"
    );

    state.maintain(&io).await.unwrap();
    assert!(
        state.pending_set_appearance.is_none(),
        "the retry landed, so nothing is held"
    );
    // Three posts reached the frame: the refused baked one, the refused bare
    // one, and the retry — which carries the bare entry, the latest. The
    // baked entry is never retried, so a queue of both would post it too.
    let expected = vec![entry, Vec::new(), Vec::new()];
    let got = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(&*got, &expected, "only the latest post is ever retried");
}

/// Every `SoundTriggerPacket` the sound oracle recorded, each with all seven
/// fields set to a different value. See `fixtures/sound/README.md`.
fn sound_cases() -> Vec<serde_json::Value> {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
            .expect("sound fixture");
    let cases = document["sound_trigger_packet"].as_array().expect("array");
    assert!(!cases.is_empty(), "the fixture recorded a case");
    cases.clone()
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

/// `LLClientView.SendTriggeredSound` (3327–3339) is the only sender of a
/// `SoundTrigger`. The oracle builds the pinned library's own
/// `SoundTriggerPacket` and calls `ToBytes`; the recorded `payload_hex` is
/// everything after the packet header — the message number and the body — which
/// is exactly what `encode_payload` writes, so this compares the whole thing the
/// send path puts on the wire.
#[test]
fn the_triggered_sound_packet_is_the_pinned_bytes() {
    let mut seen = 0;
    for case in sound_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let uuid = |key: &str| {
            Uuid::parse_str(case[key].as_str().expect("uuid"))
                .unwrap_or_else(|err| panic!("{name}: {key}: {err}"))
        };
        let sound = ferroan_scene::avatars::TriggeredSound {
            sound_id: uuid("sound_id"),
            owner_id: uuid("owner_id"),
            object_id: uuid("object_id"),
            parent_id: uuid("parent_id"),
            handle: case["handle"]
                .as_str()
                .expect("number")
                .parse()
                .expect("number"),
            position: [
                case["position"][0].as_f64().expect("number") as f32,
                case["position"][1].as_f64().expect("number") as f32,
                case["position"][2].as_f64().expect("number") as f32,
            ],
            // The gain's recorded pattern, not its decimal: `SoundDataBlock`
            // writes four bytes, and a port that kept the gain a `double` and
            // narrowed it once too late lands on the other pattern here.
            gain: f32::from_bits(
                u32::from_str_radix(case["gain_bits"].as_str().expect("hex"), 16).expect("hex"),
            ),
        };
        let payload = encode_payload(&crate::entity_feed::triggered_sound(&sound))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        // `SoundTriggerPacket.Header.Reliable = true` and the class is not
        // zero-coded, so both flags the pin sets have to be the ones we set.
        assert!(payload.reliable, "{name}: the packet is reliable");
        assert_eq!(payload.coding, Coding::Plain, "{name}: not zero-coded");
        // The flag byte the pin's own `Header` writes, compared against the one
        // these two fields produce: 64 is `SoundTriggerPacket`'s reliable and
        // not zero-coded, and the template's `High 29 NotTrusted Unencoded`
        // says the same.
        let mut flags = 0u8;
        if payload.reliable {
            flags |= ferroan_protocol::PacketFlags::RELIABLE;
        }
        if payload.coding == Coding::Zero {
            flags |= ferroan_protocol::PacketFlags::ZEROCODED;
        }
        assert_eq!(
            flags as i64,
            case["flags"].as_i64().expect("number"),
            "{name}: the flag byte differs from the pin's"
        );
        assert!(
            !case["zerocoded"].as_bool().expect("boolean"),
            "{name}: the recording says zero-coded"
        );
        assert_eq!(
            payload.bytes,
            hex_bytes(case["payload_hex"].as_str().expect("hex")),
            "{name}: the payload differs"
        );
        assert_eq!(
            payload.bytes.len() + packet::HEADER_SIZE,
            case["length"].as_i64().expect("number") as usize,
            "{name}: the whole packet is as long as the pin's"
        );
        seen += 1;
    }
    assert_eq!(seen, 3, "every recorded case was read");
}

/// The recorded `trigger-sound` payload put on the wire and read back by the
/// circuit. `HandleSoundTrigger` (`LLClientView.cs` 9516–9525) reads the sound,
/// the gain, the position and the handle, and substitutes the circuit's own agent
/// id for the packet's owner, object and parent, so those three never reach the
/// frame — `SceneCall::SoundTrigger` does not carry them at all. The recording
/// sets all three to distinct non-zero values, so a handler that read one of
/// them in place of the sound would land on a different uuid. The template marks
/// the message `NotTrusted` with `NeedValidateIDs` false, so no id check runs
/// before the handler.
#[tokio::test]
async fn a_recorded_sound_trigger_packet_decodes_to_the_frame_post() {
    let case = sound_cases()
        .into_iter()
        .find(|case| case["name"].as_str() == Some("trigger-sound"))
        .expect("the recorded trigger-sound case");
    let expect = identity(Uuid::from_u128(9));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut bytes = Vec::new();
    packet::build_raw(
        &hex_bytes(case["payload_hex"].as_str().expect("hex")),
        false,
        4,
        true,
        false,
        &[],
        &mut bytes,
    );
    let packet = parse_packet(&bytes).unwrap();
    assert!(
        valid_packet_ids(&packet, &expect),
        "SoundTrigger is not an id-checked message"
    );
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post: {seen:?}");
    let SceneCall::SoundTrigger {
        sound_id,
        gain,
        position,
        handle,
    } = &seen[0]
    else {
        panic!("expected a sound trigger post, got {:?}", seen[0]);
    };
    let recorded: Uuid = Uuid::parse_str(case["sound_id"].as_str().expect("uuid")).expect("uuid");
    let recorded_gain: f32 = case["gain"]
        .as_str()
        .expect("number")
        .parse()
        .expect("number");
    let recorded_position = [
        case["position"][0].as_f64().expect("number") as f32,
        case["position"][1].as_f64().expect("number") as f32,
        case["position"][2].as_f64().expect("number") as f32,
    ];
    let recorded_handle: u64 = case["handle"]
        .as_str()
        .expect("number")
        .parse()
        .expect("number");
    assert_eq!(*sound_id, recorded);
    assert_eq!(*gain, recorded_gain);
    assert_eq!(*position, recorded_position);
    assert_eq!(*handle, recorded_handle);
}

/// Every `AttachedSoundGainChangePacket` the sound oracle recorded, each with
/// its own object id and a gain the sender itself does not refuse. See
/// `fixtures/sound/README.md`.
fn gain_change_cases() -> Vec<serde_json::Value> {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
            .expect("sound fixture");
    let cases = document["gain_change_packet"].as_array().expect("array");
    assert!(!cases.is_empty(), "the fixture recorded a case");
    cases.clone()
}

/// `LLClientView.SendAttachedSoundGainChange` (3341–3348) is the only sender of
/// an `AttachedSoundGainChange`. The oracle builds the pinned library's own
/// `AttachedSoundGainChangePacket` and calls `ToBytes`; the recorded
/// `payload_hex` is everything after the packet header — the message number and
/// the block — which is exactly what `encode_payload` writes, so this compares
/// the whole thing the send path puts on the wire.
///
/// The method sets no header field, so the generated packet's defaults are the
/// wire's and both flags below are the pin's own. The seven gains include
/// `float.MaxValue`, a negative, a NaN and a negative zero: the sender clamps
/// nothing, and its one caller `SceneObjectPart.AdjustSoundGain`
/// (`SceneObjectPart.cs` 2209–2220) clamps with its own two `if`s, which leave
/// a NaN and the negative zero's sign standing. A port that clamped inside the
/// sender, that wrote the gain as a `double`, or that normalised the sign lands
/// on different bytes for those four.
#[test]
fn the_attached_sound_gain_change_packet_is_the_pinned_bytes() {
    let mut seen = 0;
    for case in gain_change_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let object_id: Uuid = Uuid::parse_str(case["object_id"].as_str().expect("uuid"))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        // The gain's recorded pattern, not its decimal: the block writes four
        // bytes, and a NaN's payload survives only in the pattern.
        let gain = f32::from_bits(
            u32::from_str_radix(case["gain_bits"].as_str().expect("hex"), 16).expect("hex"),
        );
        let change = ferroan_scene::avatars::AttachedSoundGainChange { object_id, gain };
        let payload = encode_payload(&crate::entity_feed::attached_sound_gain_change(&change))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert!(payload.reliable, "{name}: the packet is reliable");
        assert_eq!(payload.coding, Coding::Plain, "{name}: not zero-coded");
        let mut flags = 0u8;
        if payload.reliable {
            flags |= ferroan_protocol::PacketFlags::RELIABLE;
        }
        if payload.coding == Coding::Zero {
            flags |= ferroan_protocol::PacketFlags::ZEROCODED;
        }
        assert_eq!(
            flags as i64,
            case["flags"].as_i64().expect("number"),
            "{name}: the flag byte differs from the pin's"
        );
        assert!(
            !case["zerocoded"].as_bool().expect("boolean"),
            "{name}: the recording says zero-coded"
        );
        assert_eq!(
            payload.bytes,
            hex_bytes(case["payload_hex"].as_str().expect("hex")),
            "{name}: the payload differs"
        );
        assert_eq!(
            payload.bytes.len() + packet::HEADER_SIZE,
            case["length"].as_i64().expect("number") as usize,
            "{name}: the whole packet is as long as the pin's"
        );
        seen += 1;
    }
    assert_eq!(seen, 7, "every recorded case was read");
}

/// The recorded payloads read back through the circuit's own decoder: every
/// case's bytes must give the object id and the gain the recording carries,
/// compared by pattern so the NaN and the negative zero cases compare equal to
/// themselves.
///
/// `SendAttachedSoundGainChange` has no inbound handler — the packet only ever
/// goes simulator to viewer, and `NPCAvatar` (915) and `IRCClientView` (1207)
/// answer it with an empty body — so the second direction here is the codec's
/// and not a circuit's.
#[test]
fn a_recorded_gain_change_payload_decodes_to_its_fields() {
    let mut seen = 0;
    for case in gain_change_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let mut bytes = Vec::new();
        packet::build_raw(
            &hex_bytes(case["payload_hex"].as_str().expect("hex")),
            false,
            4,
            true,
            false,
            &[],
            &mut bytes,
        );
        let packet = parse_packet(&bytes).unwrap_or_else(|err| panic!("{name}: {err}"));
        let decoded = packet
            .decode::<ferroan_protocol::msgs::AttachedSoundGainChange>()
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        let recorded: Uuid = Uuid::parse_str(case["object_id"].as_str().expect("uuid"))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(
            decoded.data_block.object_id, recorded,
            "{name}: the object id"
        );
        let gain = f32::from_bits(
            u32::from_str_radix(case["gain_bits"].as_str().expect("hex"), 16).expect("hex"),
        );
        assert_eq!(
            decoded.data_block.gain.to_bits(),
            gain.to_bits(),
            "{name}: the gain"
        );
        seen += 1;
    }
    assert_eq!(seen, 7, "every recorded case was read");
}

/// Every `AttachedSoundPacket` and `PreloadSoundPacket` the sound oracle
/// recorded, each with its own ids per case and gains the sender itself does
/// not refuse. See `fixtures/sound/README.md`. (Q613)
fn attached_sound_cases() -> Vec<serde_json::Value> {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
            .expect("sound fixture");
    let cases = document["attached_sound_packet"].as_array().expect("array");
    assert!(!cases.is_empty(), "the fixture recorded a case");
    cases.clone()
}

/// The preload half of the same recording. (Q613)
fn preload_sound_cases() -> Vec<serde_json::Value> {
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
            .expect("sound fixture");
    let cases = document["preload_sound_packet"].as_array().expect("array");
    assert!(!cases.is_empty(), "the fixture recorded a case");
    cases.clone()
}

/// `LLClientView.SendPlayAttachedSound` (3306–3318) through the circuit's own
/// arm and the real feed: each of the eight recorded packets leaves `maintain`
/// as the datagram the pin's `ToBytes` recorded — flag byte, payload bytes and
/// whole length — with the four sequence bytes the circuit assigns the part
/// not compared. The oracle records the sender's own state: no header field
/// set, so the generated packet's defaults are the wire's (reliable, not
/// zero-coded, as the template's `Medium 13 Trusted Unencoded` and the
/// capture's flag byte 64 carry).
///
/// The gains include `float.MaxValue`, a NaN and a negative zero — the three
/// the sender itself does not refuse — compared by pattern, so a port that
/// clamped inside the sender or normalised a sign lands on different bytes.
/// Every case's three ids differ, so a sender that swapped two of them lands
/// on different bytes too.
#[tokio::test]
async fn the_attached_sound_datagram_is_the_pinned_bytes() {
    use ferroan_protocol::msgs::AttachedSound;

    let mut seen = 0;
    for case in attached_sound_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let uuid = |key: &str| -> Uuid {
            Uuid::parse_str(
                case[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: no {key}")),
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"))
        };
        let sound = ferroan_scene::avatars::AttachedSound {
            sound_id: uuid("sound_id"),
            object_id: uuid("object_id"),
            owner_id: uuid("owner_id"),
            gain: f32::from_bits(
                u32::from_str_radix(case["gain_bits"].as_str().expect("hex"), 16).expect("hex"),
            ),
            flags: u8::try_from(case["packet_flags"].as_i64().expect("number"))
                .unwrap_or_else(|err| panic!("{name}: {err}")),
        };

        let source = Arc::new(BlockFeed::default());
        source
            .packets
            .lock()
            .unwrap()
            .push(crate::AvatarPacket::AttachedSound(crate::attached_sound(
                &sound,
            )));
        let arrival = ArrivalConfig {
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(captured_config(), arrival);
        state.peer = Some(peer());
        let blob = ferroan_bot::throttle::initial_throttle_bytes();
        state.throttle.set_throttles(&blob, 1.0);
        let io = FakeIo::default();
        state.maintain(&io).await.unwrap();
        release_throttled(&mut state, &io).await;
        let sent = io.sent.lock().unwrap();
        let datagrams: Vec<&Vec<u8>> = sent
            .iter()
            .filter(|bytes| parse_packet(bytes).unwrap().id == AttachedSound::ID)
            .collect();
        assert_eq!(datagrams.len(), 1, "{name}: the packet leaves once");
        let raw = datagrams[0];
        assert_eq!(
            raw[0],
            case["flags"].as_i64().expect("number") as u8,
            "{name}: the flag byte differs from the pin's"
        );
        assert_eq!(
            &raw[packet::HEADER_SIZE..],
            hex_bytes(case["payload_hex"].as_str().expect("hex")).as_slice(),
            "{name}: the payload differs"
        );
        assert_eq!(
            raw.len(),
            case["length"].as_i64().expect("number") as usize,
            "{name}: the whole packet is as long as the pin's"
        );
        seen += 1;
    }
    assert_eq!(seen, 8, "every recorded case was read");
}

/// The recorded payloads read back through the circuit's own decoder: every
/// case's bytes must give the five `DataBlock` fields the recording carries,
/// the gain and the flags compared by pattern so the NaN and the negative
/// zero cases compare equal to themselves.
///
/// `SendPlayAttachedSound` has no inbound handler — the packet only ever goes
/// simulator to viewer — so the second direction here is the codec's and not
/// a circuit's, as the gain change's is.
#[test]
fn a_recorded_attached_sound_payload_decodes_to_its_fields() {
    let mut seen = 0;
    for case in attached_sound_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let mut bytes = Vec::new();
        packet::build_raw(
            &hex_bytes(case["payload_hex"].as_str().expect("hex")),
            false,
            4,
            true,
            false,
            &[],
            &mut bytes,
        );
        let packet = parse_packet(&bytes).unwrap_or_else(|err| panic!("{name}: {err}"));
        let decoded = packet
            .decode::<ferroan_protocol::msgs::AttachedSound>()
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        for (field, key) in [
            (decoded.data_block.sound_id, "sound_id"),
            (decoded.data_block.object_id, "object_id"),
            (decoded.data_block.owner_id, "owner_id"),
        ] {
            let recorded: Uuid = Uuid::parse_str(case[key].as_str().expect("uuid"))
                .unwrap_or_else(|err| panic!("{name}: {err}"));
            assert_eq!(field, recorded, "{name}: the {key}");
        }
        let gain = f32::from_bits(
            u32::from_str_radix(case["gain_bits"].as_str().expect("hex"), 16).expect("hex"),
        );
        assert_eq!(
            decoded.data_block.gain.to_bits(),
            gain.to_bits(),
            "{name}: the gain"
        );
        assert_eq!(
            decoded.data_block.flags,
            u8::try_from(case["packet_flags"].as_i64().expect("number")).expect("byte"),
            "{name}: the DataBlock flags byte"
        );
        seen += 1;
    }
    assert_eq!(seen, 8, "every recorded case was read");
}

/// `LLClientView.SendPreLoadSound` (3291–3304) through the circuit's own arm:
/// the sender sets `Header.Zerocoded = true` (3302), the one header field of
/// the four sound senders it touches, and the send path keeps the zero coding
/// only when it is not longer — `testlen <= dataLength`, a tie **kept** — and
/// clears the flag otherwise (`LLUDPServer.cs` 777–792). The circuit asks for
/// `Coding::Zero` and `build_raw` decides, so this test drives the real arm
/// and reads the datagram back.
///
/// The two recorded cases land on the two sides of that comparison, and the
/// round-trip test below carries the third outcome from the capture itself:
/// the `preload` case's UUIDs hold no zero at all, so the encoding is the
/// identity, `testlen` ties `dataLength` and the flag **stays** at the
/// sender's 192 over the raw body; the `zero-ids` case's 47-zero run encodes
/// to two bytes, the coding clearly helps and stays, and the decode back
/// proves the block survives it. `fixtures/oracle/packet/PreloadSound.bin` —
/// the generated capture of the pinned libopenmetaverse template, whose
/// generator applies the same not-longer rule on a payload whose three
/// leading zeros each cost more coded than raw — is the cleared side: flag 64
/// and the raw body.
#[tokio::test]
async fn the_preload_datagram_leaves_through_the_pins_zerocode_rule() {
    use ferroan_protocol::msgs::PreloadSound;

    let mut seen = 0;
    for case in preload_sound_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let uuid = |key: &str| -> Uuid {
            Uuid::parse_str(
                case[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: no {key}")),
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"))
        };
        let sound = ferroan_scene::avatars::PreloadSound {
            object_id: uuid("object_id"),
            owner_id: uuid("owner_id"),
            sound_id: uuid("sound_id"),
        };

        let source = Arc::new(BlockFeed::default());
        source
            .packets
            .lock()
            .unwrap()
            .push(crate::AvatarPacket::PreloadSound(crate::preload_sound(
                &sound,
            )));
        let arrival = ArrivalConfig {
            updates: Some(crate::EntityFeed {
                updates: source,
                wake: Arc::new(Notify::new()),
            }),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(captured_config(), arrival);
        state.peer = Some(peer());
        let blob = ferroan_bot::throttle::initial_throttle_bytes();
        state.throttle.set_throttles(&blob, 1.0);
        let io = FakeIo::default();
        state.maintain(&io).await.unwrap();
        release_throttled(&mut state, &io).await;
        let sent = io.sent.lock().unwrap();
        let datagrams: Vec<&Vec<u8>> = sent
            .iter()
            .filter(|bytes| parse_packet(bytes).unwrap().id == PreloadSound::ID)
            .collect();
        assert_eq!(datagrams.len(), 1, "{name}: the packet leaves once");
        let raw = datagrams[0];
        assert!(
            raw[0] & ferroan_protocol::PacketFlags::RELIABLE != 0,
            "{name}: the reliable bit stands"
        );
        assert!(
            raw.len() <= case["length"].as_i64().expect("number") as usize,
            "{name}: the coded datagram is no longer than the raw one"
        );

        // The decode back: the one block and the three ids, whatever coding
        // the send path answered.
        let packet = parse_packet(raw).unwrap_or_else(|err| panic!("{name}: {err}"));
        let decoded = packet
            .decode::<PreloadSound>()
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(decoded.data_block.len(), 1, "{name}: one block");
        let block = &decoded.data_block[0];
        assert_eq!(block.object_id, sound.object_id, "{name}: the object id");
        assert_eq!(block.owner_id, sound.owner_id, "{name}: the owner id");
        assert_eq!(block.sound_id, sound.sound_id, "{name}: the sound id");

        if case["name"].as_str() == Some("preload") {
            // The tie the rule keeps: no zero in the payload, so the encoding
            // is the identity and `testlen == dataLength` — 778's `<=` holds
            // the sender's flag byte, and the body is the pin's own bytes.
            assert_eq!(
                raw[0],
                case["flags"].as_i64().expect("number") as u8,
                "{name}: the tie keeps the sender's flag byte"
            );
            assert_eq!(
                &raw[packet::HEADER_SIZE..],
                hex_bytes(case["payload_hex"].as_str().expect("hex")).as_slice(),
                "{name}: the identity encoding is the raw body"
            );
            assert_eq!(
                raw.len(),
                case["length"].as_i64().expect("number") as usize,
                "{name}: the whole packet is as long as the pin's"
            );
        } else {
            // The zero-ids payload: one 47-zero run encodes to two bytes, so
            // the coded body is `ff 0f 01 00 2f 01` and the datagram the
            // header plus those six — the decode back above is what proves
            // the three ids survive the coding.
            assert_eq!(
                raw[0],
                case["flags"].as_i64().expect("number") as u8,
                "{name}: the coding helps, so the flag stays"
            );
            assert_eq!(
                raw.len(),
                packet::HEADER_SIZE + 6,
                "{name}: the header and the six coded bytes"
            );
        }
        seen += 1;
    }
    assert_eq!(seen, 2, "every recorded case was read");
}

/// `fixtures/oracle/packet/PreloadSound.bin` — the capture `cargo xtask
/// oracle generate` writes from the pinned libopenmetaverse template, the
/// template's zerocoded request under the same not-longer rule
/// `LLUDPServer.SendPacketData` 774–792 states — replayed through the
/// circuit: the capture parses, decodes to one block, the ids it carries
/// rebuild the same packet, and the datagram leaves with the capture's flag
/// byte and body, the four sequence bytes the circuit assigns excepted.
#[tokio::test]
async fn the_preload_capture_round_trips_through_the_circuit() {
    use ferroan_protocol::msgs::PreloadSound;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/PreloadSound.bin");
    let pinned = std::fs::read(&path).expect("the capture");
    let packet = parse_packet(&pinned).expect("the capture parses");
    assert_eq!(packet.id, PreloadSound::ID, "the capture is a preload");
    assert_eq!(
        pinned[0], 64,
        "the capture carries the cleared zerocode bit"
    );
    let decoded = packet
        .decode::<PreloadSound>()
        .expect("the capture decodes");
    assert_eq!(decoded.data_block.len(), 1, "the capture holds one block");
    let block = &decoded.data_block[0];

    let sound = ferroan_scene::avatars::PreloadSound {
        object_id: block.object_id,
        owner_id: block.owner_id,
        sound_id: block.sound_id,
    };
    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::PreloadSound(crate::preload_sound(
            &sound,
        )));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let datagrams: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == PreloadSound::ID)
        .collect();
    assert_eq!(datagrams.len(), 1, "the packet leaves once");
    let raw = datagrams[0];
    assert_eq!(raw[0], pinned[0], "the flags byte");
    assert_eq!(
        &raw[packet::HEADER_SIZE..],
        &pinned[packet::HEADER_SIZE..],
        "the body"
    );
    assert_eq!(raw.len(), pinned.len(), "the whole packet");
}

/// Q569e: the viewer-time packet leaves through the circuit's own arm, and the
/// two header fields the pin sets by hand are on the wire because of them.
/// `SendViewerTime` clears `Header.Reliable` and sets `Header.Zerocoded`
/// (`LLClientView.cs` 3362-3363) over a template row marking message 150
/// `Trusted Unencoded` (`message_template.msg` 3404), so `encode_payload`'s own
/// answer — `Coding::Plain` and `reliable: true` — is the opposite of the pin's,
/// and the `AvatarPacket::ViewerTime` arm (2243-2248) is the only place that
/// turns it round. The replay in `ferroan-scene` does not reach it: it builds
/// with `build_packet`, which takes the template's answer and leaves the bit
/// clear, so before this test neither override had an exercise.
///
/// The witness is the pin's recording, and the comparison is not byte for byte.
/// Each row's `bytes_hex` is what the pinned module's `ToBytes` produced — a
/// 6-byte header carrying both hand-set flags, the `Low 150` number and the
/// 44-byte body **raw**. The coding happens after that, in `SendPacketData`,
/// which zero-encodes while the flag is set and the coded form is not longer
/// (767-784), the not-longer rule `build_raw` mirrors (`packet.rs` 342). So
/// ferroan's wire datagram is the coded one and is shorter than the recorded 54,
/// and what the recording fixes is the flags byte and the message's content.
/// That is also why this test does not copy the two above it: their captures are
/// post-coding, the `PreloadSound` one with the bit cleared at 15559-15560, so a
/// whole-body comparison works there and not here. Every row is driven through
/// the arm and compared on both halves — the flags byte against the recorded
/// byte, 0x80 in all fifteen, and the phase against the row's own
/// `sun_phase_bits`, read back out of the coded body.
///
/// The second override's consequence is asserted with it. An unreliable packet
/// takes no retry slot, so `send_payload` skips the reliable-room check and the
/// unacked insert (2945-2967), and the window is empty after the datagram has
/// left.
#[tokio::test]
async fn the_viewer_time_datagram_leaves_unreliable_and_zero_coded() {
    use ferroan_protocol::msgs::SimulatorViewerTimeMessage;
    use ferroan_scene::viewer_time::viewer_time_message;

    let document: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/viewer-time/walk.json"))
            .expect("the viewer-time recording");
    let rigs = document["rigs"].as_array().expect("the rigs array");
    let rows: usize = rigs
        .iter()
        .filter_map(|rig| rig["wire"].as_array())
        .map(|wire| wire.len())
        .sum();
    assert!(
        rows >= 15,
        "the recording carries the fifteen wire rows the replay pins, found {rows}"
    );

    let mut seen = 0usize;
    for rig in rigs {
        let rig_name = rig["name"].as_str().unwrap_or("?");
        for row in rig["wire"].as_array().into_iter().flatten() {
            let where_ = format!("{rig_name}/wire");
            let bits = row["sun_phase_bits"]
                .as_u64()
                .unwrap_or_else(|| panic!("{where_}: sun_phase_bits"))
                as u32;
            let pinned = hex_bytes(
                row["bytes_hex"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{where_}: bytes_hex")),
            );

            let source = Arc::new(BlockFeed::default());
            source
                .packets
                .lock()
                .unwrap()
                .push(crate::AvatarPacket::ViewerTime(Box::new(
                    viewer_time_message(0, f32::from_bits(bits)),
                )));
            let arrival = ArrivalConfig {
                updates: Some(crate::EntityFeed {
                    updates: source,
                    wake: Arc::new(Notify::new()),
                }),
                ..ArrivalConfig::default()
            };
            let mut state = State::new(captured_config(), arrival);
            state.peer = Some(peer());
            let blob = ferroan_bot::throttle::initial_throttle_bytes();
            state.throttle.set_throttles(&blob, 1.0);
            let io = FakeIo::default();
            state.maintain(&io).await.unwrap();
            release_throttled(&mut state, &io).await;

            let sent = io.sent.lock().unwrap();
            let datagrams: Vec<&Vec<u8>> = sent
                .iter()
                .filter(|bytes| parse_packet(bytes).unwrap().id == SimulatorViewerTimeMessage::ID)
                .collect();
            assert_eq!(datagrams.len(), 1, "{where_}: the packet leaves once");
            let raw = datagrams[0];

            // 3362 and 3363, and the recording's own byte for both.
            assert_eq!(raw[0], pinned[0], "{where_}: the flags byte is the pin's");
            assert_ne!(
                raw[0] & ferroan_protocol::PacketFlags::ZEROCODED,
                0,
                "{where_}: 3363's bit, which only the arm's `Coding::Zero` sets"
            );
            assert_eq!(
                raw[0] & ferroan_protocol::PacketFlags::RELIABLE,
                0,
                "{where_}: 3362's cleared bit, which only `reliable = false` gives"
            );

            // The coding ran and not only the flag: a `Plain` arm leaves the
            // body raw and the datagram at the recorded length.
            assert!(
                raw.len() < pinned.len(),
                "{where_}: the body is coded, {} against the recorded {}",
                raw.len(),
                pinned.len()
            );

            // What the coding carried is the row's own phase, read back out.
            let packet = parse_packet(raw).unwrap_or_else(|err| panic!("{where_}: {err}"));
            let decoded = packet
                .decode::<SimulatorViewerTimeMessage>()
                .unwrap_or_else(|err| panic!("{where_}: {err}"));
            assert_eq!(
                decoded.time_info.sun_phase.to_bits(),
                bits,
                "{where_}: the phase the row recorded"
            );

            assert_eq!(
                state.unacked.len(),
                0,
                "{where_}: an unreliable packet enters no retry window"
            );
            seen += 1;
        }
    }
    assert_eq!(seen, rows, "every recorded row was driven through the arm");
}

/// The same replay for `fixtures/oracle/packet/AttachedSound.bin` (61 bytes,
/// flag 64): the capture parses, decodes to the five `DataBlock` fields, and
/// the packet rebuilt from them leaves with the capture's flag byte, body and
/// length. The gain is compared by pattern — the capture's own bits are what
/// the rebuild carries.
#[tokio::test]
async fn the_attached_sound_capture_round_trips_through_the_circuit() {
    use ferroan_protocol::msgs::AttachedSound;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/AttachedSound.bin");
    let pinned = std::fs::read(&path).expect("the capture");
    let packet = parse_packet(&pinned).expect("the capture parses");
    assert_eq!(
        packet.id,
        AttachedSound::ID,
        "the capture is an attached sound"
    );
    let decoded = packet
        .decode::<AttachedSound>()
        .expect("the capture decodes");

    let sound = ferroan_scene::avatars::AttachedSound {
        sound_id: decoded.data_block.sound_id,
        object_id: decoded.data_block.object_id,
        owner_id: decoded.data_block.owner_id,
        gain: decoded.data_block.gain,
        flags: decoded.data_block.flags,
    };
    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::AttachedSound(crate::attached_sound(
            &sound,
        )));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let datagrams: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == AttachedSound::ID)
        .collect();
    assert_eq!(datagrams.len(), 1, "the packet leaves once");
    let raw = datagrams[0];
    assert_eq!(raw[0], pinned[0], "the flags byte");
    assert_eq!(
        &raw[packet::HEADER_SIZE..],
        &pinned[packet::HEADER_SIZE..],
        "the body"
    );
    assert_eq!(raw.len(), pinned.len(), "the whole packet");
}

/// Q198a: the captured sit exchange's inbound datagrams reach the scene as
/// sit calls. `fixtures/seated-cross/rider-home.cap` keeps the real wire
/// bytes of the seated-crossing run (Pin9 C# grid,
/// `fixtures/seated-cross/README.md`): the rider's `AgentRequestSit` and
/// `AgentSit`, and the `AvatarSitResponse` C# answered. The circuit reads the
/// request's target and offset as `LLClientView.HandleAgentRequestSit`
/// (9477-9491) does; the confirmation needs no decode, the template leaving
/// it `Unencoded` and the authenticated context holding the agent. The
/// extractor re-encoded every published datagram byte for byte before it was
/// committed, so these are the bytes C# accepted.
#[tokio::test]
async fn the_captured_sit_requests_reach_the_scene_as_sit_calls() {
    use ferroan_protocol::msgs::{AgentRequestSit, AgentSit, AvatarSitResponse};

    let capture = ferroan_capture::read_capture(include_bytes!(
        "../../../fixtures/seated-cross/rider-home.cap"
    ))
    .unwrap();
    let request = capture
        .iter()
        .find(|r| {
            r.kind == ferroan_capture::Kind::UdpIn
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == AgentRequestSit::ID)
        })
        .expect("the capture keeps the rider's AgentRequestSit")
        .clone();
    let confirm = capture
        .iter()
        .find(|r| {
            r.kind == ferroan_capture::Kind::UdpIn
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == AgentSit::ID)
        })
        .expect("the capture keeps the rider's AgentSit")
        .clone();
    let response = capture
        .iter()
        .find(|r| {
            r.kind == ferroan_capture::Kind::UdpOut
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == AvatarSitResponse::ID)
        })
        .expect("the capture keeps C#'s AvatarSitResponse");
    let decoded = parse_packet(&request.bytes)
        .unwrap()
        .decode::<AgentRequestSit>()
        .unwrap();
    let answered = parse_packet(&response.bytes)
        .unwrap()
        .decode::<AvatarSitResponse>()
        .unwrap();

    // The circuit's identity is the packet's: `ValidIDs` (LLUDPServer
    // 1327-1331) requires the captured agent and session, and the redaction
    // kept both consistent across the capture.
    let expect = CircuitExpect {
        agent_id: decoded.agent_data.agent_id,
        session_id: decoded.agent_data.session_id,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = {
        let sink = Arc::clone(&posted);
        Arc::new(move |_agent: Uuid, call: SceneCall| {
            sink.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(call);
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }) as LoginScene
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(recorder);
    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &request.bytes).await;
    handle_packet(&mut state, &io, &expect, &confirm.bytes).await;

    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        2,
        "the request and the confirmation each post once"
    );
    let SceneCall::SitRequest { target, offset } = &calls[0] else {
        panic!("expected the sit request, got {:?}", calls[0]);
    };
    assert_eq!(*target, decoded.target_object.target_id);
    assert_eq!(*offset, decoded.target_object.offset.to_array());
    // The two asserts above compare the circuit against the decoder under
    // test, so a decoder that misreads the offset block would pass them
    // both. Read the offset out of the raw bytes by hand from the template's
    // layout instead (`message_template.msg` 1728-1741): AgentID, SessionID
    // and TargetID as three UUIDs, then Offset as three little-endian f32 at
    // body bytes 48..60 — 60 bytes in total. A decoder that reads the wrong
    // bytes reddens this assert whatever the circuit posts. Measured at this
    // fixture: the hand read and the C#-written response's SitPosition are
    // both (0, 0, 0), the capture's offsets zero on both sides.
    let body = parse_packet(&request.bytes).unwrap().body;
    assert_eq!(
        body.len(),
        60,
        "the request body is the template's 60 bytes"
    );
    let mut manual = [0f32; 3];
    for (i, slot) in manual.iter_mut().enumerate() {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&body[48 + i * 4..52 + i * 4]);
        *slot = f32::from_le_bytes(bytes);
    }
    assert_eq!(*offset, manual, "the posted offset is the template's field");
    // The C# cross-check: the answered response names the linkset root the
    // request clicked (`SendSitResponse` 3557), so the call's target and the
    // captured response's seated object are the same uuid.
    assert_eq!(*target, answered.sit_object.id);
    assert!(matches!(calls[1], SceneCall::AgentSit));
}

/// Q198a: the capture's own `AgentRequestSit` carries a zero offset on both
/// sides — the rider sat at the seat's centre — so the captured-exchange test
/// above cannot tell a decoder that reads the template's twelve offset bytes
/// from one that reads the wrong ones or posts the axes in another order:
/// every such misread still answers (0, 0, 0) there, and the hand read at the
/// fixture's own zeros agrees with it. This test rebuilds the request from the
/// capture's own decoded fields — its agent, session and target UUIDs, and its
/// reliability, sequence and acks — with the template's Offset field
/// (body 48..60, `message_template.msg` 1728-1741: AgentID, SessionID and
/// TargetID as three UUIDs, then Offset as three little-endian f32) holding
/// three per-axis-distinct values, framed by the region's own serializer with
/// the template's facts (`AgentRequestSit` is High 6, NotTrusted, Zerocoded,
/// 1730) and fed through the same `handle_packet` entry the capture test
/// uses. The circuit's posted offset is held to the literals. They are exact
/// in f32 (1.5, -2.25 and 3.125), one of them negative, so the assertion is
/// on bits and a sign, position or order misread reddens it. A mutant that
/// swaps two axes at the post turns this red and leaves the capture test
/// green — which is the gap this test exists to close.
#[tokio::test]
async fn a_distinct_offset_in_the_captured_sit_request_reaches_the_scene_by_axis() {
    use ferroan_protocol::{PacketFlags, msgs::AgentRequestSit};

    let capture = ferroan_capture::read_capture(include_bytes!(
        "../../../fixtures/seated-cross/rider-home.cap"
    ))
    .unwrap();
    let request = capture
        .iter()
        .find(|r| {
            r.kind == ferroan_capture::Kind::UdpIn
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == AgentRequestSit::ID)
        })
        .expect("the capture keeps the rider's AgentRequestSit")
        .clone();
    let packet = parse_packet(&request.bytes).unwrap();
    let decoded = packet.decode::<AgentRequestSit>().unwrap();
    assert_eq!(
        packet.body.len(),
        60,
        "the request body is the template's 60 bytes"
    );

    // (1.5, -2.25, 3.125): per-axis distinct, each exact in f32, one negative.
    let distinct = [1.5f32, -2.25, 3.125];
    let distinct_vec = glam::Vec3::new(distinct[0], distinct[1], distinct[2]);
    let mut msg = AgentRequestSit::default();
    msg.agent_data.agent_id = decoded.agent_data.agent_id;
    msg.agent_data.session_id = decoded.agent_data.session_id;
    msg.target_object.target_id = decoded.target_object.target_id;
    msg.target_object.offset = distinct_vec;

    let reliable = packet.flags & PacketFlags::RELIABLE != 0;
    let resent = packet.flags & PacketFlags::RESENT != 0;
    let mut bytes = Vec::new();
    build_packet(
        &msg,
        packet.sequence,
        reliable,
        resent,
        &packet.acks,
        &mut bytes,
    );

    // The datagram the circuit will read: the capture's own ids and target,
    // and the offset field carrying the three distinct values.
    let reparsed = parse_packet(&bytes)
        .unwrap()
        .decode::<AgentRequestSit>()
        .unwrap();
    assert_eq!(reparsed.agent_data.agent_id, decoded.agent_data.agent_id);
    assert_eq!(
        reparsed.agent_data.session_id,
        decoded.agent_data.session_id
    );
    assert_eq!(
        reparsed.target_object.target_id,
        decoded.target_object.target_id
    );
    assert_eq!(
        reparsed.target_object.offset, distinct_vec,
        "the rebuilt datagram carries the distinct offset"
    );

    let expect = CircuitExpect {
        agent_id: decoded.agent_data.agent_id,
        session_id: decoded.agent_data.session_id,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let posted: Arc<Mutex<Vec<SceneCall>>> = Arc::new(Mutex::new(Vec::new()));
    let recorder = {
        let sink = Arc::clone(&posted);
        Arc::new(move |_agent: Uuid, call: SceneCall| {
            sink.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(call);
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }) as LoginScene
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.login_scene = Some(recorder);
    let io = FakeIo::default();
    handle_packet(&mut state, &io, &expect, &bytes).await;

    let calls = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the patched request posts once");
    let SceneCall::SitRequest { target, offset } = &calls[0] else {
        panic!("expected the sit request, got {:?}", calls[0]);
    };
    assert_eq!(
        *offset, distinct,
        "the posted offset carries each axis through by value"
    );
    assert_eq!(
        *target, decoded.target_object.target_id,
        "the patched request keeps the capture's target"
    );
}

/// Q198a: the `AvatarSitResponse` the circuit encodes is the datagram C#
/// wrote for the same response. The frame test compares decoded structs;
/// this compares the wire. The capture's `UdpOut` record decodes to the
/// message the frame composes field for field
/// (`an_engine_seat_matches_the_captured_sit_exchange`), and encoding is a
/// function of the message, so feeding that decoded message back through the
/// real task outbox and reading the datagram off the fake socket pins the
/// encoder's layout — widths, framing, flag bits and every non-zero field
/// slot — against the bytes C# accepted. A width or flag difference turns
/// this red. The camera offsets this capture carries are both zero, so the
/// wire order of the two (eye before at, `message_template.msg` 3624-3625,
/// the reverse of the order `LLClientView.SendSitResponse` 3498-3513 assigns
/// them) is verified beside it: the compiled pinned C# — OpenMetaverse.dll
/// 1.2.9, the package the pin references, serialized through the same
/// `ToBytes` `LLUDPServer.SendPacket` 705 calls — puts the eye offsets before
/// the at offsets (`docs/found/Q198a.md` records the probe and its result).
#[tokio::test(start_paused = true)]
async fn a_fed_sit_response_is_the_captured_datagram() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::AvatarSitResponse;

    let capture = ferroan_capture::read_capture(include_bytes!(
        "../../../fixtures/seated-cross/rider-home.cap"
    ))
    .unwrap();
    let record = capture
        .iter()
        .find(|r| {
            r.kind == ferroan_capture::Kind::UdpOut
                && parse_packet(&r.bytes).is_ok_and(|p| p.id == AvatarSitResponse::ID)
        })
        .expect("the capture keeps C#'s AvatarSitResponse");
    let captured = parse_packet(&record.bytes).unwrap();
    let message: AvatarSitResponse = captured.clone().decode().unwrap();

    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::SitResponse(message));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == AvatarSitResponse::ID)
        .collect();
    assert_eq!(found.len(), 1, "one AvatarSitResponse on the wire");
    let outgoing = parse_packet(found[0]).unwrap();
    assert_eq!(outgoing.id, captured.id, "the template's message number");
    assert_eq!(outgoing.extra, captured.extra);
    assert_eq!(
        outgoing.body, captured.body,
        "the encoded message is the captured C# bytes"
    );
    let bits = PacketFlags::ZEROCODED | PacketFlags::RELIABLE;
    assert_eq!(
        outgoing.flags & bits,
        captured.flags & bits,
        "the flags the capture shows are the flags the template declares"
    );
}

/// The two packet stamps the region's frame health reads (Q805). The pin stamps
/// `Scene.ThreadAlive(1)` and `ThreadAlive(2)` from its LLUDP packet threads
/// (`LLUDPServer.cs` 1848 and 1894, `Scene.cs` 6468–6479); Ferroan's counting
/// socket is the one place a datagram enters and leaves the region, so it stamps
/// there. The two directions are stamped separately — a receive moves the
/// incoming stamp and leaves the outgoing one, and the send does the reverse —
/// and a socket that never attached a health stamps nothing at all.
///
/// The health goes to the socket's own seat here and not through
/// `with_frame_health`, which also starts the region's packet-liveness task:
/// that task writes these same two stamps on its own cadence, and each leg of
/// this test is an attribution — this write moved that direction and no other
/// write moved it — so a second writer would make both legs unattributable.
/// The task's own legs are the two tests below, and the builder's attach is
/// witnessed by `an_idle_region_keeps_both_packet_stamps_moving_without_a_datagram`.
#[tokio::test]
async fn the_counting_socket_stamps_both_frame_health_directions() {
    let health = Arc::new(ferroan_scene::FrameHealth::new());
    // Read the clock once so the process epoch exists, then let it move: 0 is
    // what an unwritten stamp reads as, and the first reading of a fresh epoch
    // is 0, so an assert on "moved" needs a clock that has moved.
    let epoch = ferroan_scene::FrameHealth::now();
    tokio::time::sleep(Duration::from_millis(5)).await;

    let attached = CircuitServer::bind().await.unwrap();
    attached.inner.shared.socket.set_health(Arc::clone(&health));
    let socket = &attached.inner.shared.socket;
    let address = socket.local_addr().unwrap();

    let peer = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    peer.send_to(&[7; 3], address).await.unwrap();
    let mut incoming = [0u8; 8];
    let (size, from) = socket.recv_from(&mut incoming).await.unwrap();
    assert_eq!(size, 3);
    assert_eq!(&incoming[..size], &[7; 3]);
    assert!(
        health.stamps().last_incoming > epoch,
        "the receive did not stamp the incoming direction"
    );
    assert_eq!(
        health.stamps().last_outgoing,
        0,
        "the receive stamped the outgoing direction"
    );

    let before = health.stamps().last_outgoing;
    let sent = socket.send_to(&[9; 2], from).await.unwrap();
    assert_eq!(sent, 2);
    assert!(
        health.stamps().last_outgoing > before,
        "the send did not stamp the outgoing direction"
    );
    // Neither stamp belongs to the socket: the frame's tick is the run loop's and
    // the login is an arrival's.
    assert_eq!(
        health.stamps().last_frame_tick,
        0,
        "a socket stamped the frame's tick"
    );
    assert_eq!(health.stamps().last_login, 0, "a socket stamped a login");

    // A socket with no health attached moves the datagram and stamps nothing.
    let bare = CircuitServer::bind().await.unwrap();
    assert!(
        bare.inner.shared.socket.health().is_none(),
        "a socket built without a health attached one"
    );
    let untouched = health.stamps().last_incoming;
    let address = bare.inner.shared.socket.local_addr().unwrap();
    peer.send_to(&[5; 1], address).await.unwrap();
    let mut buffer = [0u8; 8];
    let (size, _) = bare
        .inner
        .shared
        .socket
        .recv_from(&mut buffer)
        .await
        .unwrap();
    assert_eq!(size, 1);
    assert_eq!(
        health.stamps().last_incoming,
        untouched,
        "a socket with no health stamped the region's"
    );
}

/// Wait until the packet-liveness task has written both directions once, so a
/// test that needs a running task does not sleep a fixed span and redden on a
/// loaded host. Both must be past `epoch`, the clock reading taken before the
/// attach: a fresh epoch's first reading is 0, which is also what an unwritten
/// stamp reads as.
///
/// The bound is two seconds, and the inbound cadence's 4500 ms is not what sets
/// it. What reddens here is a task that never started, that stopped writing one
/// direction, or that never wrote at all. What cannot redden here is a task
/// that defers its first stamps into its loop: tokio's `interval` fires its
/// first tick at once, so the loop stamps both directions on its first poll and
/// no wait tells that apart from a write made before the loop.
async fn both_packet_stamps_written(
    health: &Arc<ferroan_scene::FrameHealth>,
    epoch: u64,
) -> ferroan_scene::frame_health::HealthStamps {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let stamps = health.stamps();
        if stamps.last_incoming > epoch && stamps.last_outgoing > epoch {
            return stamps;
        }
        assert!(
            Instant::now() < deadline,
            "the packet liveness task left a direction unwritten"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Wait for one rewrite of one direction's stamp and answer the value it moved
/// to. `direction` reads that stamp off a stamp set, and `budget` is the wait:
/// the outgoing cadence is 100 ms and the inbound one 4500 ms, so each caller
/// spends about one of its own direction's intervals.
async fn liveness_rewrites(
    health: &Arc<ferroan_scene::FrameHealth>,
    direction: fn(&ferroan_scene::frame_health::HealthStamps) -> u64,
    budget: Duration,
) -> u64 {
    let start = direction(&health.stamps());
    let deadline = Instant::now() + budget;
    while direction(&health.stamps()) == start {
        assert!(
            Instant::now() < deadline,
            "the packet liveness task stopped stamping an idle region"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    direction(&health.stamps())
}

/// An idle region keeps both packet bits, which is what the pin's two LLUDP
/// threads do to it (`LLUDPServer.cs` 1848 and 1894) and what the region's
/// query answers them from (Q690). Nothing is sent to or received from this
/// server and no session opens, so the read loop never starts and the counting
/// socket stamps nothing: every write below is the packet-liveness task's, and
/// each direction is rewritten on its own cadence while no datagram does.
#[tokio::test]
async fn an_idle_region_keeps_both_packet_stamps_moving_without_a_datagram() {
    let health = Arc::new(ferroan_scene::FrameHealth::new());
    let epoch = ferroan_scene::FrameHealth::now();
    tokio::time::sleep(Duration::from_millis(5)).await;
    let server = CircuitServer::bind()
        .await
        .unwrap()
        .with_frame_health(Arc::clone(&health));
    // `with_frame_health` seated the health on the socket, which is what starts
    // the task this test reads. The socket's own per-datagram stamps stand
    // beside it and are the subject of
    // `the_counting_socket_stamps_both_frame_health_directions`.
    assert!(
        server.inner.shared.socket.health().is_some(),
        "with_frame_health did not seat the health on the socket"
    );

    let attached = both_packet_stamps_written(&health, epoch).await;
    // Both cadences, not only the fast one: the inbound thread's 4500 ms is the
    // wait, and the bound four times it is a tick the runtime missed rather
    // than a cadence that stopped.
    let moved = liveness_rewrites(
        &health,
        |stamps| stamps.last_outgoing,
        Duration::from_secs(10),
    )
    .await;
    let inbound = liveness_rewrites(
        &health,
        |stamps| stamps.last_incoming,
        Duration::from_secs(20),
    )
    .await;
    assert!(
        moved > attached.last_outgoing,
        "the cadence did not rewrite the outgoing stamp"
    );
    assert!(
        inbound > attached.last_incoming,
        "the cadence did not rewrite the incoming stamp"
    );
    assert!(
        health.stamps().last_incoming >= attached.last_incoming,
        "the cadence moved the incoming stamp backwards"
    );
    // Neither stamp belongs to the task: the frame's tick is the run loop's
    // and the login is an arrival's.
    assert_eq!(
        health.stamps().last_frame_tick,
        0,
        "the packet liveness task stamped the frame's tick"
    );
    assert_eq!(
        health.stamps().last_login,
        0,
        "the packet liveness task stamped a login"
    );
    // The pair the pin's idle region reads. `note_frame` is the region's frame
    // thread's own tail-of-tick write and the two packet stamps are the task's,
    // so the one stamp written below is the login's *age*, and it stands in for
    // the host the recording was taken on rather than for an activity of this
    // region: the pin reads the bonus off `EnvironmentTickCountSubtract(
    // m_LastLogin)` (Scene.cs 6109–6110), which with no login written is the
    // tick since boot, and `tools/region-health-oracle` refuses to record a case
    // below 300000 ms for exactly that reason (Q805). Ferroan's clock epoch is
    // the process's first reading, so a young process reads an unwritten login
    // as recent; an age past the window is the recorded host's answer.
    let stale_login = ferroan_scene::FrameHealth::now()
        .wrapping_sub(ferroan_scene::frame_health::LOGIN_WINDOW_MS + 1);
    health.note_login(stale_login);
    health.note_frame(ferroan_scene::FrameHealth::now());
    let readout = health.read();
    assert_eq!(
        (readout.health, readout.flags),
        (4, 7),
        "an idle region with a fresh frame does not read the pin's idle pair"
    );
    drop(server);
}

/// The packet-liveness task ends with the server, which is what a restart's
/// dropped circuit server needs and what the pin's threads do not outlive their
/// scene: `CircuitInner`'s `Drop` aborts it, so the stamps stop moving and no
/// task is left running for the life of the process (Q819).
#[tokio::test]
async fn a_dropped_circuit_server_ends_its_packet_liveness_task() {
    let health = Arc::new(ferroan_scene::FrameHealth::new());
    tokio::time::sleep(Duration::from_millis(5)).await;
    let server = CircuitServer::bind()
        .await
        .unwrap()
        .with_frame_health(Arc::clone(&health));
    // The task is running: the stamp moves with no datagram and no session.
    let moved = liveness_rewrites(
        &health,
        |stamps| stamps.last_outgoing,
        Duration::from_secs(10),
    )
    .await;
    drop(server);
    // Ten of the task's own cadences pass with the server gone. A live task
    // rewrites the stamp about ten times in that span, so an unchanged stamp
    // is the abort and not a slow host.
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(
            health.stamps().last_outgoing,
            moved,
            "the server's drop left its packet liveness task stamping"
        );
    }
}

// ---- Q511: the name door, the region-by-name read behind `RegionName` ----

/// A name source that answers with whatever the test queued, in order, and
/// counts every read: the count is how a read that should never spawn is
/// observed, as [`CountingHome`] is for the home leg.
#[derive(Clone)]
struct StubName {
    outcomes: Arc<Mutex<VecDeque<TeleportNameOutcome>>>,
    calls: Arc<AtomicUsize>,
}

impl StubName {
    fn new(outcomes: Vec<TeleportNameOutcome>) -> Self {
        Self {
            outcomes: Arc::new(Mutex::new(outcomes.into())),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl TeleportNameSource for StubName {
    fn region_handle_by_name<'a>(
        &'a self,
        _scope: Uuid,
        _name: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = TeleportNameOutcome> + Send + 'a>> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        let outcome = self
            .outcomes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .pop_front()
            .unwrap_or(TeleportNameOutcome::Failed);
        Box::pin(std::future::ready(outcome))
    }
}

/// A name source whose reads stay in flight until the test releases the gate,
/// as [`HeldHome`] is for the home leg. A closed gate ends the wait the way a
/// finished serve ends the read.
struct HeldName {
    calls: Arc<AtomicUsize>,
    gate: tokio::sync::broadcast::Sender<()>,
}

impl TeleportNameSource for HeldName {
    fn region_handle_by_name<'a>(
        &'a self,
        _scope: Uuid,
        _name: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = TeleportNameOutcome> + Send + 'a>> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        let mut gate = self.gate.subscribe();
        Box::pin(async move {
            let _ = gate.recv().await;
            TeleportNameOutcome::Failed
        })
    }
}

/// The destination the row's own sections carry: `<30, 40, 25>`, `<1, 0, 0>`
/// and `TeleportFlags.ViaLocation`, the pair and the flag every one of the six
/// `os` bodies passes (`LSLSystemAPI.cs` 4531, 4557, 4566, 4587 at Pin10). The
/// read resolves only the handle, so these three ride back on the seat with
/// the answer and the resolved teleport is the one the frame queued.
const NAME_POSITION: [f32; 3] = [30.0, 40.0, 25.0];
const NAME_LOOK: [f32; 3] = [1.0, 0.0, 0.0];
const NAME_FLAGS: u32 = 1 << 4;

/// One `ServerTeleport::RegionName` command through the door, the way the
/// serve loop's seat arm delivers it.
fn name_command(name: &str) -> ServerTeleportCommand {
    ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::RegionName {
        name: name.into(),
        scope: Uuid::from_u128(9),
        position: NAME_POSITION,
        look_at: NAME_LOOK,
        flags: NAME_FLAGS,
    })
}

async fn send_name_command(state: &mut State, io: &FakeIo, expect: &CircuitExpect, name: &str) {
    state
        .server_teleport_command(io, peer(), expect, name_command(name))
        .await
        .unwrap();
}

/// The spawned read's answer, off the seat's own queue.
async fn name_answer(state: &mut State) -> ServerTeleportCommand {
    tokio::time::timeout(Duration::from_secs(5), async {
        state
            .teleport_seat
            .as_mut()
            .expect("the seat")
            .rx
            .recv()
            .await
    })
    .await
    .expect("the spawned read answered")
    .expect("the seat is open")
}

/// The `client.server-teleport-name-reads` drops the process-wide metrics
/// carry, read the way [`queue_drop_count`] reads its own.
fn name_read_drop_count(metrics: &str) -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
        ferroan_diag::CLIENT_SERVER_TELEPORT_NAME_READS
    );
    metrics
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The name door's found answer: the handle the read answered, and the
/// destination the spec carried beside it, ride `teleport_to` whole — the
/// position, the look and the flags are the frame's own and not the read's,
/// and a second frame call for the same agent cannot substitute its own
/// destination between the command and the answer.
///
/// The handle is this region's, the shape the home leg's own found test uses:
/// `teleport_to`'s local path is the one it proves, and a far handle answers
/// `begin_hop_for`'s hop instead, which the home leg does not exercise either.
#[tokio::test]
async fn the_name_door_lands_its_found_with_the_destination_the_spec_carried() {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let source = StubName::new(vec![TeleportNameOutcome::Found(0)]);
    let calls = Arc::clone(&source.calls);
    state.name_source = Some(Arc::new(source));

    send_name_command(&mut state, &io, &expect, "Neighbour Region").await;
    let command = name_answer(&mut state).await;
    match &command {
        ServerTeleportCommand::NameResolved {
            name,
            destination,
            outcome,
        } => {
            assert_eq!(name.as_ref(), "Neighbour Region");
            assert_eq!(*outcome, TeleportNameOutcome::Found(0));
            assert_eq!(destination.position, NAME_POSITION);
            assert_eq!(destination.look_at, NAME_LOOK);
            assert_eq!(destination.flags, NAME_FLAGS);
        }
        other => panic!("the seat carries the read's answer: {other:?}"),
    }
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let local = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportLocal>()
        .unwrap();
    assert_eq!(local.info.position.to_array(), NAME_POSITION);
    assert_eq!(local.info.look_at.to_array(), NAME_LOOK);
    assert_eq!(local.info.teleport_flags, NAME_FLAGS);
    assert_eq!(state.arrival.position, NAME_POSITION);
    assert_eq!(
        *places.lock().unwrap(),
        HashMap::from([(expect.agent_id, NAME_POSITION)])
    );
    assert_eq!(calls.load(Ordering::Acquire), 1, "one read, one answer");
}

/// The name door's other two answers, and the one packet each of them may
/// send: the grid's no-such-region answers the pin's own sentence with the
/// script's name interpolated in it (`Scene.cs` 5414 at Pin10), and a failed
/// read sends nothing at all, as C#'s exception out of the connector
/// (`GridServicesConnector.cs` 320-323, which logs and answers null, reaching
/// a fire-and-forget thread with no catch around `RequestTeleportLocation`)
/// does.
#[tokio::test]
async fn the_name_door_sends_the_pins_sentence_and_is_silent_when_the_read_fails() {
    use ferroan_protocol::msgs::TeleportFailed;
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let cases: Vec<(TeleportNameOutcome, Option<&str>)> = vec![
        (
            TeleportNameOutcome::NotFound,
            Some("The region 'NoSuchRegion' could not be found."),
        ),
        (TeleportNameOutcome::Failed, None),
    ];
    for (outcome, reason) in cases {
        let (mut state, expect, io) = seated_teleport(region.clone());
        let hub = ServerTeleportHub::new();
        state.teleport_seat = Some(hub.seat(expect.agent_id));
        let source = StubName::new(vec![outcome]);
        let calls = Arc::clone(&source.calls);
        state.name_source = Some(Arc::new(source));
        send_name_command(&mut state, &io, &expect, "NoSuchRegion").await;
        let command = name_answer(&mut state).await;
        assert!(
            matches!(command, ServerTeleportCommand::NameResolved { outcome: seen, .. } if seen == outcome),
            "the seat carries the read's answer: {command:?}"
        );
        state
            .server_teleport_command(&io, peer(), &expect, command)
            .await
            .unwrap();
        release_throttled(&mut state, &io).await;
        match reason {
            Some(reason) => {
                assert_eq!(message_ids(&io), vec![TeleportFailed::ID]);
                let bytes = io.sent.lock().unwrap().last().unwrap().clone();
                let failed = parse_packet(&bytes)
                    .unwrap()
                    .decode::<TeleportFailed>()
                    .unwrap();
                assert_eq!(failed.info.agent_id, expect.agent_id);
                // A literal, so the sentence the production sends is checked
                // against the pin's own interpolation and not assumed by it.
                assert_eq!(ferroan_protocol::field_str(&failed.info.reason), reason);
            }
            None => assert!(message_ids(&io).is_empty(), "the failed read is silent"),
        }
        assert_eq!(calls.load(Ordering::Acquire), 1, "one read per command");
    }
}

/// The name door's concurrent-read bound (`client.server-teleport-name-reads`):
/// a command drained into a read has left the seat queue, so the queue's own
/// bound does not bound the reads — the circuit counts its in-flight reads and
/// drops the command past the cap with a readout and no packet. Sixteen reads
/// hold on the gate; the seventeenth command spawns none.
#[tokio::test]
async fn the_name_door_bounds_its_concurrent_reads() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, expect, io) = seated_teleport(region);
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let (gate, _receiver) = tokio::sync::broadcast::channel::<()>(16);
    let name = Arc::new(HeldName {
        calls: Arc::new(AtomicUsize::new(0)),
        gate: gate.clone(),
    });
    let calls = Arc::clone(&name.calls);
    state.name_source = Some(name);

    for _ in 0..MAX_NAME_READS {
        send_name_command(&mut state, &io, &expect, "Neighbour Region").await;
    }
    let before = name_read_drop_count(&ferroan_diag::metrics());
    // The seventeenth is past the cap: dropped with a readout, no packet, and
    // no read spawned for it.
    send_name_command(&mut state, &io, &expect, "Neighbour Region").await;
    assert!(
        message_ids(&io).is_empty(),
        "the dropped command sends no packet"
    );
    for _ in 0..1000 {
        if name_read_drop_count(&ferroan_diag::metrics()) > before {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        name_read_drop_count(&ferroan_diag::metrics()),
        before + 1,
        "the dropped read reports its own limit id"
    );
    // Every spawned read arrives and waits on the gate...
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) >= MAX_NAME_READS {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        MAX_NAME_READS,
        "the cap holds: no read spawned past it"
    );
    // ...and the gate releases them: every read frees its slot.
    gate.send(()).unwrap();
    for _ in 0..MAX_NAME_READS {
        let command = name_answer(&mut state).await;
        assert!(matches!(
            command,
            ServerTeleportCommand::NameResolved {
                outcome: TeleportNameOutcome::Failed,
                ..
            }
        ));
    }
    for _ in 0..1000 {
        if state.name_reads.load(Ordering::Acquire) == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.name_reads.load(Ordering::Acquire),
        0,
        "every read freed its slot"
    );
}

/// The two legs that answer before any read: the child refusal `Teleport`
/// carries and `RequestTeleportLocation` does not (a child agent is a copy and
/// the module tells its own client, 619-627), and the call with neither a name
/// source nor a seat, which has nowhere to resolve. Both are silent, and the
/// seat and the source are installed in the second case on purpose so that a
/// wiring which dropped the guard would fall through to a read that counts and
/// reddens the assertion.
#[tokio::test]
async fn the_name_door_refuses_a_child_and_a_missing_source_before_the_read() {
    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);

    // No source and no seat: the command has nowhere to resolve.
    let (mut state, expect, io) = seated_teleport(region.clone());
    send_name_command(&mut state, &io, &expect, "Neighbour Region").await;
    assert!(
        message_ids(&io).is_empty(),
        "an unresolvable call is silent"
    );
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.name_reads.load(Ordering::Acquire),
        0,
        "an unresolvable call takes no slot"
    );

    // A child, with the seat and a counting source installed beside it.
    let slot = crate::return_hop::ReturnSlot::new(true);
    let config = ArrivalConfig {
        teleport: Some(region),
        return_slot: Some(slot),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let calls = Arc::new(AtomicUsize::new(0));
    state.name_source = Some(Arc::new(CountingName {
        calls: Arc::clone(&calls),
    }));
    let io = FakeIo::default();
    send_name_command(&mut state, &io, &expect, "Neighbour Region").await;
    assert!(
        message_ids(&io).is_empty(),
        "a child agent is told nothing by this leg"
    );
    // The read leaves on a spawned task, so the count is only a proof after
    // the runtime has had the chance to run it: a guard that were dropped
    // would spawn, take the circuit's slot and count here, and a test that
    // asserted the zero straight after the command would pass either way.
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) > 0 || state.name_reads.load(Ordering::Acquire) > 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        0,
        "the child guard runs before the read"
    );
    assert_eq!(
        state.name_reads.load(Ordering::Acquire),
        0,
        "the child guard takes no slot"
    );
}

/// A name source that counts its reads and answers `Failed` at once, the shape
/// [`CountingHome`] has for the home leg.
struct CountingName {
    calls: Arc<AtomicUsize>,
}

impl TeleportNameSource for CountingName {
    fn region_handle_by_name<'a>(
        &'a self,
        _scope: Uuid,
        _name: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = TeleportNameOutcome> + Send + 'a>> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        Box::pin(std::future::ready(TeleportNameOutcome::Failed))
    }
}

// ---- Q482e: the landmark door, the region-by-uuid read behind `Landmark` ----

/// A landmark source that answers with whatever the test queued, in order, and
/// counts every read, the shape [`StubName`] has for the name leg.
#[derive(Clone)]
struct StubLandmark {
    outcomes: Arc<Mutex<VecDeque<LandmarkRegionOutcome>>>,
    calls: Arc<AtomicUsize>,
    /// Every `region_id` the read was asked for, in order: the pin passes the
    /// landmark's own `RegionID` and the null scope
    /// (`EntityTransferModule.cs` 1652 at Pin10), and the scope is not this
    /// trait's parameter, so the id is the only argument worth observing.
    asked: Arc<Mutex<Vec<Uuid>>>,
}

impl StubLandmark {
    fn new(outcomes: Vec<LandmarkRegionOutcome>) -> Self {
        Self {
            outcomes: Arc::new(Mutex::new(outcomes.into())),
            calls: Arc::new(AtomicUsize::new(0)),
            asked: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl LandmarkRegionSource for StubLandmark {
    fn region_by_uuid(
        &self,
        region_id: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = LandmarkRegionOutcome> + Send + '_>>
    {
        self.calls.fetch_add(1, Ordering::AcqRel);
        self.asked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(region_id);
        let outcome = self
            .outcomes
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .pop_front()
            .unwrap_or(LandmarkRegionOutcome::Failed);
        Box::pin(std::future::ready(outcome))
    }
}

/// A landmark source whose reads stay in flight until the test releases the
/// gate, as [`HeldName`] is for the name leg.
struct HeldLandmark {
    calls: Arc<AtomicUsize>,
    gate: tokio::sync::broadcast::Sender<()>,
}

impl LandmarkRegionSource for HeldLandmark {
    fn region_by_uuid(
        &self,
        _region_id: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = LandmarkRegionOutcome> + Send + '_>>
    {
        self.calls.fetch_add(1, Ordering::AcqRel);
        let mut gate = self.gate.subscribe();
        Box::pin(async move {
            let _ = gate.recv().await;
            LandmarkRegionOutcome::Failed
        })
    }
}

/// A landmark source that counts its reads and answers `Failed` at once, the
/// shape [`CountingName`] has for the name leg.
struct CountingLandmark {
    calls: Arc<AtomicUsize>,
}

impl LandmarkRegionSource for CountingLandmark {
    fn region_by_uuid(
        &self,
        _region_id: Uuid,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = LandmarkRegionOutcome> + Send + '_>>
    {
        self.calls.fetch_add(1, Ordering::AcqRel);
        Box::pin(std::future::ready(LandmarkRegionOutcome::Failed))
    }
}

/// The landmark's own region identifier, the argument the read takes.
const LANDMARK_REGION_ID: Uuid = Uuid::from_u128(21);
/// `AssetLandmark.RegionHandle` the two reducing tests carry: world location
/// (1088, 1056), which is 64 m east and 32 m north of the row the grid answers
/// and so reduces inside it.
const LANDMARK_HANDLE: u64 = (1088u64 << 32) | 1056;
/// `AssetLandmark.Position` inside that rectangle: the pin reduces it to
/// `[94, 72, 25]` (1660-1662) and keeps it whole when the reduction fails
/// (1665-1667).
const LANDMARK_POSITION: [f32; 3] = [30.0, 40.0, 25.0];
const LANDMARK_LOOK: [f32; 3] = [1.0, 0.0, 0.0];
/// The handle the grid's row carries, `Util.UIntsToLong` over the seated
/// region's own world location (`IGridService.cs` 496-499). It is the
/// destination, and it is this region's handle, so `teleport_to` takes its
/// local path — the one the name leg's found test proves and a far handle
/// would answer with a hop instead.
const LANDMARK_ROW_HANDLE: u64 = (1024u64 << 32) | 1024;
/// The row's rectangle, in the `Found` answer the two reducing tests queue.
const LANDMARK_ROW: LandmarkRegionOutcome = LandmarkRegionOutcome::Found {
    handle: LANDMARK_ROW_HANDLE,
    world_x: 1024,
    world_y: 1024,
    size_x: 256.,
    size_y: 256.,
};

/// One `ServerTeleport::Landmark` command through the door, the way the serve
/// loop's seat arm delivers it.
fn landmark_command(region_handle: u64, position: [f32; 3]) -> ServerTeleportCommand {
    ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Landmark {
        region_id: LANDMARK_REGION_ID,
        region_handle,
        position,
        look_at: LANDMARK_LOOK,
    })
}

async fn send_landmark_command(
    state: &mut State,
    io: &FakeIo,
    expect: &CircuitExpect,
    region_handle: u64,
    position: [f32; 3],
) {
    state
        .server_teleport_command(
            io,
            peer(),
            expect,
            landmark_command(region_handle, position),
        )
        .await
        .unwrap();
}

/// The spawned read's answer, off the seat's own queue, as [`name_answer`] is.
async fn landmark_answer(state: &mut State) -> ServerTeleportCommand {
    tokio::time::timeout(Duration::from_secs(5), async {
        state
            .teleport_seat
            .as_mut()
            .expect("the seat")
            .rx
            .recv()
            .await
    })
    .await
    .expect("the spawned read answered")
    .expect("the seat is open")
}

/// The `client.server-teleport-landmark-reads` drops the process-wide metrics
/// carry, read the way [`name_read_drop_count`] reads its own.
fn landmark_read_drop_count(metrics: &str) -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
        ferroan_diag::CLIENT_SERVER_TELEPORT_LANDMARK_READS
    );
    metrics
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The seated region the landmark tests use: world location (1024, 1024) and
/// the 256 m square [`TeleportRegion::flat`] gives, which the flat shape
/// cannot express and the reduction needs — a rectangle at the origin would
/// reduce every landmark handle to itself and prove nothing about the
/// difference between the landmark's position and the offset.
fn seated_landmark_region() -> crate::teleport::TeleportRegion {
    crate::teleport::TeleportRegion {
        world_x: 1024,
        world_y: 1024,
        ..crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0])
    }
}

/// The landmark door's reducing branch (`EntityTransferModule.cs` 1660-1663):
/// the row the grid answers carries the handle the teleport goes to and the
/// rectangle the landmark's position is reduced against, and the packet carries
/// the **offset** and not the landmark's own position — 64 m east and 32 m
/// north of the row's origin, so `[30, 40, 25]` lands at `[94, 72, 25]`. The
/// flags are the module's own pair, `SetLastToTarget | ViaLandmark`
/// (`Constants.cs` 116, 120), which the spec carries no room for and this arm
/// adds.
#[tokio::test]
async fn the_landmark_door_lands_the_reduced_offset_and_the_modules_flags() {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    let (mut state, expect, io) = seated_teleport(seated_landmark_region());
    let places = Arc::new(Mutex::new(HashMap::new()));
    state.login_scene = Some(recording_scene(Arc::clone(&places)));
    let hub = ServerTeleportHub::new();
    state.teleport_seat = Some(hub.seat(expect.agent_id));
    let source = StubLandmark::new(vec![LANDMARK_ROW]);
    let calls = Arc::clone(&source.calls);
    let asked = Arc::clone(&source.asked);
    state.landmark_source = Some(Arc::new(source));

    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    let command = landmark_answer(&mut state).await;
    match &command {
        ServerTeleportCommand::LandmarkResolved {
            destination,
            outcome,
        } => {
            assert_eq!(*outcome, LANDMARK_ROW);
            // The landmark's own handle and position ride back whole: the
            // reduction reads them against a rectangle the circuit does not
            // hold, and a second frame call for the same agent cannot
            // substitute its own destination between the command and the
            // answer.
            assert_eq!(destination.region_id, LANDMARK_REGION_ID);
            assert_eq!(destination.region_handle, LANDMARK_HANDLE);
            assert_eq!(destination.position, LANDMARK_POSITION);
            assert_eq!(destination.look_at, LANDMARK_LOOK);
        }
        other => panic!("the seat carries the read's answer: {other:?}"),
    }
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let local = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportLocal>()
        .unwrap();
    // The offset, not the landmark's position: `1088 - 1024 + 30` and
    // `1056 - 1024 + 40`, both inside the row's 256 m square.
    assert_eq!(local.info.position.to_array(), [94.0, 72.0, 25.0]);
    assert_eq!(local.info.look_at.to_array(), LANDMARK_LOOK);
    assert_eq!(
        local.info.teleport_flags,
        crate::teleport::SET_LAST_TO_TARGET | crate::teleport::VIA_LANDMARK,
        "the module's pair, which the spec carries no field for"
    );
    assert_eq!(state.arrival.position, [94.0, 72.0, 25.0]);
    assert_eq!(
        *places.lock().unwrap(),
        HashMap::from([(expect.agent_id, [94.0, 72.0, 25.0])])
    );
    assert_eq!(
        *asked.lock().unwrap(),
        vec![LANDMARK_REGION_ID],
        "the read is asked for the landmark's own region id"
    );
    assert_eq!(calls.load(Ordering::Acquire), 1, "one read, one answer");
}

/// The landmark door's other branch (1665-1667): a landmark whose region has
/// moved since it was written carries a handle the row no longer answers, the
/// compare fails, and the pin keeps the landmark's own position —
/// `else //region may had move to other grid slot. assume the lm position is
/// good`. The packet then carries `[30, 40, 25]` whole, which is also inside
/// the seated region, so the local path still answers.
#[tokio::test]
async fn the_landmark_door_keeps_the_landmark_position_when_the_reduction_fails() {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    let (mut state, expect, io) = seated_teleport(seated_landmark_region());
    // The local path needs the scene to answer the move, as the name leg's
    // found test installs it: without one `teleport_to` answers
    // `Could not process the teleport` when `teleport_scene` refuses, and
    // proves nothing here.
    state.login_scene = Some(recording_scene(Arc::new(Mutex::new(HashMap::new()))));
    state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
    state.landmark_source = Some(Arc::new(StubLandmark::new(vec![LANDMARK_ROW])));

    // A handle 1024 m east and 2048 m north of the row: `2048 - 1024 + 30` is
    // outside the row's square, so the compare fails.
    let moved = (2048u64 << 32) | 3072;
    send_landmark_command(&mut state, &io, &expect, moved, LANDMARK_POSITION).await;
    let command = landmark_answer(&mut state).await;
    state
        .server_teleport_command(&io, peer(), &expect, command)
        .await
        .unwrap();
    release_throttled(&mut state, &io).await;
    assert_eq!(message_ids(&io), vec![TeleportStart::ID, TeleportLocal::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let local = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportLocal>()
        .unwrap();
    assert_eq!(
        local.info.position.to_array(),
        LANDMARK_POSITION,
        "the compare failed, so the landmark's own position is the destination"
    );
    assert_eq!(
        local.info.teleport_flags,
        crate::teleport::SET_LAST_TO_TARGET | crate::teleport::VIA_LANDMARK,
        "the failed branch carries the same pair (1667)"
    );
}

/// The landmark door's two non-teleport answers, and the one packet each of
/// them may send. A grid miss is the pin's own sentence with no interpolation —
/// `SendTeleportFailed("Landmark region not found")`
/// (`EntityTransferModule.cs` 1656 at Pin10), unlike the name leg's, which
/// `Scene.cs` 5415 builds with the script's name in it. A failed read sends
/// nothing, which is where this leg parts from the pin: C#'s connector catches
/// its own transport failure and answers null (`GridServicesConnector.cs`
/// 229-248), and a null is the miss at 1653, so the pin sends the same
/// sentence. [`LandmarkRegionOutcome::Failed`] records that split and the
/// circuit follows the two sibling doors rather than settling it alone.
#[tokio::test]
async fn the_landmark_door_sends_the_pins_sentence_and_is_silent_when_the_read_fails() {
    use ferroan_protocol::msgs::TeleportFailed;
    let cases: Vec<(LandmarkRegionOutcome, Option<&str>)> = vec![
        (
            LandmarkRegionOutcome::NotFound,
            Some("Landmark region not found"),
        ),
        (LandmarkRegionOutcome::Failed, None),
    ];
    for (outcome, reason) in cases {
        let (mut state, expect, io) = seated_teleport(seated_landmark_region());
        state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
        let source = StubLandmark::new(vec![outcome]);
        let calls = Arc::clone(&source.calls);
        let asked = Arc::clone(&source.asked);
        state.landmark_source = Some(Arc::new(source));
        send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
        let command = landmark_answer(&mut state).await;
        assert!(
            matches!(command, ServerTeleportCommand::LandmarkResolved { outcome: seen, .. } if seen == outcome),
            "the seat carries the read's answer: {command:?}"
        );
        state
            .server_teleport_command(&io, peer(), &expect, command)
            .await
            .unwrap();
        release_throttled(&mut state, &io).await;
        match reason {
            Some(reason) => {
                assert_eq!(message_ids(&io), vec![TeleportFailed::ID]);
                let bytes = io.sent.lock().unwrap().last().unwrap().clone();
                let failed = parse_packet(&bytes)
                    .unwrap()
                    .decode::<TeleportFailed>()
                    .unwrap();
                assert_eq!(failed.info.agent_id, expect.agent_id);
                // A literal, so the sentence the production sends is checked
                // against the pin's own and not assumed by it.
                assert_eq!(ferroan_protocol::field_str(&failed.info.reason), reason);
            }
            None => assert!(message_ids(&io).is_empty(), "the failed read is silent"),
        }
        assert_eq!(
            *asked.lock().unwrap(),
            vec![LANDMARK_REGION_ID],
            "the miss is answered for the region the landmark named"
        );
        assert_eq!(calls.load(Ordering::Acquire), 1, "one read per command");
    }
}

/// The landmark door's concurrent-read bound
/// (`client.server-teleport-landmark-reads`), the argument
/// [`the_name_door_bounds_its_concurrent_reads`] makes one step further along
/// the pin's path: a command drained into a read has left the seat queue, so
/// the queue's own bound does not bound the reads, and the circuit counts its
/// in-flight reads and drops the command past the cap with a readout and no
/// packet. Sixteen reads hold on the gate; the seventeenth spawns none.
#[tokio::test]
async fn the_landmark_door_bounds_its_concurrent_reads() {
    let (mut state, expect, io) = seated_teleport(seated_landmark_region());
    state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
    let (gate, _receiver) = tokio::sync::broadcast::channel::<()>(16);
    let landmark = Arc::new(HeldLandmark {
        calls: Arc::new(AtomicUsize::new(0)),
        gate: gate.clone(),
    });
    let calls = Arc::clone(&landmark.calls);
    state.landmark_source = Some(landmark);

    for _ in 0..MAX_LANDMARK_READS {
        send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    }
    let before = landmark_read_drop_count(&ferroan_diag::metrics());
    // The seventeenth is past the cap: dropped with a readout, no packet, and
    // no read spawned for it.
    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    assert!(
        message_ids(&io).is_empty(),
        "the dropped command sends no packet"
    );
    for _ in 0..1000 {
        if landmark_read_drop_count(&ferroan_diag::metrics()) > before {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        landmark_read_drop_count(&ferroan_diag::metrics()),
        before + 1,
        "the dropped read reports its own limit id"
    );
    // Every spawned read arrives and waits on the gate...
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) >= MAX_LANDMARK_READS {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        MAX_LANDMARK_READS,
        "the cap holds: no read spawned past it"
    );
    // ...and the gate releases them: every read frees its slot.
    gate.send(()).unwrap();
    for _ in 0..MAX_LANDMARK_READS {
        let command = landmark_answer(&mut state).await;
        assert!(matches!(
            command,
            ServerTeleportCommand::LandmarkResolved {
                outcome: LandmarkRegionOutcome::Failed,
                ..
            }
        ));
    }
    for _ in 0..1000 {
        if state.landmark_reads.load(Ordering::Acquire) == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.landmark_reads.load(Ordering::Acquire),
        0,
        "every read freed its slot"
    );
}

/// The two legs that answer before any read and send nothing, as
/// [`the_name_door_refuses_a_child_and_a_missing_source_before_the_read`]
/// makes them: the child refusal the pin's guard at `EntityTransferModule.cs`
/// 1649 carries for a child that is not in transit — which returns silently
/// and so sends no packet, unlike `Teleport`'s own child leg (620-627) — and
/// the call with neither a landmark source nor a seat, which has nowhere to
/// resolve. Both are silent, and the seat and the source are installed in
/// the second case on purpose so that a wiring which dropped a guard would
/// fall through to a read that counts and reddens the assertion. The
/// in-transit agent is not one of them: the script path this door serves
/// reaches `Scene.RequestTeleportLandmark`, which answers that state before
/// the module (`Scene.cs` 5466-5469), and
/// [`the_landmark_door_answers_the_in_transit_agent_before_the_read`]
/// measures the sentence.
#[tokio::test]
async fn the_landmark_door_refuses_before_the_read_and_is_silent() {
    // No source and no seat: the command has nowhere to resolve.
    let (mut state, expect, io) = seated_teleport(seated_landmark_region());
    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    assert!(
        message_ids(&io).is_empty(),
        "an unresolvable call is silent"
    );
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        state.landmark_reads.load(Ordering::Acquire),
        0,
        "an unresolvable call takes no slot"
    );

    // A child, with the seat and a counting source installed beside it.
    let slot = crate::return_hop::ReturnSlot::new(true);
    let config = ArrivalConfig {
        teleport: Some(seated_landmark_region()),
        return_slot: Some(slot),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
    let calls = Arc::new(AtomicUsize::new(0));
    state.landmark_source = Some(Arc::new(CountingLandmark {
        calls: Arc::clone(&calls),
    }));
    let io = FakeIo::default();
    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    assert!(
        message_ids(&io).is_empty(),
        "a child agent is told nothing by this leg"
    );
    // The read leaves on a spawned task, so the count is only a proof after the
    // runtime has had the chance to run it: a guard that were dropped would
    // spawn, take the circuit's slot and count here.
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) > 0 || state.landmark_reads.load(Ordering::Acquire) > 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        0,
        "the child guard runs before the read"
    );
    assert_eq!(
        state.landmark_reads.load(Ordering::Acquire),
        0,
        "the child guard takes no slot"
    );
}

/// The landmark door's in-transit refusal, ahead of the read: the script
/// path this leg serves reaches `Scene.RequestTeleportLandmark`
/// (`Scene.cs` 5453-5472 at Pin10), which answers an agent already in
/// transit with its own sentence (5466-5469) and returns before the module —
/// so no grid read starts. `Scene` does not look at the child flag, so the
/// sentence goes out for a child in transit too. The seat and a counting
/// source are installed on purpose in both cases: a wiring that dropped the
/// guard, or one that ran the child guard first as the module's own 1649
/// would order it, would fall through to a read that counts and reddens the
/// assertion, or answer a child in transit with the silence the wrapper
/// does not carry.
#[tokio::test]
async fn the_landmark_door_answers_the_in_transit_agent_before_the_read() {
    use ferroan_protocol::msgs::TeleportFailed;
    // An agent already in transit, with the seat and a counting source
    // installed beside it.
    let (mut state, expect, io) = seated_teleport(seated_landmark_region());
    state.in_transit = true;
    state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
    let calls = Arc::new(AtomicUsize::new(0));
    state.landmark_source = Some(Arc::new(CountingLandmark {
        calls: Arc::clone(&calls),
    }));
    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    assert_eq!(message_ids(&io), vec![TeleportFailed::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let failed = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportFailed>()
        .unwrap();
    assert_eq!(failed.info.agent_id, expect.agent_id);
    // The pin's own sentence (`Scene.cs` 5468 at Pin10, the two spaces and
    // all), a literal so the constant is checked rather than assumed.
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        "Previous teleport process incomplete.  Please retry shortly."
    );
    // The read leaves on a spawned task, so the count is only a proof after
    // the runtime has had the chance to run it: a guard that were dropped
    // would spawn, take the circuit's slot and count here.
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) > 0 || state.landmark_reads.load(Ordering::Acquire) > 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        0,
        "the in-transit guard runs before the read"
    );
    assert_eq!(
        state.landmark_reads.load(Ordering::Acquire),
        0,
        "the in-transit guard takes no slot"
    );

    // A child already in transit: `Scene` does not look at the child flag,
    // so the same sentence goes out and the same read does not start.
    let slot = crate::return_hop::ReturnSlot::new(true);
    let config = ArrivalConfig {
        teleport: Some(seated_landmark_region()),
        return_slot: Some(slot),
        ..ArrivalConfig::default()
    };
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), config);
    state.peer = Some(peer());
    state.in_transit = true;
    state.teleport_seat = Some(ServerTeleportHub::new().seat(expect.agent_id));
    let calls = Arc::new(AtomicUsize::new(0));
    state.landmark_source = Some(Arc::new(CountingLandmark {
        calls: Arc::clone(&calls),
    }));
    let io = FakeIo::default();
    send_landmark_command(&mut state, &io, &expect, LANDMARK_HANDLE, LANDMARK_POSITION).await;
    assert_eq!(message_ids(&io), vec![TeleportFailed::ID]);
    let bytes = io.sent.lock().unwrap().last().unwrap().clone();
    let failed = parse_packet(&bytes)
        .unwrap()
        .decode::<TeleportFailed>()
        .unwrap();
    assert_eq!(failed.info.agent_id, expect.agent_id);
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        "Previous teleport process incomplete.  Please retry shortly."
    );
    for _ in 0..1000 {
        if calls.load(Ordering::Acquire) > 0 || state.landmark_reads.load(Ordering::Acquire) > 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        calls.load(Ordering::Acquire),
        0,
        "the child guard does not swallow the in-transit sentence"
    );
    assert_eq!(
        state.landmark_reads.load(Ordering::Acquire),
        0,
        "the in-transit child takes no slot"
    );
}

// The Q735 Xfer decode arms: the three viewer messages the circuit posts to
// the frame, and the walk they start end to end. The pin's handlers read
// only what these tests put on the wire and no more: `HandleRequestXfer`
// (`LLClientView.cs` 10348-10352) takes the id and the name through
// `Util.FieldToString` (`Util.cs` 1659-1740, the trailing byte the viewer's
// fixed-length name field pads with), and sizes its burst from this
// circuit's own task drip and ping (`XferModule.cs` 269-270 reading
// `GetThrottleSetting(4)`, `LLUDPClient.cs` 771-777, and `PingTimeMS`, 173-183)
// — the readings the frame thread cannot take. `HandleConfirmXferPacket`
// (10360-10364) keeps the packet number's high bit for the module to mask
// (`XferModule.cs` 441); `HandleAbortXfer` (10366-10370) reads the id.
//
// The walk test is the row's closing sentence — "closes on a download the
// viewer requests, on the bytes the viewer receives" — through the real
// path: a `RequestXfer` datagram on the socket, the frame's machine, the
// chunk on the viewer's feed, and a `SendXferPacket` datagram back with the
// flag byte clear and the coding plain, as the pin's hand-built header is
// (`LLClientView.cs` 2991-2996, "Xfer control must provide reliabialty").
// The byte-for-byte match against the pin's own buffers lives in
// `fixtures/xfer` and the replay test beside it; what this test adds is the
// wiring, the reliable bit and the message number.

/// A distinct rate per channel, so a decode arm that read the wrong slot
/// would post a different number. The task rate is the pin's default
/// reading (`ThrottleRates.cs` 49) doubled past the 18500 default.
fn xfer_blob() -> Vec<u8> {
    let rates = [
        1_000.0_f32,
        2_000.0,
        3_000.0,
        4_000.0,
        37_000.0,
        6_000.0,
        7_000.0,
    ];
    let mut blob = Vec::with_capacity(28);
    for rate in rates {
        // `set_throttles` scales by 0.125, so the blob holds the rate times
        // eight (throttle.rs 372-402).
        blob.extend_from_slice(&(rate * 8.0).to_le_bytes());
    }
    blob
}

#[tokio::test]
async fn a_request_xfer_decodes_to_the_frame_post_with_the_circuits_own_readings() {
    use ferroan_protocol::msgs::RequestXfer;

    let expect = identity(Uuid::from_u128(9));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.throttle.set_throttles(&xfer_blob(), 1.0);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut request = RequestXfer::default();
    request.xfer_id.id = 100;
    // The viewer's name field is fixed-length and NUL-padded; the handler
    // reads it through FieldToString, which drops the last byte (1700).
    request.xfer_id.filename = b"terrain-ish\0".to_vec();
    // The upload-direction fields the handler does not read (10348-10352):
    // set them to distinct values so a misread position would show.
    request.xfer_id.file_path = 2;
    request.xfer_id.delete_on_completion = true;
    request.xfer_id.use_big_packets = true;
    request.xfer_id.v_file_id = Uuid::from_u128(7);
    request.xfer_id.v_file_type = -3;
    handle_packet(&mut state, &io, &expect, &wire(&request, 4, &[])).await;

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post: {seen:?}");
    let SceneCall::XferRequest {
        xfer_id,
        file_name,
        task_throttle,
        ping_ms,
    } = &seen[0]
    else {
        panic!("expected an xfer request post, got {:?}", seen[0]);
    };
    assert_eq!(*xfer_id, 100);
    assert_eq!(file_name, "terrain-ish", "the name through FieldToString");
    let drips = state
        .throttle
        .requested_drips()
        .expect("the test set the throttle blob");
    assert_eq!(
        *task_throttle, drips[TASK] as i64,
        "the task channel's requested drip, not another's"
    );
    assert_ne!(
        drips[TASK], drips[LAND],
        "the blob keeps the channels apart"
    );
    assert_eq!(
        *ping_ms,
        i64::from(state.ping_ms),
        "the ping the circuit's EMA tracks"
    );
}

#[tokio::test]
async fn a_confirm_xfer_packet_decodes_with_its_high_bit_intact() {
    use ferroan_protocol::msgs::ConfirmXferPacket;

    let expect = identity(Uuid::from_u128(9));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut confirm = ConfirmXferPacket::default();
    confirm.xfer_id.id = 101;
    // The ack of the last packet, high bit on: the module masks it
    // (XferModule.cs 441), the circuit does not.
    confirm.xfer_id.packet = 2 | 0x8000_0000;
    handle_packet(&mut state, &io, &expect, &wire(&confirm, 5, &[])).await;

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post: {seen:?}");
    let SceneCall::XferConfirm { xfer_id, packet } = &seen[0] else {
        panic!("expected an xfer confirm post, got {:?}", seen[0]);
    };
    assert_eq!(*xfer_id, 101);
    assert_eq!(*packet, 2 | 0x8000_0000, "the high bit rides to the module");
}

#[tokio::test]
async fn an_abort_xfer_decodes_to_the_frame_post() {
    use ferroan_protocol::msgs::AbortXfer;

    let expect = identity(Uuid::from_u128(9));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut abort = AbortXfer::default();
    abort.xfer_id.id = 102;
    abort.xfer_id.result = 5;
    handle_packet(&mut state, &io, &expect, &wire(&abort, 6, &[])).await;

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post: {seen:?}");
    let SceneCall::XferAbort { xfer_id } = &seen[0] else {
        panic!("expected an xfer abort post, got {:?}", seen[0]);
    };
    assert_eq!(*xfer_id, 102);
}

/// The 18 `SendXferPacket` datagram of an upload (Q738, P5.18g) posts the
/// upload's packet with the number and the payload the circuit decoded.
/// `HandleSendXferPacket` (`LLClientView.cs` 10354-10358) reads the id, the
/// packet number and `DataPacket.Data` and raises `OnXferReceive`, which the
/// region's upload subscribed on the client that asked
/// (`EstateManagementModule.cs` 1845)
/// and the download did not, so this post is the upload's and the `RequestXfer` above
/// is the download's. The number keeps the viewer's last-packet bit: 10357
/// passes it as it arrived and the machine's own `LastPacket` test
/// (`EstateTerrainXferHandler.cs` 42, 130) reads it that way, so masking it
/// here would complete an upload one packet early. The template marks the
/// message `NotTrusted` and it carries no `AgentData`, so no id check ran above;
/// the client the circuit received it on rides the post instead, which is what
/// 1845's per-client subscription does and what the frame compares against the
/// place's viewer.
#[tokio::test]
async fn a_send_xfer_packet_decodes_to_the_upload_post() {
    use ferroan_protocol::msgs::SendXferPacket;

    let expect = identity(Uuid::from_u128(9));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut packet = SendXferPacket::default();
    // `Util.GetNextXferID`'s first id (`Util.cs` 159, 691-700), which is what
    // the region's own machine hands out for a begun upload.
    packet.xfer_id.id = 5000;
    packet.xfer_id.packet = 2 | 0x8000_0000;
    packet.data_packet.data = vec![1, 2, 3];
    handle_packet(&mut state, &io, &expect, &wire(&packet, 7, &[])).await;

    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(seen.len(), 1, "one post: {seen:?}");
    let SceneCall::XferUploadPacket {
        xfer_id,
        packet,
        data,
    } = &seen[0]
    else {
        panic!("expected an upload post, got {:?}", seen[0]);
    };
    assert_eq!(*xfer_id, 5000);
    assert_eq!(
        *packet,
        2 | 0x8000_0000,
        "the high bit rides to the machine, as 10357 passes it"
    );
    assert_eq!(data, &[1_u8, 2, 3], "the payload as the circuit decoded it");
}

/// The region's feed adapter, narrowed to the upload's three datagrams: it
/// forwards the ask, the acks and the abort and drops the rest, the way
/// `XferFeed` below narrows the download's.
struct UploadFeed {
    inner: Arc<ferroan_scene::terse::ViewerFeed>,
}

impl crate::EntityUpdates for UploadFeed {
    fn has_updates(&self) -> bool {
        self.inner.has_avatar_terse()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        for block in self.inner.take_terse(batch.budget()) {
            batch.push_terse(&block);
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket> {
        self.inner
            .take_avatar_packets(max)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::RequestXfer(ask) => {
                    Some(AvatarPacket::RequestXfer(ask))
                }
                ferroan_scene::AvatarPacket::XferConfirm(confirm) => {
                    Some(AvatarPacket::XferConfirm(confirm))
                }
                ferroan_scene::AvatarPacket::XferAbort(abort) => {
                    Some(AvatarPacket::XferAbort(abort))
                }
                _ => None,
            })
            .collect()
    }

    fn take_land_pass(&self) -> bool {
        self.inner.take_land_pass()
    }
}

/// A region with one attached viewer, the upload's feed adapter on it, and the
/// frame it belongs to, so a test can begin an upload and pump the datagrams
/// the region sends back. The frame runs without a terrain map: the three
/// datagrams below are all decided before the load, and the no-map path is
/// `scene_terrain_upload.rs`'s own witness.
struct UploadWalk {
    state: State,
    frame: Arc<ferroan_scene::TerrainFrame>,
    io: FakeIo,
    agent: Uuid,
}

impl UploadWalk {
    async fn new(agent: Uuid) -> Self {
        let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().unwrap());
        let feed = frame.new_feed();
        let wake = feed.wake();
        let link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(true.into()),
            circuit_open: Arc::new(true.into()),
            look: Arc::new(ferroan_scene::AvatarLook {
                first_name: "Test".into(),
                last_name: "User".into(),
                title: String::new(),
                visual_params: vec![],
                texture: vec![],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: 1 << 7,
            rights: ferroan_scene::DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let mut state = State::new(captured_config(), ArrivalConfig::default());
        state.peer = Some(peer());
        state.feed = Some(EntityFeed {
            updates: Arc::new(UploadFeed {
                inner: Arc::clone(&feed),
            }),
            wake,
        });
        let io = FakeIo::default();
        Self {
            state,
            frame,
            io,
            agent,
        }
    }
}

/// The upload's opening ask and its per-packet acks, on the wire
/// (Q738, P5.18g). `SendXferRequest` (`LLClientView.cs` 6047-6057) forces
/// `Header.Zerocoded = true` at 6055 and `OutPacket`s on the `Asset` category
/// at 6056; the template marks 156 `Zerocoded`, so the force agrees with the
/// coding the circuit gives and the datagram is zero-coded and reliable.
/// `SendConfirmXfer` (6059-6066) forces the same flag at 6064 where the
/// template marks 19 `Unencoded`, so that one is the coding the pin overrides
/// and the circuit has to override with it. The `Asset` category is one this
/// circuit does not model, as the comment on the `InitiateDownload` arm above
/// records, so what is witnessed here is the number, the flag byte and the
/// body.
#[tokio::test]
async fn the_upload_ask_and_its_confirms_go_out_zero_coded() {
    use ferroan_protocol::{
        PacketFlags,
        msgs::{ConfirmXferPacket, RequestXfer},
    };
    use ferroan_scene::xfer_upload::LAST_PACKET;

    let mut walk =
        UploadWalk::new(Uuid::from_u128(0x7338_0000_0000_0000_0000_0000_0000_0001)).await;
    walk.frame
        .upload_terrain(walk.agent, "terrain.raw".to_owned())
        .unwrap();

    let (ask, next) = pump_for(&mut walk.state, &walk.io, RequestXfer::ID, 0, None).await;
    let packet = parse_packet(&ask).unwrap();
    assert_eq!(packet.id, RequestXfer::ID, "156, the template's number");
    assert_ne!(
        packet.flags & PacketFlags::ZEROCODED,
        0,
        "6055's force, which agrees with the template's `Zerocoded`"
    );
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "6056's `OutPacket`"
    );
    let request = packet.decode::<RequestXfer>().unwrap();
    assert_eq!(
        request.xfer_id.id,
        ferroan_scene::xfer_upload::FIRST_XFER_ID,
        "`Util.GetNextXferID`'s first id (`Util.cs` 159)"
    );
    assert_eq!(
        request.xfer_id.filename, b"terrain.raw\0",
        "the viewer's own name, counted with its one terminator (81)"
    );

    // One packet of the upload, whole and last: the machine takes it, confirms
    // it and completes the file, so the ack is the one whose coding the pin
    // overrides.
    let mut body = i32::try_from(4_usize).unwrap().to_le_bytes().to_vec();
    body.extend_from_slice(&[9, 8, 7, 6]);
    walk.frame
        .xfer_upload_packet(walk.agent, request.xfer_id.id, LAST_PACKET, body)
        .unwrap();
    let (ack, _after) =
        pump_for(&mut walk.state, &walk.io, ConfirmXferPacket::ID, next, None).await;
    let packet = parse_packet(&ack).unwrap();
    assert_eq!(
        packet.id,
        ConfirmXferPacket::ID,
        "19, the template's number"
    );
    assert_ne!(
        packet.flags & PacketFlags::ZEROCODED,
        0,
        "6064's force, where the template marks 19 `Unencoded` — the one of \
         the three whose coding the pin overrides"
    );
    assert_ne!(packet.flags & PacketFlags::RELIABLE, 0);
    let confirm = packet.decode::<ConfirmXferPacket>().unwrap();
    assert_eq!(confirm.xfer_id.id, request.xfer_id.id);
    assert_eq!(
        confirm.xfer_id.packet, LAST_PACKET,
        "the ack carries the number the viewer sent with its high bit on"
    );
}

/// The upload's abort, on the wire (Q738, P5.18g). The pin does not build a
/// packet class here: `SendAbortXferPacket` (`LLClientView.cs` 3040-3059)
/// copies a 10-byte header whose first byte is `Helpers.MSG_RELIABLE` and
/// whose last four are `0xff 0xff 0 157`, writes the id at 10 and a zero
/// result at 18, and sends 22 bytes on the `Asset` category. The generated
/// `AbortXfer` is those same 22 bytes — plain coding, reliable, and the id
/// field the OpenMetaverse oracle writes for a low number — so the
/// datagram is compared against both the pin's layout and the committed
/// oracle fixture for the message, whose own flag byte is the template's
/// default and not the pin's hand-built one.
#[tokio::test]
async fn a_refused_upload_goes_out_as_the_pins_hand_built_abort() {
    use ferroan_protocol::{PacketFlags, msgs::AbortXfer};

    let mut walk =
        UploadWalk::new(Uuid::from_u128(0x7338_0000_0000_0000_0000_0000_0000_0002)).await;
    walk.frame
        .upload_terrain(walk.agent, "terrain.raw".to_owned())
        .unwrap();
    let (ask, next) = pump_for(&mut walk.state, &walk.io, RequestXfer::ID, 0, None).await;
    let request = parse_packet(&ask).unwrap().decode::<RequestXfer>().unwrap();

    // A declared size past the region's figure: `MaxTerrainFileSize`
    // (`EstateManagementModule.cs` 1799-1803) over a 256-square region is
    // 16,842,752, so 20,000,000 is refused before a single body byte is
    // written (`EstateTerrainXferHandler.cs` 114-118) and the refusal ends the
    // upload with the hand-built abort (144-145).
    let mut body = 20_000_000_i32.to_le_bytes().to_vec();
    body.extend_from_slice(&[1, 2, 3, 4]);
    walk.frame
        .xfer_upload_packet(walk.agent, request.xfer_id.id, 0, body)
        .unwrap();

    let (abort, _after) = pump_for(&mut walk.state, &walk.io, AbortXfer::ID, next, None).await;
    let bytes = &abort[..];
    assert_eq!(
        bytes.len(),
        22,
        "3058's `buf.DataLength = 22`: the 10-byte header, the id at 10 and \
         the result at 18"
    );
    let packet = parse_packet(bytes).unwrap();
    assert_eq!(packet.id, AbortXfer::ID);
    let flags = packet.flags;
    assert_ne!(
        flags & PacketFlags::RELIABLE,
        0,
        "3041's `Helpers.MSG_RELIABLE`"
    );
    assert_eq!(
        flags & PacketFlags::ZEROCODED,
        0,
        "3041's header sets no zero coding, which is the one of the three \
         datagrams the pin builds plain"
    );
    // The id field the pin copies, witnessed against the committed oracle
    // datagram for the same message rather than written out here: bytes 6 to
    // 9 of `fixtures/oracle/packet/AbortXfer.bin` are the low-number field
    // `0xff 0xff 0x00 0x9d`, which is what 3044 spells as `0xff, 0xff, 0, 157`.
    let fixture = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/oracle/packet/AbortXfer.bin"),
    )
    .expect("the committed oracle datagram for AbortXfer");
    assert_eq!(fixture.len(), 22, "the oracle's own length for the message");
    assert_eq!(
        &bytes[6..10],
        &fixture[6..10],
        "the id field the pin hand-copies and the oracle writes"
    );
    assert_eq!(
        &bytes[6..10],
        &[0xff, 0xff, 0x00, 0x9d],
        "3044's `0xff, 0xff, 0, 157`, 157 big-endian in the low-number field"
    );
    assert_eq!(
        &bytes[10..18],
        &request.xfer_id.id.to_le_bytes(),
        "3055 writes the id little-endian at 10"
    );
    assert_eq!(
        &bytes[18..22],
        &[0, 0, 0, 0],
        "3056 writes the reason 0 at 18, the pin's own `TODO`"
    );
    let decoded = packet.decode::<AbortXfer>().unwrap();
    assert_eq!(decoded.xfer_id.id, request.xfer_id.id);
    assert_eq!(decoded.xfer_id.result, 0);
}

/// The region's feed adapter, narrowed to the xfer test: it forwards the
/// terse pass and converts the one shape this walk produces, the way the
/// region's `SceneFeed` does in `main.rs`, and drops the rest.
struct XferFeed {
    inner: Arc<ferroan_scene::terse::ViewerFeed>,
}

impl crate::EntityUpdates for XferFeed {
    fn has_updates(&self) -> bool {
        self.inner.has_avatar_terse()
    }

    fn take_updates(&self, batch: &mut crate::TaskBatch) {
        for block in self.inner.take_terse(batch.budget()) {
            batch.push_terse(&block);
        }
    }

    fn take_avatar_packets(&self, max: usize) -> Vec<AvatarPacket> {
        self.inner
            .take_avatar_packets(max)
            .into_iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::Xfer(chunk) => Some(AvatarPacket::Xfer(
                    ferroan_scene::xfer::send_xfer_packet(&chunk),
                )),
                _ => None,
            })
            .collect()
    }

    fn take_land_pass(&self) -> bool {
        self.inner.take_land_pass()
    }
}

#[tokio::test]
async fn an_xfer_download_walks_out_through_the_circuit_and_back() {
    use ferroan_protocol::PacketFlags;
    use ferroan_protocol::msgs::{ConfirmXferPacket, RequestXfer, SendXferPacket};
    use ferroan_scene::{AvatarLook, TerrainFrame, ViewerLink};

    let agent = Uuid::from_u128(0x7335_0000_0000_0000_0000_0000_0000_0001);
    let expect = identity(agent);
    let bytes: Vec<u8> = (0..2_500).map(|i| (i % 251) as u8).collect();

    let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
    let feed = frame.new_feed();
    let wake = feed.wake();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(true.into()),
        circuit_open: Arc::new(true.into()),
        look: Arc::new(AvatarLook {
            first_name: "Test".into(),
            last_name: "User".into(),
            title: String::new(),
            visual_params: vec![],
            texture: vec![],
            height: 1.9,
            hover: 0.0,
        }),
        teleport_flags: 1 << 7,
        rights: ferroan_scene::DeleteRights::default(),
        god: ferroan_scene::GodController::default(),
    };
    frame.attach(agent, link).unwrap().wait().await.unwrap();

    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state.throttle.set_throttles(&xfer_blob(), 1.0);
    state.feed = Some(EntityFeed {
        updates: Arc::new(XferFeed {
            inner: Arc::clone(&feed),
        }),
        wake,
    });
    // The posts are recorded as well as routed, so the readings the walk
    // ran on are checked on the real path, not only in the decode test.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    let routed = Arc::clone(&frame);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call.clone());
        let result: crate::circuit::SceneResult = match &call {
            SceneCall::XferRequest {
                xfer_id,
                file_name,
                task_throttle,
                ping_ms,
            } => {
                routed
                    .xfer_request(agent, *xfer_id, file_name.clone(), *task_throttle, *ping_ms)
                    .unwrap();
                Ok(SceneReply::Applied)
            }
            SceneCall::XferConfirm { xfer_id, packet } => {
                routed.xfer_confirm(*xfer_id, *packet).unwrap();
                Ok(SceneReply::Applied)
            }
            SceneCall::XferAbort { xfer_id } => {
                routed.xfer_abort(agent, *xfer_id).unwrap();
                Ok(SceneReply::Applied)
            }
            other => panic!("unexpected scene call {other:?}"),
        };
        result.into()
    }));
    let io = FakeIo::default();

    // The producer registers the file before the viewer asks, as the pin's
    // callers do (`XferModule.cs` 147-154). The module stays uninitialised
    // here, so no frame sweep can interleave a resend into the walk.
    frame
        .xfer_add_file("terrain-ish".to_owned(), bytes.clone())
        .unwrap();

    let mut request = RequestXfer::default();
    request.xfer_id.id = 100;
    request.xfer_id.filename = b"terrain-ish\0".to_vec();
    handle_packet(&mut state, &io, &expect, &wire(&request, 1, &[])).await;

    // The start packet: one per ack at the circuit's readings (drip 37000,
    // ping 20 — `(37000 >> 10) * 20 >> 10` is 0, and the floor is one).
    let (first, next) = pump_for(&mut state, &io, SendXferPacket::ID, 0, None).await;
    let packet = parse_packet(&first).unwrap();
    assert_eq!(packet.id, SendXferPacket::ID, "the message number");
    assert_eq!(
        packet.flags & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        0,
        "the flag byte the pin hand-builds is clear (2991-2996)"
    );
    assert!(
        packet.extra.is_empty(),
        "no acks ride the pin's hand-built header"
    );
    let message = packet.decode::<SendXferPacket>().unwrap();
    assert_eq!(message.xfer_id.id, 100);
    assert_eq!(message.xfer_id.packet, 0);
    assert_eq!(
        message.data_packet.data,
        [&2_500_u32.to_le_bytes(), &bytes[0..1_000]].concat(),
        "the first packet carries the total length ahead of the chunk"
    );

    // The ack walk: each confirm sends the next packet, the last carries
    // the high bit, and the repeat confirm of it completes the transfer.
    let mut sequence = 2_u32;
    let mut next = next;
    // The ack, the packet field the walk answers with — bare except the
    // last, which carries the high bit (412-422) — and the chunk bytes.
    for (acked, answered, expected) in [
        (0_u32, 1_u32, bytes[1_000..2_000].to_vec()),
        (1, 2 | 0x8000_0000, bytes[2_000..2_500].to_vec()),
    ] {
        let mut confirm = ConfirmXferPacket::default();
        confirm.xfer_id.id = 100;
        confirm.xfer_id.packet = acked;
        handle_packet(&mut state, &io, &expect, &wire(&confirm, sequence, &[])).await;
        sequence += 1;
        let (sent, after) = pump_for(&mut state, &io, SendXferPacket::ID, next, None).await;
        next = after;
        let packet = parse_packet(&sent).unwrap();
        let message = packet.decode::<SendXferPacket>().unwrap();
        assert_eq!(
            message.xfer_id.packet, answered,
            "the next packet of the walk"
        );
        assert_eq!(message.data_packet.data, expected);
    }

    // The last packet's repeat ack completes: nothing more goes out, for
    // as long as the circuit keeps pumping.
    let mut confirm = ConfirmXferPacket::default();
    confirm.xfer_id.id = 100;
    confirm.xfer_id.packet = 2 | 0x8000_0000;
    handle_packet(&mut state, &io, &expect, &wire(&confirm, sequence, &[])).await;
    for _ in 0..20 {
        state.advance_throttle(std::time::Duration::from_millis(50));
        state.maintain(&io).await.unwrap();
    }
    let sent = io.sent.lock().unwrap();
    let walked: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == SendXferPacket::ID)
        .collect();
    assert_eq!(walked.len(), 3, "three packets, then completion");
    let last = parse_packet(walked[2]).unwrap();
    let message = last.decode::<SendXferPacket>().unwrap();
    assert_eq!(
        message.xfer_id.packet,
        2 | 0x8000_0000,
        "the last packet number carries the high bit"
    );
    assert_eq!(message.data_packet.data, bytes[2_000..2_500].to_vec());

    // And the posts the walk ran on, in order: the request with the
    // circuit's readings, then the three confirms with the high bit intact.
    drop(sent);
    let seen = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    let shapes: Vec<String> = seen
        .iter()
        .map(|call| match call {
            SceneCall::XferRequest {
                xfer_id,
                file_name,
                task_throttle,
                ping_ms,
            } => format!("request {xfer_id} {file_name} {task_throttle} {ping_ms}"),
            SceneCall::XferConfirm { xfer_id, packet } => {
                format!("confirm {xfer_id} {packet:#x}")
            }
            SceneCall::XferAbort { xfer_id } => format!("abort {xfer_id}"),
            other => panic!("unexpected scene call {other:?}"),
        })
        .collect();
    assert_eq!(
        shapes,
        vec![
            "request 100 terrain-ish 37000 20".to_owned(),
            "confirm 100 0x0".to_owned(),
            "confirm 100 0x1".to_owned(),
            "confirm 100 0x80000002".to_owned(),
        ],
        "the walk the frame ran, in order"
    );
}

/// Q809's permission answer at the wire: the captured `ScriptAnswerYes`
/// datagram posts `SceneCall::ScriptAnswer` with the packet's three `Data`
/// fields and the circuit's authenticated agent — not the packet's own
/// `AgentData`, which `LLClientView.HandleScriptAnswerYes`
/// (`LLClientView.cs` 10121-10125 at Pin10) never reads and
/// `LSLSystemAPI.cs` 3317 writes onto the item as `client.AgentId`.
///
/// `fixtures/oracle/packet/ScriptAnswerYes.bin` is the OpenMetaverse oracle's
/// datagram for the template's `ScriptAnswerYes Low 132 NotTrusted Unencoded`
/// (`message_template.msg` 2798-2813), generated at the revision
/// `fixtures/oracle/manifest.json` names by `cargo xtask oracle generate`;
/// its four ids all carry the generator's fill
/// `00112233-4455-6677-8899-aabbccddeeff` and its word the bytes
/// `04 03 02 01`. The circuit's expect carries the same fill because the
/// template's `AgentData` holds both ids and `valid_packet_ids` holds them
/// against the viewer before the chain runs — which is also what makes the
/// second half of this case the witness of the claim: a packet whose
/// `AgentData` names another agent, or another session, is dropped at that
/// check and posts nothing, so the only agent that can reach the post is the
/// circuit's authenticated one.
#[tokio::test]
async fn the_pinned_script_answer_yes_datagram_posts_the_circuits_agent() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet/ScriptAnswerYes.bin");
    let bytes = std::fs::read(path).expect("the packet oracle fixture");

    // The captured datagram: the posted agent is the circuit's, and the
    // three `Data` fields are the capture's own.
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&bytes).unwrap(),
            bytes.len(),
        )
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(calls.len(), 1, "the captured answer posted once");
        let (agent, call) = &calls[0];
        assert_eq!(
            *agent, expect.agent_id,
            "the posted agent is the circuit's authenticated one"
        );
        match call {
            SceneCall::ScriptAnswer {
                task_id,
                item_id,
                questions,
            } => {
                assert_eq!(*task_id, fill, "the capture's TaskID");
                assert_eq!(*item_id, fill, "the capture's ItemID");
                assert_eq!(
                    *questions,
                    i32::from_le_bytes([0x04, 0x03, 0x02, 0x01]),
                    "the capture's word, little-endian on the wire"
                );
            }
            other => panic!("expected a permission answer, got {other:?}"),
        }
    }

    // The capture's four ids are one fill, so it cannot tell the arm's
    // mapping apart; a synthetic packet gives every slot its own value — the
    // way `object_buy_posts_every_block_and_drops_a_mismatch` does for
    // ObjectBuy — and a transposition of any pair in the arm fails here. The
    // word is negative: the wire's S32 posts as the signed integer the pin's
    // `Questions` field is, and `ALL_PERMISSIONS` (-1) is one a real viewer
    // can send.
    let mut synthetic = ScriptAnswerYes::default();
    synthetic.agent_data.agent_id = expect.agent_id;
    synthetic.agent_data.session_id = expect.session_id;
    synthetic.data.task_id = Uuid::from_u128(0x8090_0001);
    synthetic.data.item_id = Uuid::from_u128(0x8090_0011);
    synthetic.data.questions = -1;
    let synthetic_bytes = wire(&synthetic, 9, &[]);
    let packet = parse_packet(&synthetic_bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, synthetic_bytes.len())
        .await
        .unwrap();
    {
        let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(
            calls.len(),
            2,
            "the synthetic answer posted beside the captured one"
        );
        let (agent, call) = &calls[1];
        assert_eq!(*agent, expect.agent_id, "the posted agent is the circuit's");
        match call {
            SceneCall::ScriptAnswer {
                task_id,
                item_id,
                questions,
            } => {
                assert_eq!(
                    *task_id,
                    Uuid::from_u128(0x8090_0001),
                    "TaskID posts as task_id"
                );
                assert_eq!(
                    *item_id,
                    Uuid::from_u128(0x8090_0011),
                    "ItemID posts as item_id"
                );
                assert_eq!(*questions, -1, "the word posts as the signed S32");
            }
            other => panic!("expected a permission answer, got {other:?}"),
        }
    }

    // The packet's `AgentData` cannot smuggle an agent in: the body starts
    // after the six-byte header and the four-byte message number, and the
    // capture's `AgentID` and `SessionID` are the first two ids in it.
    let (_, id_len) =
        ferroan_protocol::MsgId::decode(&bytes[ferroan_protocol::packet::HEADER_SIZE..]).unwrap();
    let agent_at = ferroan_protocol::packet::HEADER_SIZE + id_len;
    let mut forged_agent = bytes.clone();
    forged_agent[agent_at..agent_at + 16].copy_from_slice(Uuid::from_u128(99).as_bytes());
    let packet = parse_packet(&forged_agent).unwrap();
    assert!(
        !valid_packet_ids(&packet, &expect),
        "the forged agent is held against the circuit"
    );
    state
        .handle(&io, peer(), &expect, &packet, forged_agent.len())
        .await
        .unwrap();

    let mut forged_session = bytes.clone();
    forged_session[agent_at + 16..agent_at + 32].copy_from_slice(Uuid::from_u128(98).as_bytes());
    let packet = parse_packet(&forged_session).unwrap();
    assert!(
        !valid_packet_ids(&packet, &expect),
        "the forged session is held against the circuit"
    );
    state
        .handle(&io, peer(), &expect, &packet, forged_session.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        2,
        "the forged claims posted nothing beside the captured and synthetic answers"
    );
}

/// Q809's question at the wire: the `ScriptQuestion` the frame built leaves
/// the task outbox as the pinned capture's packet —
/// `fixtures/oracle/packet/ScriptQuestion.bin`, the OpenMetaverse oracle's
/// datagram for the template's `ScriptQuestion Low 188 Trusted Unencoded`
/// (`message_template.msg` 4245-4260), generated at the revision
/// `fixtures/oracle/manifest.json` names by `cargo xtask oracle generate`,
/// which `LLClientView.SendScriptQuestion` (`LLClientView.cs` 12481-12499 at
/// Pin10) writes through `OutPacket` on the task category. The capture
/// settles what the template's second `Single` group means on the wire: the
/// `Experience` block is emitted after `Data` whatever the experience id is
/// — 70 bytes, the last 16 the block carrying the generator's fill — which
/// is the shape `scene_permissions.rs`'s unconditional encode matches.
/// `crates/ferroan-protocol/tests/oracle_fixtures.rs` already re-encodes the
/// capture through the generated struct, so what this covers is the half
/// that file cannot reach — the arm of `take_avatar_packets` that carries
/// the frame's packet, and the two payload flags it gives it.
///
/// The second packet is one field past the capture's: an arm that hardcoded
/// the capture's fields would answer the first and hand the second back as
/// the first's bytes.
#[tokio::test]
async fn the_script_question_leaves_the_outbox_as_the_captured_packet() {
    use ferroan_protocol::{Msg, msgs::ScriptQuestion};

    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/oracle/packet/ScriptQuestion.bin"
    ))
    .unwrap();
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(packet.id, <ScriptQuestion as Msg>::ID);
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(188));
    assert!(packet.reliable(), "`OutPacket` writes a reliable packet");
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 188 Unencoded and the send path writes it plain"
    );

    // The capture's own fields, read back through the generated struct: the
    // message the outbox must reproduce is the one the frame's
    // `send_script_question` builds, field for field, experience included.
    let captured = ScriptQuestion::decode(&packet.body).unwrap();
    let stepped = ScriptQuestion {
        data: ferroan_protocol::msgs::script_question::Data {
            item_id: Uuid::from_u128(0x8090_0011),
            ..captured.data.clone()
        },
        ..captured.clone()
    };

    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::ScriptQuestion(Box::new(captured)));
        packets.push(crate::AvatarPacket::ScriptQuestion(Box::new(stepped)));
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ScriptQuestion::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both questions left the outbox");
    for payload in queued.iter() {
        assert!(payload.reliable, "`SendScriptQuestion` is reliable");
        assert_eq!(
            payload.coding,
            Coding::Plain,
            "the template marks 188 Unencoded"
        );
    }
    // The first is the capture's own message number and body, byte for byte
    // past the capture's six-byte header.
    assert_eq!(
        queued[0].bytes,
        bytes[ferroan_protocol::packet::HEADER_SIZE..],
        "the coded part of the capture"
    );
    // The second carries its own item id, read back off the wire the way the
    // viewer reads it, and is not the first's bytes.
    let (_, id_len) = ferroan_protocol::MsgId::decode(&queued[1].bytes).unwrap();
    let decoded = ScriptQuestion::decode(&queued[1].bytes[id_len..]).unwrap();
    assert_eq!(decoded.data.item_id, Uuid::from_u128(0x8090_0011));
    assert_ne!(queued[1].bytes, queued[0].bytes);
}

/// `ObjectDrop` (114, Q571d) posts one `SceneCall::ObjectDrop` per block, the
/// way `HandleObjectDrop` (LLClientView.cs 9437–9448) invokes `OnObjectDrop`
/// once per block with the client itself. Two blocks are the point: a post that
/// collapsed them into one would still pass a single-block packet.
#[tokio::test]
async fn the_object_drop_packet_posts_one_call_per_block() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut drop = ferroan_protocol::msgs::ObjectDrop::default();
    drop.agent_data.agent_id = expect.agent_id;
    drop.agent_data.session_id = expect.session_id;
    for local_id in [5u32, 6] {
        drop.object_data
            .push(ferroan_protocol::msgs::object_drop::ObjectData {
                object_local_id: local_id,
            });
    }
    let bytes = wire(&drop, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "one post per block");
    let posted: Vec<u32> = calls
        .iter()
        .map(|call| match call {
            SceneCall::ObjectDrop(local_id) => *local_id,
            other => panic!("expected a drop post, got {other:?}"),
        })
        .collect();
    assert_eq!(posted, vec![5, 6], "the blocks travel in packet order");
}

/// `ObjectAttach` (112, Q571c) posts one `SceneCall::ObjectAttach` per packet
/// and not per block, because `HandleObjectAttach` (LLClientView.cs 9414–9422)
/// reads `ObjectData[0]` and no later block — the opposite of the drop test
/// above, whose packet carries two blocks and posts two. Two blocks are the
/// point here: a circuit that looped would post both and this one would fail.
/// The point travels with its `0x80` append bit still on, because the split is
/// the module's at `AttachmentsModule.cs` 1485–1486 and not the circuit's.
#[tokio::test]
async fn the_object_attach_packet_posts_one_call_for_the_first_block_only() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut attach = ferroan_protocol::msgs::ObjectAttach::default();
    attach.agent_data.agent_id = expect.agent_id;
    attach.agent_data.session_id = expect.session_id;
    attach.agent_data.attachment_point = 4 | 0x80;
    for local_id in [7u32, 8] {
        attach
            .object_data
            .push(ferroan_protocol::msgs::object_attach::ObjectData {
                object_local_id: local_id,
                rotation: glam::Quat::from_array([0.0, 0.0, 0.0, 1.0]),
            });
    }
    let bytes = wire(&attach, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        calls.len(),
        1,
        "one post per packet, as the pin's handler reads"
    );
    let posted = calls
        .iter()
        .map(|call| match call {
            SceneCall::ObjectAttach { local_id, point } => (*local_id, *point),
            other => panic!("expected an attach post, got {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        posted,
        vec![(7, 4 | 0x80)],
        "the first block's id and the point with its append bit"
    );
}

/// A packet whose `ObjectData` block is empty posts nothing, which is the pin's
/// `att.ObjectData.Length > 0` guard (LLClientView.cs 9419) and not a decode
/// failure: the template's `ObjectData` is a `Variable` block, so the count is
/// zero and the packet is well formed.
#[tokio::test]
async fn an_object_attach_packet_with_no_block_posts_nothing() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut attach = ferroan_protocol::msgs::ObjectAttach::default();
    attach.agent_data.agent_id = expect.agent_id;
    attach.agent_data.session_id = expect.session_id;
    attach.agent_data.attachment_point = 1;
    let bytes = wire(&attach, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(calls.is_empty(), "no block, no post");
}

/// `ObjectDetach` (113, Q571h) posts one `SceneCall::ObjectDetach` per block,
/// the way `HandleObjectDetach` (LLClientView.cs 9424–9435) invokes
/// `Client_OnObjectDetach` (AttachmentsModule.cs 1505–1516) once per block with
/// the client itself. Two blocks are the point: a post that collapsed them into
/// one would still pass a single-block packet, and the loop is the difference
/// from `ObjectAttach` above, whose handler reads `ObjectData[0]` and no later
/// block.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `LLClientView.cs`
/// 9424–9435, `AttachmentsModule.cs` 1505–1516 — and the template's own block
/// shape at `message_template.msg` 2411–2417.
#[tokio::test]
async fn the_object_detach_packet_posts_one_call_per_block() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut detach = ferroan_protocol::msgs::ObjectDetach::default();
    detach.agent_data.agent_id = expect.agent_id;
    detach.agent_data.session_id = expect.session_id;
    for local_id in [9u32, 10] {
        detach
            .object_data
            .push(ferroan_protocol::msgs::object_detach::ObjectData {
                object_local_id: local_id,
            });
    }
    let bytes = wire(&detach, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 2, "one post per block");
    let posted: Vec<u32> = calls
        .iter()
        .map(|call| match call {
            SceneCall::ObjectDetach(local_id) => *local_id,
            other => panic!("expected a detach post, got {other:?}"),
        })
        .collect();
    assert_eq!(posted, vec![9, 10], "the blocks travel in packet order");
}

/// `DetachAttachmentIntoInv` (397, Q571h) posts one
/// `SceneCall::DetachAttachmentIntoInv` carrying the item id, the way
/// `HandleDetachAttachmentIntoInv` (LLClientView.cs 9402–9412) invokes
/// `Client_OnDetachAttachmentIntoInv` (AttachmentsModule.cs 1518–1534) once,
/// and the frame then matches that id against the worn group's `FromItemID`
/// (1525–1531). The id is a UUID and not a local id, which is what makes this
/// packet's arm differ from the two above.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `LLClientView.cs`
/// 9402–9412, `AttachmentsModule.cs` 1518–1534 — and the template at
/// `message_template.msg` 8589–8595, whose `ObjectData` is a `Single` block of
/// an agent and an item.
#[tokio::test]
async fn the_detach_attachment_into_inv_packet_posts_the_item() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // The worn item's `FromItemID`, which the frame matches against the group
    // it is looking for (`AttachmentsModule.cs` 1525–1531).
    let item = Uuid::from_u128(0x0571_0001);
    let mut detach = ferroan_protocol::msgs::DetachAttachmentIntoInv::default();
    detach.object_data.agent_id = expect.agent_id;
    detach.object_data.item_id = item;
    let bytes = wire(&detach, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(valid_packet_ids(&packet, &expect), "the ids match");
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "one post per packet");
    match &calls[0] {
        SceneCall::DetachAttachmentIntoInv(posted) => {
            assert_eq!(posted, &item, "the item the viewer named")
        }
        other => panic!("expected a detach-into-inv post, got {other:?}"),
    }
}

/// 397 carries no `AgentData` block, so the template's id check finds no
/// offsets for it and `valid_packet_ids` lets it through unchecked
/// (`crates/ferroan-client/src/circuit.rs` 5805–5818). The arm therefore
/// compares the agent itself, which is what `HandleDetachAttachmentIntoInv`
/// does at 9408–9410 before it returns. This is the packet that proves the
/// comparison is the circuit's own and not a check standing behind it: the
/// first assertion is that the template's check passes for a foreign agent, so
/// the second one cannot be satisfied by it.
///
/// Expectation source: the C# at Pin10 `7dbaf74dd6` — `LLClientView.cs`
/// 9402–9412 — and `crates/ferroan-protocol/build.rs` 668–674, which leaves
/// `ID_CHECK` as `None` for a message with no `AgentData` block.
#[tokio::test]
async fn a_detach_attachment_into_inv_packet_from_another_agent_posts_nothing() {
    let expect = identity(Uuid::from_u128(1));
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |_agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(call);
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut detach = ferroan_protocol::msgs::DetachAttachmentIntoInv::default();
    detach.object_data.agent_id = Uuid::from_u128(0xdead);
    detach.object_data.item_id = Uuid::from_u128(0xbeef);
    let bytes = wire(&detach, 1, &[]);
    let packet = parse_packet(&bytes).unwrap();
    assert!(
        valid_packet_ids(&packet, &expect),
        "397 has no AgentData block, so the template's id check does not cover it and \
         the arm's own comparison is the only guard"
    );
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();

    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert!(calls.is_empty(), "a foreign agent's detach posts nothing");
}

/// `SendRemoveInventoryItem` (270, Q571d) writes `Header.Zerocoded` on a packet
/// class whose constructor leaves it off, and `LLClientView.cs` 6639–6640's
/// `AgentData.SessionID = SessionId` is what the frame leaves nil because
/// `ViewerLink` holds no session. The circuit's arm is what puts it back and
/// codes the packet, as the `RegionInfo` arm does for 142.
#[tokio::test]
async fn the_remove_inventory_item_packet_is_zero_coded_and_carries_the_session() {
    use ferroan_protocol::msgs::{RemoveInventoryItem, remove_inventory_item};
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let expect = identity(Uuid::from_u128(0x71));
    let session = expect.session_id;
    assert_ne!(session, Uuid::nil(), "the fixture's session is not nil");
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    // The login's own replies are not what this test reads.
    io.sent.lock().unwrap().clear();
    let mut message = RemoveInventoryItem::default();
    // Two nested writes rather than one whole-field assignment: the frame
    // builds the message the same way, and a direct field assignment on a
    // `Default` instance is the shape `field_reassign_with_default` refuses.
    message.agent_data.agent_id = Uuid::from_u128(0x71);
    // What the frame leaves: the scene holds no session.
    message.agent_data.session_id = Uuid::nil();
    message.inventory_data = vec![remove_inventory_item::InventoryData {
        item_id: Uuid::from_u128(0x72),
    }];
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::RemoveInventoryItem(Box::new(message)));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == RemoveInventoryItem::ID)
        .collect();
    assert_eq!(found.len(), 1, "one 270 on the wire");
    let packet = parse_packet(found[0]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(270));
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the pin's sender sets Header.Zerocoded"
    );
    let decoded = RemoveInventoryItem::decode(&packet.body).unwrap();
    assert_eq!(
        decoded.agent_data.session_id, session,
        "the seated session, not the nil the frame stamped"
    );
    assert_eq!(
        decoded.inventory_data[0].item_id,
        Uuid::from_u128(0x72),
        "the item the detach dropped survives the trip"
    );
}

/// `SendClearFollowCamProperties` (160, Q571d) carries no `AgentData`, so there
/// is no session to stamp, and the packet class sets no header field: the
/// template's `Trusted Unencoded` and the circuit's reliable default are the
/// wire's. Asserted against 270 above, which is zero-coded, so the two arms are
/// not merely both present.
#[tokio::test]
async fn the_clear_follow_cam_properties_packet_leaves_the_template_defaults() {
    use ferroan_protocol::msgs::ClearFollowCamProperties;
    let source = Arc::new(BlockFeed::default());
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source.clone(),
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    let expect = identity(Uuid::from_u128(0x81));
    let opened = use_circuit(expect);
    state
        .handle(
            &io,
            peer(),
            &expect,
            &parse_packet(&opened).unwrap(),
            opened.len(),
        )
        .await
        .unwrap();
    io.sent.lock().unwrap().clear();
    let mut message = ClearFollowCamProperties::default();
    message.object_data.object_id = Uuid::from_u128(0x82);
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::ClearFollowCamProperties(Box::new(
            message,
        )));
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;
    let sent = io.sent.lock().unwrap();
    let found: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == ClearFollowCamProperties::ID)
        .collect();
    assert_eq!(found.len(), 1, "one 160 on the wire");
    let packet = parse_packet(found[0]).unwrap();
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(160));
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::RELIABLE,
        0,
        "the pin sends it on a reliable channel"
    );
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 160 Unencoded and the packet class sets no header field"
    );
    let decoded = ClearFollowCamProperties::decode(&packet.body).unwrap();
    assert_eq!(
        decoded.object_data.object_id,
        Uuid::from_u128(0x82),
        "the object whose scripted camera was cleared"
    );
}

/// The dialog family's three outbound sends leave through the circuit's own
/// encode arms, and the one bit on the wire that no template row can account
/// for is 195's.
///
/// `ScriptDialog` (190) and `LoadURL` (194) take `encode_payload`'s own answer,
/// which reads the template — 190 `Zerocoded` at `message_template.msg` 4279,
/// 194 `Unencoded` at 4353 — and sets `reliable: true` for every send, so their
/// flags and their bodies are the template's and nothing else. 194 is this
/// test's control for "no override where the pin sets none": the pin's
/// `SendLoadURL` writes no header field (3246-3257 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), and neither does the arm.
/// `ScriptTeleportRequest` (195) is the family's one override —
/// `SendScriptTeleportRequest` sets `Header.Zerocoded` by hand at 3874 over a
/// row the template marks `Trusted Unencoded` (4371), so
/// `msgs::ScriptTeleportRequest::ZEROCODED` is false and the
/// `AvatarPacket::ScriptTeleportRequest` arm is the only place that forces
/// `Coding::Zero`.
///
/// The replay in `ferroan-scene` cannot witness that, and not by choice either:
/// the crate does not depend on `ferroan-client` at all, so its replay builds
/// with `build_packet`, which takes the template's answer and leaves the bit
/// clear — the reason the viewer-time test above records. So this test builds each
/// baseline the same way and from the same message, and compares the two
/// datagrams. The message is identical either way and the only difference is
/// the coding, and `build_raw` keeps the coded form only while it is not longer
/// (`packet.rs` 342), so on 195 a set flag beside a shorter datagram says the
/// arm's override ran and not merely that it was asked for. Both sides are read
/// back through `parse_packet`, which zero-decodes, so the comparison is of
/// bodies and not of one coded buffer against a decoded one.
///
/// The teleport body carries a long zero run so the coding has something to
/// shorten: the sim name is the one-argument overload's answer to an input whose
/// content stops at a NUL after one character, leaving 202 zero bytes of array
/// behind it. That is what the frame's `llMapDestination` path puts on the wire
/// and what `dialog_wire.rs` witnesses the rule by; here it is only the shape
/// that makes "the coding ran" observable rather than a flag nobody can see
/// take effect. The input is 200 characters and not longer so the array stays
/// whole inside the template's `Variable 1` one-byte count: past 255 bytes this
/// family's uncapped rule meets a cut that belongs to `Writer::var1` and not to
/// the coding, and a test that reached it would be witnessing that rule instead.
/// The pin cannot carry more either: the oracle's recorded `teleport-longname`
/// case answers a 300-character name with the whole 301-byte array under a count
/// byte of 45, the length taken as a `byte`, so its own packet desynchronizes.
#[tokio::test]
async fn the_dialog_family_leaves_with_the_coding_its_own_arm_forces() {
    use ferroan_protocol::msgs::{
        LoadURL, ScriptDialog, ScriptTeleportRequest, script_dialog, script_teleport_request,
    };
    use ferroan_protocol::{Msg, MsgId, PacketFlags};

    let mut dialog = ScriptDialog::default();
    dialog.data.object_id = Uuid::from_u128(0x190);
    dialog.data.object_name = ferroan_protocol::str_field("Dialog Object");
    dialog.data.first_name = ferroan_protocol::str_field("Test");
    dialog.data.last_name = ferroan_protocol::str_field("User");
    dialog.data.message = ferroan_protocol::str_field("Press a button");
    dialog.data.chat_channel = 3;
    dialog.data.image_id = Uuid::nil();
    dialog.owner_data = vec![script_dialog::OwnerData {
        owner_id: Uuid::nil(),
    }];

    let mut url = LoadURL::default();
    url.data.object_id = Uuid::from_u128(0x194);
    url.data.object_name = ferroan_protocol::str_field("Load URL Object");
    url.data.owner_id = Uuid::nil();
    url.data.message = ferroan_protocol::str_field("A message");
    url.data.url = ferroan_protocol::str_field("https://example.invalid/");

    let mut teleport = ScriptTeleportRequest::default();
    teleport.data.object_name = ferroan_protocol::str_field("Map Object");
    let sim_input = format!("s\0{}", "z".repeat(200));
    teleport.data.sim_name = ferroan_protocol::string_to_bytes_uncapped(&sim_input);
    teleport.options = vec![script_teleport_request::Options { flags: 0 }];
    assert_eq!(
        teleport.data.sim_name.len(),
        203,
        "3876's one-argument overload sizes the array by the whole input"
    );
    assert!(
        teleport.data.sim_name.len() <= 255,
        "the array stays whole inside the template's one-byte count, so this \
         test witnesses the coding and not `Writer::var1`'s cut"
    );

    // The three baselines: each message through `build_packet`, which takes the
    // template's own answer for the coding. These are what the `ferroan-scene`
    // replay produces, and the reason it cannot witness the override.
    fn plain_datagram<M: Msg>(message: &M) -> Vec<u8> {
        let mut out = Vec::new();
        assert_eq!(
            ferroan_protocol::build_packet(message, 0, true, false, &[], &mut out),
            0,
            "no ack rides the baseline"
        );
        out
    }
    let dialog_plain = plain_datagram(&dialog);
    let url_plain = plain_datagram(&url);
    let teleport_plain = plain_datagram(&teleport);
    assert_eq!(
        teleport_plain[0] & PacketFlags::ZEROCODED,
        0,
        "4371 marks 195 Unencoded, so the template's answer leaves the bit clear"
    );
    const _: () = assert!(
        !ScriptTeleportRequest::ZEROCODED,
        "the generated message carries the template's answer, so the arm has to override it"
    );

    let source = Arc::new(BlockFeed::default());
    source.packets.lock().unwrap().extend([
        crate::AvatarPacket::ScriptDialog(Box::new(dialog)),
        crate::AvatarPacket::LoadURL(Box::new(url)),
        crate::AvatarPacket::ScriptTeleportRequest(Box::new(teleport)),
    ]);
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let found = |id: MsgId| -> Vec<&Vec<u8>> {
        sent.iter()
            .filter(|bytes| parse_packet(bytes).is_ok_and(|packet| packet.id == id))
            .collect()
    };

    // 190: the template's coding, carried through unchanged. The baseline is
    // parsed the same way, because `parse_packet` zero-decodes and a coded
    // buffer and a decoded body are not two views of one thing.
    let dialogs = found(ScriptDialog::ID);
    assert_eq!(dialogs.len(), 1, "one 190 on the wire");
    let packet = parse_packet(dialogs[0]).unwrap();
    let baseline = parse_packet(&dialog_plain).unwrap();
    assert_eq!(packet.id, MsgId::Low(190));
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "every send in the family goes on a reliable channel"
    );
    assert!(packet.acks.is_empty(), "no ack rides the datagram");
    assert_ne!(
        packet.flags & PacketFlags::ZEROCODED,
        0,
        "4279 marks 190 Zerocoded, and the body does leave coded"
    );
    assert_eq!(
        packet.flags & PacketFlags::ZEROCODED,
        baseline.flags & PacketFlags::ZEROCODED,
        "the arm adds nothing to a coding the template already answers"
    );
    assert_eq!(
        packet.body, baseline.body,
        "the body leaves as the template's coding answers it"
    );
    assert_eq!(
        packet.decode::<ScriptDialog>().unwrap().data.object_id,
        Uuid::from_u128(0x190),
        "the object the script dialogged"
    );

    // 194: the control. The pin's sender writes no header field, so the arm
    // writes none either and the body leaves raw.
    let urls = found(LoadURL::ID);
    assert_eq!(urls.len(), 1, "one 194 on the wire");
    let packet = parse_packet(urls[0]).unwrap();
    let baseline = parse_packet(&url_plain).unwrap();
    assert_eq!(packet.id, MsgId::Low(194));
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "every send in the family goes on a reliable channel"
    );
    assert!(packet.acks.is_empty(), "no ack rides the datagram");
    assert_eq!(
        packet.flags & PacketFlags::ZEROCODED,
        0,
        "4353 marks 194 Unencoded and `SendLoadURL` sets no header field"
    );
    assert_eq!(
        packet.body, baseline.body,
        "the body leaves raw, as the control's baseline has it"
    );
    assert_eq!(
        packet.decode::<LoadURL>().unwrap().data.url,
        ferroan_protocol::str_field("https://example.invalid/"),
        "the url the script asked the viewer to open"
    );

    // 195: the family's one override, and the only bit here that no template
    // row accounts for.
    let teleports = found(ScriptTeleportRequest::ID);
    assert_eq!(teleports.len(), 1, "one 195 on the wire");
    let packet = parse_packet(teleports[0]).unwrap();
    let baseline = parse_packet(&teleport_plain).unwrap();
    assert_eq!(packet.id, MsgId::Low(195));
    assert_ne!(
        packet.flags & PacketFlags::RELIABLE,
        0,
        "every send in the family goes on a reliable channel"
    );
    assert!(packet.acks.is_empty(), "no ack rides the datagram");
    assert_ne!(
        packet.flags & PacketFlags::ZEROCODED,
        0,
        "3874's bit, which only the arm's `Coding::Zero` can set over 4371"
    );
    assert_eq!(
        baseline.flags & PacketFlags::ZEROCODED,
        0,
        "the same message through the template's answer leaves the bit clear, so \
         the bit above is the arm's and not the template's"
    );

    // The coding ran and not only the flag: the two datagrams carry the same
    // message and the same header, so the whole difference is the coding, and
    // the coded one is the shorter because the sim name's 202 zero bytes leave
    // as two run markers. A `Plain` arm leaves this datagram the length of the
    // baseline's and the flag above clear.
    assert!(
        teleports[0].len() < teleport_plain.len(),
        "the datagram is coded, {} against the template's {}",
        teleports[0].len(),
        teleport_plain.len()
    );
    assert_eq!(
        packet.body, baseline.body,
        "the coding carried the whole message and changed nothing in it"
    );
    let decoded = packet.decode::<ScriptTeleportRequest>().unwrap();
    assert_eq!(
        decoded.data.sim_name,
        ferroan_protocol::string_to_bytes_uncapped(&sim_input),
        "the coding carried the whole array and not only its content"
    );
    assert_eq!(
        decoded.data.object_name,
        ferroan_protocol::str_field("Map Object"),
        "the object the script asked the viewer to map"
    );
}

/// Q753: the four group chat session dialogs ride the same
/// `ImprovedInstantMessage` packet the inventory-transfer dialogs ride, and the
/// circuit's dialog switch posts each as one [`SceneCall::GroupChat`]. The
/// region module decides what the packet means; this test pins the post and its
/// four fields, so the wiring is not witnessed only by a test that builds the
/// packet the module takes.
///
/// The pin builds its `GridInstantMessage` at `LLClientView.cs` 9135-9146:
/// `im.fromAgentID` is the packet's own `AgentData.AgentID` (9136) — the id
/// `valid_packet_ids` (6053-6066) has already matched against this circuit, and
/// `MessageBlock` carries no agent id of its own to spoof — while
/// `im.toAgentID` is `MessageBlock.ToAgentID` (9138) and `im.imSessionID` is
/// `MessageBlock.ID` (9142), the same session field the inventory acceptor
/// reads. For a session packet the recipient is the group, not an avatar, so
/// the group below is a uuid that is neither the sender's agent id nor the
/// circuit's session id and the three field assertions cannot pass for each
/// other.
///
/// The refused dialogs are sent first and the four admitted ones last, so a
/// refusal that killed the circuit — rather than one the switch fell through
/// for — would show up as a short post list instead of passing.
#[tokio::test]
async fn a_group_chat_session_dialog_posts_the_scene_call() {
    let expect = identity(Uuid::from_u128(1));
    let posted: Arc<Mutex<Vec<crate::group_chat::Packet>>> = Arc::default();
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let io = FakeIo::default();
    state.login_scene = Some({
        let posted = Arc::clone(&posted);
        Arc::new(move |_agent, call| {
            let mut posted = posted.lock().unwrap_or_else(|poison| poison.into_inner());
            if let SceneCall::GroupChat(packet) = call {
                posted.push(packet);
            }
            Ok(SceneReply::Applied).into()
        })
    });

    // The group the viewer addresses and the session it opens. Both differ from
    // the circuit's own agent id and session id.
    let group = Uuid::from_u128(0x753_0001);
    let session = Uuid::from_u128(0x753_0002);
    // Each packet carries its own sequence: a reliable packet whose sequence
    // the circuit has already noted is dropped as a resend (circuit.rs).
    let mut sequence = 1;
    let mut session_packet = |dialog: u8| {
        let mut packet = ferroan_protocol::msgs::ImprovedInstantMessage::default();
        packet.agent_data.agent_id = expect.agent_id;
        packet.agent_data.session_id = expect.session_id;
        packet.message_block.to_agent_id = group;
        packet.message_block.id = session;
        packet.message_block.region_id = expect.region_id;
        packet.message_block.dialog = dialog;
        packet.message_block.from_agent_name = b"Viewer\0Resident\0\0".to_vec();
        packet.message_block.message = b"hello\0".to_vec();
        let bytes = wire(&packet, sequence, &[]);
        sequence += 1;
        bytes
    };

    // 14 (`SessionOfflineAdd`) and 16 (`SessionCardlessStart`) are the two
    // session dialogs a widening of `is_session_dialog` would admit and neither
    // is this module's; 9 is an inventory-transfer neighbour the switch leaves
    // alone too.
    for dialog in [14u8, 16, 9] {
        handle_packet(&mut state, &io, &expect, &session_packet(dialog)).await;
    }
    let admitted = [
        crate::group_chat::DIALOG_SESSION_ADD,
        crate::group_chat::DIALOG_SESSION_GROUP_START,
        crate::group_chat::DIALOG_SESSION_SEND,
        crate::group_chat::DIALOG_SESSION_DROP,
    ];
    for dialog in admitted {
        handle_packet(&mut state, &io, &expect, &session_packet(dialog)).await;
    }

    let posts = posted.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(
        posts.len(),
        admitted.len(),
        "only the four post; 14, 16 and 9 post nothing"
    );
    for (want, got) in admitted.iter().zip(posts.iter()) {
        assert_eq!(
            got.dialog, *want,
            "the post carries the packet's own dialog"
        );
        assert_eq!(
            got.from_agent, expect.agent_id,
            "dialog {want}: im.fromAgentID is the validated AgentData.AgentID, \
             not a field the sender put in the block"
        );
        assert_eq!(
            got.to_agent, group,
            "dialog {want}: im.toAgentID is MessageBlock.ToAgentID, the group"
        );
        assert_eq!(
            got.session, session,
            "dialog {want}: im.imSessionID is MessageBlock.ID"
        );
    }
}

/// Q856's wire leg, read off the pin's own datagram: the 46 bytes
/// `fixtures/xfer/observations.json` holds for `RequestTaskInventory` (289) in
/// every `inventory_cases` step. The oracle produces them with OpenMetaverse's
/// `packet.ToBytes()`, which is the call `LLUDPServer.cs` 705 makes when it hands
/// a packet to the region, so they are the bytes a viewer's request arrives as.
fn xfer_inventory_case(name: &str) -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/xfer/observations.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the xfer recording")).unwrap();
    assert_eq!(
        fixture["revision"].as_str(),
        Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
        "the recording is of the pin"
    );
    fixture["inventory_cases"]
        .as_array()
        .expect("the recording carries inventory cases")
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the xfer recording carries {name}"))
        .clone()
}

/// The recorded request datagram with the circuit's two id cells spliced in.
///
/// The recording's `AgentID` and `SessionID` are both the nil UUID because the
/// oracle builds the packet without a client to take them from, and
/// `valid_packet_ids` (`circuit.rs` 7450-7463) drops a packet whose two id cells
/// are not the circuit's before any arm runs. The splice is the only thing
/// between the recording and the circuit, and the next test holds Ferroan's own
/// encoding of the same message against the recording as it stands.
fn spliced_request(expect: &CircuitExpect, recorded: &[u8]) -> Vec<u8> {
    let mut bytes = recorded.to_vec();
    assert_eq!(bytes.len(), 46, "the datagram is 46 bytes");
    bytes[10..26].copy_from_slice(expect.agent_id.as_bytes());
    bytes[26..42].copy_from_slice(expect.session_id.as_bytes());
    bytes
}

/// The inbound leg of the door: the pin's own 46-byte request reaches the region
/// as `SceneCall::RequestTaskInventory` carrying the local id the viewer named,
/// which is the whole of what `HandleRequestTaskInventory`
/// (`LLClientView.cs` 10592-10596) passes on.
#[tokio::test]
async fn the_recorded_request_task_inventory_posts_the_part_it_names() {
    let case = xfer_inventory_case("task_inventory_notecard");
    let step = &case["steps"][0];
    let recorded = hex_bytes(
        step["request"]
            .as_str()
            .expect("the step carries the datagram"),
    );

    let packet = parse_packet(&recorded).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::MsgId::Low(289),
        "the number `message_template.msg` 6436 declares"
    );
    // The local id at 42 is little-endian, and the oracle records it twice.
    let local_id = u32::from_le_bytes(recorded[42..46].try_into().expect("four bytes"));
    assert_eq!(
        local_id, 720_001,
        "the allocator the oracle seeded named this part"
    );
    assert_eq!(step["local_id"].as_u64(), Some(u64::from(local_id)));

    let expect = fill_expect();
    let bytes = spliced_request(&expect, &recorded);
    let packet = parse_packet(&bytes).unwrap();
    assert!(
        valid_packet_ids(&packet, &expect),
        "the spliced ids are the circuit's, so the generic check lets it through"
    );

    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &expect, &packet, bytes.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the request posts exactly one scene call");
    match &calls[0] {
        SceneCall::RequestTaskInventory { local_id: posted } => assert_eq!(
            *posted, local_id,
            "the call carries the packet's own `InventoryData.LocalID`"
        ),
        other => panic!("expected a task-inventory request post, got {other:?}"),
    }
}

/// Ferroan's encoder produces the recorded datagram byte for byte, ids and all:
/// the template's 289 with `NotTrusted`'s two id cells and `InventoryData`'s one
/// `U32`, unencoded, reliable and not zero-coded. This is the half of the wire
/// evidence the splice above cannot give — the recording as it stands, against
/// our own bytes and not against our own decoder.
#[test]
fn a_request_task_inventory_is_the_pinned_datagram() {
    use ferroan_protocol::msgs::RequestTaskInventory;

    let case = xfer_inventory_case("task_inventory_notecard");
    let recorded = hex_bytes(case["steps"][0]["request"].as_str().expect("the datagram"));

    let mut message = RequestTaskInventory::default();
    // The oracle's packet carries the nil UUID in both id cells, which is what
    // the recording holds and what the splice above substitutes for.
    message.agent_data.agent_id = Uuid::nil();
    message.agent_data.session_id = Uuid::nil();
    message.inventory_data.local_id = 720_001;

    let mut bytes = Vec::new();
    build_packet(&message, 0, true, false, &[], &mut bytes);
    assert_eq!(
        bytes, recorded,
        "289 as `message_template.msg` 6436 lays it out and as the pin received it"
    );
    assert_eq!(
        bytes[0] & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template's `Unencoded` leaves the zero-code bit clear"
    );
}

/// The outbound leg of the door: the `ReplyTaskInventory` (290) the frame puts on
/// the feed leaves as the datagram `SendTaskInventory` (`LLClientView.cs`
/// 2964-2988) writes by hand — a reliable, *not* zero-coded header whose last
/// four bytes are 290, the task id at 10, the serial at 26 little-endian, the
/// name's length at 28 and the name at 29 — and the flag byte, the recording's
/// head from byte 5 on and its name field, compared byte for byte, the four
/// sequence bytes being the circuit's own counter and not the recording's.
///
/// The template marks 290 `Zerocoded` (6449) and the pin's own header comment
/// records why it does not: "//| Helpers.MSG_ZEROCODED, not doing spec zeroencode
/// on this". The circuit's arm overrides the coding for this one packet and this
/// test is what holds that override to the recording.
#[tokio::test(start_paused = true)]
async fn a_fed_reply_task_inventory_is_the_pinned_datagram() {
    use ferroan_protocol::{PacketFlags, msgs::ReplyTaskInventory};

    let case = xfer_inventory_case("task_inventory_notecard");
    let step = &case["steps"][0];
    let reply = &step["reply"][0];
    let head = hex_bytes(reply["head"].as_str().expect("the head"));
    let name_len = reply["name_len"].as_u64().expect("the name's length") as usize;
    let datagram_len = reply["datagram_len"].as_u64().expect("the length") as usize;
    let name = hex_bytes(
        step["state"]["file_name_bytes"]
            .as_str()
            .expect("the name's bytes"),
    );
    assert_eq!(head.len(), 29, "the head is everything before the name");
    assert_eq!(
        name.len() + 1,
        name_len,
        "1672's terminator is not in the hex"
    );
    assert_eq!(29 + name_len, datagram_len, "2983 copies from 29");
    // The pin's own transport fields, which the recording reads off the packet
    // it handed `LLUDPClient` rather than off the bytes.
    assert_eq!(reply["id"].as_str(), Some("ffff0122"), "290, big-endian");
    assert_eq!(reply["extra"].as_u64(), Some(0), "no extra length");
    assert_eq!(
        reply["flags"].as_u64(),
        Some(64),
        "2966 sets `Helpers.MSG_RELIABLE` and the header's comment leaves the \
         zero-code bit off, so 0x40 and not 0xc0"
    );
    assert_eq!(
        reply["category"].as_u64(),
        Some(4),
        "2987 writes it on `ThrottleOutPacketType.Task`"
    );

    let mut message = ReplyTaskInventory::default();
    message.inventory_data.task_id =
        Uuid::parse_str(case["prim"]["uuid"].as_str().expect("the part's uuid")).unwrap();
    message.inventory_data.serial = reply["serial"].as_i64().expect("the serial") as i16;
    // The recording's normalised name, terminator included: the key is random per
    // run and the oracle substitutes the nil UUID, so the value is what the pin
    // wrote and the shape is what the scene tests hold.
    message.inventory_data.filename = reply["name"]
        .as_str()
        .expect("the name")
        .as_bytes()
        .to_vec();

    let source = Arc::new(BlockFeed::default());
    source
        .packets
        .lock()
        .unwrap()
        .push(crate::AvatarPacket::ReplyTaskInventory(Box::new(message)));
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let blob = ferroan_bot::throttle::initial_throttle_bytes();
    state.throttle.set_throttles(&blob, 1.0);
    let io = FakeIo::default();
    state.maintain(&io).await.unwrap();
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let replies: Vec<&Vec<u8>> = sent
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == ReplyTaskInventory::ID)
        .collect();
    assert_eq!(replies.len(), 1, "one answer goes out");
    let raw = replies[0];
    assert_eq!(
        raw.len(),
        datagram_len,
        "the datagram is the head and the name, as 2983 sized it"
    );
    assert_eq!(
        raw[0] & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        PacketFlags::RELIABLE,
        "2966 sets `Helpers.MSG_RELIABLE` and the header's comment leaves the zero-code bit off"
    );
    assert_eq!(raw[0], head[0], "the flags byte is the pin's");
    // The four sequence bytes are the circuit's own counter and not the
    // recording's, so everything from byte 5 is compared.
    let mut want = head[5..].to_vec();
    want.extend_from_slice(&name);
    want.push(0);
    assert_eq!(raw[5..], want, "the id and the body are the pin's own");
}

/// Q897's wire leg, read off the pin's own datagram: the 116 bytes
/// `fixtures/xfer/observations.json` holds for `RezScript` (304) in every
/// `rez_script_cases` step. The oracle produces them with OpenMetaverse's
/// `RezScriptPacket.ToBytes()` and zero-codes the body the way
/// `LLUDPServer.SendPacketData` (767-792) does before it hands a packet to the
/// region, so they are the bytes a viewer's "New Script" arrives as and not
/// bytes our own encoder wrote.
fn xfer_rez_script_case(name: &str) -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/xfer/observations.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the xfer recording")).unwrap();
    assert_eq!(
        fixture["revision"].as_str(),
        Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
        "the recording is of the pin"
    );
    fixture["rez_script_cases"]
        .as_array()
        .expect("the recording carries rez-script cases")
        .iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the xfer recording carries {name}"))
        .clone()
}

/// A circuit whose two identity cells are the recording's own, so the pin's
/// datagram goes through it unmodified.
///
/// Q856's `spliced_request` could splice because 289 is `Unencoded` and its raw
/// offsets are its decoded ones. 304 is not: the template marks it `Zerocoded`
/// and the recorded body is a run-coded form, so writing sixteen bytes at raw
/// offset 10 would land inside a zero run and change what the body decodes to.
/// The splice therefore cannot be done to these bytes, and the circuit is built
/// around the recording instead — the same two cells the template's `ID_CHECK`
/// (agent 0, session 16) compares, taken off the decoded packet rather than
/// hardcoded here, so nothing between the pin's datagram and the arm is ours but
/// the circuit's identity.
fn rez_script_expect(packet: &ferroan_protocol::IncomingPacket) -> CircuitExpect {
    let mut expect = fill_expect();
    expect.agent_id = uuid_at(&packet.body, 0);
    expect.session_id = uuid_at(&packet.body, 16);
    expect
}

/// A uuid out of a decoded packet body. `LLUUID` is written in the uuid's own
/// byte order, so the sixteen bytes are the `u128`'s big-endian form.
fn uuid_at(wire: &[u8], at: usize) -> Uuid {
    let cell: [u8; 16] = wire
        .get(at..at + 16)
        .expect("sixteen bytes of datagram at that offset")
        .try_into()
        .expect("sixteen bytes");
    Uuid::from_u128(u128::from_be_bytes(cell))
}

/// One uuid the recorded step names, by its key.
fn step_uuid(step: &serde_json::Value, key: &str) -> Uuid {
    Uuid::parse_str(step[key].as_str().expect("the step carries the figure"))
        .unwrap_or_else(|err| panic!("the recorded {key} parses: {err}"))
}

/// The inbound leg of the new-script door: the pin's own 116-byte `RezScript`
/// reaches the region as `SceneCall::RezScript` carrying the job
/// `RezNewScript` (`Scene.Inventory.cs` 2667-2742) reads, every figure of it
/// compared against the step that names it. The three the handler's own
/// cross-naming decides are the ones worth holding: `CurrentPermissions` reads
/// `OwnerMask` and `EveryOnePermissions` reads `EveryoneMask`
/// (`LLClientView.cs` 10669-10670), and the packet's group mask crosses as
/// `group` although `AddInventoryItem` overwrites it later — so a decoder that
/// read `BaseMask` onto `current_permissions`, or dropped the group, would match
/// nothing here and nothing in the scene's replay.
#[tokio::test]
async fn the_recorded_rez_script_posts_the_job_the_viewer_named() {
    let case = xfer_rez_script_case("rez_script_new_lsl");
    let step = &case["steps"][0];
    let recorded = hex_bytes(
        step["wire"]
            .as_str()
            .expect("the step carries the datagram"),
    );

    let packet = parse_packet(&recorded).unwrap();
    assert_eq!(
        packet.id,
        ferroan_protocol::MsgId::Low(304),
        "the number `message_template.msg` 6727 declares"
    );
    assert_ne!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 304 `Zerocoded`, and the coded form is the shorter \
         one, so the pin's send path keeps the bit rather than clearing it"
    );
    assert!(
        packet.expanded_len > recorded.len(),
        "the zero-code bit is load-bearing: the datagram expands from {} bytes \
         to {}, and a raw body under that flag decodes to nothing",
        recorded.len(),
        packet.expanded_len
    );
    // The two identity cells the circuit compares, read off the decoded body:
    // the agent is the step's own owner and the session is the rig's.
    assert_eq!(
        uuid_at(&packet.body, 0),
        step_uuid(step, "owner"),
        "the packet's AgentID is the agent the step names"
    );
    assert_eq!(
        uuid_at(&packet.body, 16),
        Uuid::parse_str("00000000-0000-4000-8000-000000000736").unwrap(),
        "the rig's session, which the step does not name"
    );
    assert_eq!(
        packet.body.len(),
        197,
        "the body the template's three blocks lay out: 48 of AgentData, 5 of \
         UpdateBlock and 144 of InventoryBlock"
    );

    let expect = rez_script_expect(&packet);
    assert!(
        valid_packet_ids(&packet, &expect),
        "the circuit's identity is the recording's own, so the template's \
         ID_CHECK lets the datagram through unmodified"
    );

    let (mut state, seen) = recording_state();
    let io = FakeIo::default();
    state
        .handle(&io, peer(), &expect, &packet, recorded.len())
        .await
        .unwrap();
    let calls = seen.lock().unwrap_or_else(|poison| poison.into_inner());
    assert_eq!(calls.len(), 1, "the request posts exactly one scene call");
    match &calls[0] {
        SceneCall::RezScript(job) => {
            assert_eq!(
                job.agent, expect.agent_id,
                "10659's own comparison is the circuit's `valid_packet_ids`, so \
                 the agent that reaches the region is the circuit's and not the \
                 packet's"
            );
            assert!(
                job.item_id.is_nil(),
                "2579: a zero InventoryBlock.ItemID is the viewer's \"New Script\""
            );
            assert_eq!(
                job.part,
                step_uuid(step, "folder"),
                "2669: the part is the folder"
            );
            assert_eq!(
                job.name,
                step["name"].as_str().expect("the name"),
                "10680's FieldToString"
            );
            assert!(
                job.description.is_empty(),
                "the packet's Description is empty on all four cases"
            );
            assert_eq!(
                job.inv_type,
                step["inv_type"].as_i64().expect("the InvType") as i32
            );
            assert_eq!(
                job.asset_type,
                step["asset_type"].as_i64().expect("the Type") as i32,
                "the block's `Type` is the row's asset type and stays a signed byte"
            );
            assert_eq!(job.owner, step_uuid(step, "owner"));
            assert_eq!(job.creator, step_uuid(step, "creator"));
            assert_eq!(job.group, step_uuid(step, "group_id"));
            assert_eq!(
                job.base_permissions,
                step["base_mask"].as_u64().expect("the BaseMask") as u32
            );
            assert_eq!(
                job.current_permissions,
                step["owner_mask"].as_u64().expect("the OwnerMask") as u32,
                "10669 reads OwnerMask onto CurrentPermissions"
            );
            assert_eq!(
                job.everyone_permissions,
                step["everyone_mask"].as_u64().expect("the EveryoneMask") as u32,
                "10670 reads EveryoneMask onto EveryOnePermissions"
            );
            assert_eq!(
                job.next_permissions,
                step["next_owner_mask"].as_u64().expect("the NextOwnerMask") as u32
            );
            assert_eq!(job.flags, step["flags"].as_u64().expect("the Flags") as u32);
            assert_eq!(
                job.creation_date,
                step["creation_date"].as_u64().expect("the CreationDate") as u32,
                "2711 reads the signed word as the row's unsigned one"
            );
        }
        other => panic!("expected a rez-script post, got {other:?}"),
    }
}

/// Ferroan's encoder produces the recorded datagram byte for byte: the
/// template's 304 with `AgentData`'s three uuids, `UpdateBlock`'s local id and
/// enabled bit, and `InventoryBlock`'s twenty fields, zero-coded and reliable,
/// with the name's terminator the packet carries and `Util.FieldToString`
/// (10680-10681) drops.
///
/// Every figure comes from the recorded step except seven the step does not
/// name: the two id cells, `Enabled`, `GroupOwned`, `SaleType`, `SalePrice` and
/// `CRC`. The first two are the rig's agent and session and the last five are
/// the rig's fixed figures — the test agent, no group ownership, nothing on
/// sale and no CRC — and each is named at its own line below. What the
/// comparison witnesses is the layout, the field order and the coding: the
/// figures the step does not carry are the ones `RezNewScript` reads none of, so
/// a builder that moved one of them would still be caught by the bytes around
/// it.
#[test]
fn a_rez_script_is_the_pinned_datagram() {
    use ferroan_protocol::{PacketFlags, msgs::RezScript};

    let case = xfer_rez_script_case("rez_script_new_lsl");
    let step = &case["steps"][0];
    let recorded = hex_bytes(step["wire"].as_str().expect("the datagram"));

    let mut message = RezScript::default();
    // The rig's agent and session, which the decode leg above reads off the
    // recording and ties to the step.
    message.agent_data.agent_id = Uuid::parse_str("00000000-0000-4000-8000-000000000735").unwrap();
    message.agent_data.session_id =
        Uuid::parse_str("00000000-0000-4000-8000-000000000736").unwrap();
    message.agent_data.group_id = Uuid::nil();
    // `UpdateBlock`: the id the packet names and the enabled bit, which the
    // agent-inventory arm alone reads (2582).
    message.update_block.object_local_id = step["local_id"].as_u64().expect("the LocalID") as u32;
    message.update_block.enabled = true;
    // `InventoryBlock`, in the template's order.
    let block = &mut message.inventory_block;
    block.item_id = step_uuid(step, "item_id");
    block.folder_id = step_uuid(step, "folder");
    block.creator_id = step_uuid(step, "creator");
    block.owner_id = step_uuid(step, "owner");
    block.group_id = step_uuid(step, "group_id");
    block.base_mask = step["base_mask"].as_u64().expect("the BaseMask") as u32;
    block.owner_mask = step["owner_mask"].as_u64().expect("the OwnerMask") as u32;
    block.group_mask = step["group_mask"].as_u64().expect("the GroupMask") as u32;
    block.everyone_mask = step["everyone_mask"].as_u64().expect("the EveryoneMask") as u32;
    block.next_owner_mask = step["next_owner_mask"].as_u64().expect("the NextOwnerMask") as u32;
    block.group_owned = false;
    block.transaction_id = step_uuid(step, "transaction_id");
    block.type_ = step["asset_type"].as_i64().expect("the Type") as i8;
    block.inv_type = step["inv_type"].as_i64().expect("the InvType") as i8;
    block.flags = step["flags"].as_u64().expect("the Flags") as u32;
    block.sale_type = 0;
    block.sale_price = 0;
    // The `Variable 1` field carries its terminator, so the step's name and a
    // NUL are the bytes the packet holds.
    block.name = [step["name"].as_str().expect("the name").as_bytes(), b"\0"].concat();
    block.description = Vec::new();
    block.creation_date = step["creation_date"].as_i64().expect("the CreationDate") as i32;
    block.crc = 0;

    let mut bytes = Vec::new();
    build_packet(&message, 0, true, false, &[], &mut bytes);
    assert_eq!(
        bytes, recorded,
        "304 as `message_template.msg` 6727 lays it out and as the pin received it"
    );
    assert_eq!(
        bytes[0] & (PacketFlags::RELIABLE | PacketFlags::ZEROCODED),
        PacketFlags::RELIABLE | PacketFlags::ZEROCODED,
        "the template's `Zerocoded` and a reliable send"
    );
    assert!(
        bytes.len() < 207,
        "the coded form is the shorter one — {} bytes against the 201 the \
         template's layout gives before coding — so the send path keeps the bit",
        bytes.len()
    );
}

/// The OpenMetaverse oracle's datagram for one of the template's script packets,
/// at the revision `fixtures/oracle/manifest.json` names, with the header's
/// sequence — bytes 1 to 5, big-endian (`packet.rs` 245–247) — written as
/// `sequence`.
///
/// Every capture in `fixtures/oracle/packet/` carries the generator's sequence 0
/// (`docs/PROTOCOL.md` 171), and a circuit notes a reliable packet's sequence and
/// drops a repeat as a replay (`circuit.rs` 3436–3443). Three of them on one
/// circuit therefore need three sequences, the way `posts_for` gives each of its
/// two datagrams a circuit of its own. The body is untouched, and the captures
/// are not zero-coded, so nothing else in the datagram moves.
fn script_capture(name: &str, sequence: u32) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/oracle/packet")
        .join(format!("{name}.bin"));
    let mut bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("the {name} packet fixture at {path:?}: {error}"));
    bytes[1..5].copy_from_slice(&sequence.to_be_bytes());
    bytes
}

/// The recording `tools/script-control-oracle` writes, read here for its
/// `datagram` lines alone. `frame/tests/script_control.rs` reads the same file
/// for its `element` lines and holds the digest and the pin line for both.
const SCRIPT_CONTROL_CASES: &str = include_str!("../../../fixtures/script-control/cases.txt");
const SCRIPT_CONTROL_DIGEST: &str = include_str!("../../../fixtures/script-control/digest.txt");

/// One recorded datagram: its case name, the message and number the fixture
/// names, the ids it records as text, the `Running` byte where the message
/// carries one, the committed capture a fill case must equal, and its bytes.
struct RecordedDatagram {
    case: String,
    message: String,
    number: u16,
    agent: Option<String>,
    session: Option<String>,
    object: String,
    item: String,
    running: Option<bool>,
    equals: Option<String>,
    bytes: Vec<u8>,
}

/// Every recorded datagram, in the order the tool wrote them, behind the digest
/// and the pin line: a hand-edited case cannot pass as a recorded one.
fn script_control_datagrams() -> Vec<RecordedDatagram> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(SCRIPT_CONTROL_CASES.as_bytes());
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest,
        SCRIPT_CONTROL_DIGEST.trim(),
        "the fixture is tools/script-control-oracle's output"
    );
    assert!(
        SCRIPT_CONTROL_CASES.contains("# pin 7dbaf74dd6d4c520d31875b7e37a31fade29323a "),
        "the fixture's own header names the pin it was recorded at"
    );

    let mut out = Vec::new();
    for line in SCRIPT_CONTROL_CASES.lines() {
        let Some(rest) = line.strip_prefix("datagram case=") else {
            continue;
        };
        // The hex is last and no field before it holds a space, so the split is
        // on the key and not on whitespace.
        let (head, hex) = rest
            .split_once(" hex=")
            .expect("a datagram line records its hex");
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("a recorded datagram is hex"))
            .collect::<Vec<u8>>();
        let mut fields = head.split(' ');
        let case = fields
            .next()
            .expect("a datagram line names its case")
            .to_owned();
        let (
            mut message,
            mut number,
            mut agent,
            mut session,
            mut object,
            mut item,
            mut running,
            mut equals,
        ) = (None, None, None, None, None, None, None, None);
        for field in fields {
            let (key, value) = field
                .split_once('=')
                .expect("a datagram field is key=value");
            match key {
                "message" => message = Some(value),
                "type" => {
                    number = Some(
                        value
                            .parse()
                            .expect("a recorded message number is a number"),
                    )
                }
                "agent" => agent = Some(value),
                "session" => session = Some(value),
                "object" => object = Some(value),
                "item" => item = Some(value),
                "running" => {
                    running = Some(value.parse().expect("a recorded flag is true or false"))
                }
                "equals" => equals = Some(value),
                other => panic!("the fixture records an unknown datagram field {other}"),
            }
        }
        out.push(RecordedDatagram {
            case,
            message: message
                .expect("a datagram line records its message")
                .to_owned(),
            number: number.expect("a datagram line records its message number"),
            agent: agent.map(str::to_owned),
            session: session.map(str::to_owned),
            object: object
                .expect("a datagram line records its object id")
                .to_owned(),
            item: item
                .expect("a datagram line records its item id")
                .to_owned(),
            running,
            equals: equals.map(str::to_owned),
            bytes,
        });
    }
    out
}

/// Q846's three script-control packets at the wire, and the one agent each may
/// name as its actor.
///
/// The (243) `GetScriptRunning` the Running checkbox reads, the (245) it writes
/// and the (246) the script editor's reset sends each post one `SceneCall`
/// carrying the circuit's own authenticated agent, and not the packet's
/// `AgentData`: `LLClientView.HandleGetScriptRunning`, `HandleSetScriptRunning`
/// and `HandleScriptReset` (`LLClientView.cs` 11481–11497 at Pin10) hand the
/// client view `c` to the event, and the two scene handlers that read an agent
/// id take it off there — `Scene.SetScriptRunning`
/// (`Scene.Inventory.cs` 3561–3574) reads `controllingClient.AgentId` at 3563,
/// and `Scene.PacketHandlers.ProcessScriptReset`
/// (`Scene.PacketHandlers.cs` 480–491) does the same at 487 before
/// `CanResetScript` — while `Scene.GetScriptRunning`
/// (`Scene.Inventory.cs` 3576–3579) reads none and forwards the client view on.
/// The two `AgentData` blocks 245 and 246 carry are therefore carried and
/// ignored, and 243 carries no `AgentData` at all.
///
/// Every id in the three captures is the generator's fill
/// `00112233-4455-6677-8899-aabbccddeeff`, so the circuit's expect carries the
/// same fill and `valid_packet_ids` holds 245's and 246's `AgentID` and
/// `SessionID` against it before the chain runs — which is also what makes the
/// forged pair at the foot of this case the witness of the claim: a packet
/// naming another agent or another session is dropped at that check and posts
/// nothing, so the only agent that can reach a post is the circuit's own. 243
/// has no ids to hold, since `id_check` answers `None` for a message whose
/// `AgentData` block is absent.
///
/// The second half gives every slot its own value, the way
/// `the_pinned_script_answer_yes_datagram_posts_the_circuits_agent` does for
/// `ScriptAnswerYes`: the capture's one fill cannot tell a mapping apart, so a
/// transposition of `ObjectID` and `ItemID` in any of the three arms passes here
/// and fails there. That half encodes with Ferroan's own writer and decodes with
/// Ferroan's own reader, so it witnesses Ferroan's mapping and not the wire's;
/// [`the_pinned_script_control_datagrams_post_the_ids_they_record`] holds the
/// same three arms against datagrams the pinned library wrote with two ids that
/// differ from each other, which is where a transposition is red on pinned bytes.
#[tokio::test]
async fn the_three_script_control_packets_post_the_circuits_agent() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    // The three captures, in template order and on three sequences: 243 posts
    // the read, 245 the write with its `Running` byte `01`, and 246 the reset.
    for (index, name) in ["GetScriptRunning", "SetScriptRunning", "ScriptReset"]
        .into_iter()
        .enumerate()
    {
        let bytes = script_capture(name, index as u32 + 1);
        let packet = parse_packet(&bytes).unwrap();
        assert!(
            valid_packet_ids(&packet, &expect),
            "{}'s ids are held against the circuit",
            name
        );
        handle_packet(&mut state, &io, &expect, &bytes).await;
    }
    let capture_posts: Vec<(Uuid, SceneCall)> = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert_eq!(
        capture_posts.len(),
        3,
        "each of the three packets posted once"
    );
    for (index, (agent, call)) in capture_posts.iter().enumerate() {
        assert_eq!(
            *agent, expect.agent_id,
            "post {index}: the actor is the circuit's authenticated agent"
        );
        match (index, call) {
            (0, SceneCall::GetScriptRunning { object_id, item_id }) => {
                assert_eq!(*object_id, fill, "243's ObjectID");
                assert_eq!(*item_id, fill, "243's ItemID");
            }
            (
                1,
                SceneCall::SetScriptRunning {
                    object_id,
                    item_id,
                    running,
                },
            ) => {
                assert_eq!(*object_id, fill, "245's ObjectID");
                assert_eq!(*item_id, fill, "245's ItemID");
                assert!(*running, "245's `Running` byte is 01");
            }
            (2, SceneCall::ScriptReset { object_id, item_id }) => {
                assert_eq!(*object_id, fill, "246's ObjectID");
                assert_eq!(*item_id, fill, "246's ItemID");
            }
            other => panic!("expected Q846's three calls in order, got {other:?}"),
        }
    }

    // The synthetic three: one value per slot, and 245's checkbox unticked, so
    // the `false` direction reaches the post too.
    let mut ask = ferroan_protocol::msgs::GetScriptRunning::default();
    ask.script.object_id = Uuid::from_u128(0x8460_0001);
    ask.script.item_id = Uuid::from_u128(0x8460_0011);
    let mut write = ferroan_protocol::msgs::SetScriptRunning::default();
    write.agent_data.agent_id = expect.agent_id;
    write.agent_data.session_id = expect.session_id;
    write.script.object_id = Uuid::from_u128(0x8460_0002);
    write.script.item_id = Uuid::from_u128(0x8460_0012);
    write.script.running = false;
    let mut reset = ferroan_protocol::msgs::ScriptReset::default();
    reset.agent_data.agent_id = expect.agent_id;
    reset.agent_data.session_id = expect.session_id;
    reset.script.object_id = Uuid::from_u128(0x8460_0003);
    reset.script.item_id = Uuid::from_u128(0x8460_0013);
    let synthetic = [
        wire(&ask, 9, &[]),
        wire(&write, 10, &[]),
        wire(&reset, 11, &[]),
    ];
    for bytes in synthetic {
        let packet = parse_packet(&bytes).unwrap();
        assert!(
            valid_packet_ids(&packet, &expect),
            "the synthetic ids match"
        );
        handle_packet(&mut state, &io, &expect, &bytes).await;
    }
    let synthetic_posts: Vec<(Uuid, SceneCall)> = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert_eq!(
        synthetic_posts.len(),
        6,
        "the synthetic three posted beside the captures"
    );
    match &synthetic_posts[3].1 {
        SceneCall::GetScriptRunning { object_id, item_id } => {
            assert_eq!(
                *object_id,
                Uuid::from_u128(0x8460_0001),
                "ObjectID posts as object_id"
            );
            assert_eq!(
                *item_id,
                Uuid::from_u128(0x8460_0011),
                "ItemID posts as item_id"
            );
        }
        other => panic!("expected the read, got {other:?}"),
    }
    match &synthetic_posts[4].1 {
        SceneCall::SetScriptRunning {
            object_id,
            item_id,
            running,
        } => {
            assert_eq!(*object_id, Uuid::from_u128(0x8460_0002));
            assert_eq!(*item_id, Uuid::from_u128(0x8460_0012));
            assert!(!*running, "an unticked checkbox posts `false`");
        }
        other => panic!("expected the write, got {other:?}"),
    }
    match &synthetic_posts[5].1 {
        SceneCall::ScriptReset { object_id, item_id } => {
            assert_eq!(*object_id, Uuid::from_u128(0x8460_0003));
            assert_eq!(*item_id, Uuid::from_u128(0x8460_0013));
        }
        other => panic!("expected the reset, got {other:?}"),
    }

    // The forged pair. `AgentData`'s two ids are the first two ids in 245's and
    // 246's bodies, which start after the six-byte header and the four-byte
    // message number, so each is overwritten in place and the circuit holds it
    // against itself: nothing posts. The sequence stays the capture's 0 because
    // the id gate runs ahead of the replay gate (`circuit.rs` 3418 before 3442),
    // so a forged packet is dropped whichever sequence it carries.
    for name in ["SetScriptRunning", "ScriptReset"] {
        let bytes = script_capture(name, 0);
        let (_, id_len) =
            ferroan_protocol::MsgId::decode(&bytes[ferroan_protocol::packet::HEADER_SIZE..])
                .unwrap();
        let agent_at = ferroan_protocol::packet::HEADER_SIZE + id_len;
        for (offset, other) in [(agent_at, 99u128), (agent_at + 16, 98)] {
            let mut forged = bytes.clone();
            forged[offset..offset + 16].copy_from_slice(Uuid::from_u128(other).as_bytes());
            let packet = parse_packet(&forged).unwrap();
            assert!(
                !valid_packet_ids(&packet, &expect),
                "{name}'s forged id at {offset} is held against the circuit"
            );
            handle_packet(&mut state, &io, &expect, &forged).await;
        }
    }
    let forged_posts: Vec<(Uuid, SceneCall)> = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert_eq!(
        forged_posts.len(),
        6,
        "no forged claim posted a script-control call beside the six real ones"
    );
}

/// The ids a recorded datagram's `AgentData` block carries, held against the
/// circuit's own agent and session. 243 has no `AgentData` block at all, so the
/// read's actor is the circuit's authenticated agent and there is no packet id to
/// hold; 245 and 246 carry the fill in both slots, which is what lets the forged
/// pair at the foot of `the_three_script_control_packets_post_the_circuits_agent`
/// be dropped at that check.
fn held_against_the_circuit(datagram: &RecordedDatagram, fill: &Uuid) {
    if datagram.agent.is_some() {
        assert_eq!(
            datagram.agent.as_deref(),
            Some(fill.to_string().as_str()),
            "{}: its AgentID is the circuit's own",
            datagram.case
        );
        assert_eq!(
            datagram.session.as_deref(),
            Some(fill.to_string().as_str()),
            "{}: its SessionID is the circuit's own",
            datagram.case
        );
    } else {
        assert!(
            datagram.session.is_none(),
            "{}: no AgentData block, so no session either",
            datagram.case
        );
    }
}

/// Q846's three script-control datagrams as the pinned library wrote them, with
/// the two ids the shared capture cannot tell apart.
///
/// [`the_three_script_control_packets_post_the_circuits_agent`] feeds the shared
/// captures, and every `LLUUID` field in all 478 of them carries the one fill
/// value `00112233-4455-6677-8899-aabbccddeeff`
/// (`tools/reference-oracle/Packets.cs` 80, `docs/PROTOCOL.md` 159), so an arm
/// that swapped `ObjectID` and `ItemID` posts the same pair either way and is
/// caught there only by its synthetic half — which encodes with Ferroan's own
/// writer and decodes with Ferroan's own reader, and so witnesses Ferroan's
/// mapping and not the wire's.
///
/// This leg removes that. The bytes are `tools/script-control-oracle`'s: it fills
/// and encodes each message with the generated packet classes the pinned
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assemblies carry
/// (`OpenMetaverse.Packets.GetScriptRunningPacket` and its two siblings, over
/// `message_template.msg` 5451–5460, 5475–5490 and 5492–5505) and gives the two
/// ids different values, so a transposition in any of the three arms posts the
/// wrong pair and is red on pinned bytes. The fourth line carries `Running` `00`,
/// the one state the shared capture does not carry, so the byte is read and not
/// assumed.
///
/// The three fill lines are the same three messages under the shared fill value,
/// each tagged `equals=packet/<Message>.bin`, and each is required to equal the
/// committed capture byte for byte: that ties this leg to the other one and shows
/// the two id pairs are the only difference between them.
#[tokio::test]
async fn the_pinned_script_control_datagrams_post_the_ids_they_record() {
    let fill = Uuid::from_bytes([
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff,
    ]);
    // The two ids the recording gives a prim's object and its script item, and
    // which differ from each other.
    let part = Uuid::from_u128(0x8460_0001);
    let item = Uuid::from_u128(0x8460_0011);
    let expect = CircuitExpect {
        agent_id: fill,
        session_id: fill,
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&seen);
    state.login_scene = Some(Arc::new(move |agent, call| {
        store
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push((agent, call));
        Ok(SceneReply::Applied).into()
    }));
    let io = FakeIo::default();

    let mut distinct = Vec::new();
    let mut fills: Vec<RecordedDatagram> = Vec::new();
    for datagram in script_control_datagrams() {
        // The message number the fixture names is the number its own bytes carry,
        // read back with the protocol's decoder and not with the fixture's text.
        let (id, _) = ferroan_protocol::MsgId::decode(
            &datagram.bytes[ferroan_protocol::packet::HEADER_SIZE..],
        )
        .unwrap();
        assert_eq!(
            id,
            ferroan_protocol::MsgId::Low(datagram.number),
            "{}: the recorded number is the number the datagram carries",
            datagram.case
        );

        match &datagram.equals {
            Some(equals) => {
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/oracle")
                    .join(equals);
                let captured = std::fs::read(&path)
                    .unwrap_or_else(|error| panic!("the {equals} fixture at {path:?}: {error}"));
                assert_eq!(
                    datagram.bytes, captured,
                    "{} is the committed capture",
                    datagram.case
                );
                assert_eq!(
                    datagram.object,
                    fill.to_string(),
                    "{}: its object id",
                    datagram.case
                );
                assert_eq!(
                    datagram.item,
                    fill.to_string(),
                    "{}: its item id",
                    datagram.case
                );
                held_against_the_circuit(&datagram, &fill);
                if let Some(running) = datagram.running {
                    assert!(
                        running,
                        "{}: the shared capture's `Running` byte is 01",
                        datagram.case
                    );
                }
                fills.push(datagram);
            }
            None => distinct.push(datagram),
        }
    }
    assert_eq!(
        fills
            .iter()
            .map(|datagram| datagram.case.as_str())
            .collect::<Vec<_>>(),
        ["get-fill", "set-running-fill", "reset-fill"],
        "the recording holds the three fill lines, in the order it records them"
    );
    assert_eq!(
        distinct.len(),
        4,
        "the recording holds three messages plus the stopped write"
    );

    // The four distinct lines, each on its own sequence, through the circuit's own
    // door. The sequence moves because a circuit drops a repeat as a replay and
    // two of the four are the same message.
    for (sequence, datagram) in (1u32..).zip(distinct.iter()) {
        assert_eq!(
            datagram.object,
            part.to_string(),
            "{}: the recording is of this object id",
            datagram.case
        );
        assert_eq!(
            datagram.item,
            item.to_string(),
            "{}: the recording is of this item id",
            datagram.case
        );
        held_against_the_circuit(datagram, &fill);
        let mut bytes = datagram.bytes.clone();
        bytes[1..5].copy_from_slice(&sequence.to_be_bytes());
        let packet = parse_packet(&bytes).unwrap();
        assert!(
            valid_packet_ids(&packet, &expect),
            "{}'s ids are held against the circuit",
            datagram.case
        );
        handle_packet(&mut state, &io, &expect, &bytes).await;
    }

    let posts: Vec<(Uuid, SceneCall)> = seen
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone();
    assert_eq!(posts.len(), 4, "each recorded datagram posted once");
    for (index, (agent, _)) in posts.iter().enumerate() {
        assert_eq!(
            *agent, expect.agent_id,
            "post {index}: the actor is the circuit's authenticated agent"
        );
    }
    for (datagram, (_, call)) in distinct.iter().zip(&posts) {
        match (datagram.message.as_str(), call) {
            ("GetScriptRunning", SceneCall::GetScriptRunning { object_id, item_id }) => {
                assert_eq!(*object_id, part, "243's ObjectID posts as object_id");
                assert_eq!(*item_id, item, "243's ItemID posts as item_id");
            }
            (
                "SetScriptRunning",
                SceneCall::SetScriptRunning {
                    object_id,
                    item_id,
                    running,
                },
            ) => {
                assert_eq!(*object_id, part, "245's ObjectID posts as object_id");
                assert_eq!(*item_id, item, "245's ItemID posts as item_id");
                assert_eq!(
                    *running,
                    datagram.running.expect("245 records its `Running` byte"),
                    "245's `Running` byte posts as running"
                );
            }
            ("ScriptReset", SceneCall::ScriptReset { object_id, item_id }) => {
                assert_eq!(*object_id, part, "246's ObjectID posts as object_id");
                assert_eq!(*item_id, item, "246's ItemID posts as item_id");
            }
            (message, call) => {
                panic!(
                    "{} posted {call:?}, which is not its {message} call",
                    datagram.case
                )
            }
        }
    }
}

/// Q846's answer at the wire: the `ScriptRunningReply` (244) the frame built for
/// a `GetScriptRunning` leaves the task outbox as the pinned capture's packet —
/// `fixtures/oracle/packet/ScriptRunningReply.bin`, the OpenMetaverse oracle's
/// datagram for the template's `ScriptRunningReply Low 244 NotTrusted Unencoded`
/// (`message_template.msg` 5462–5472) at the revision
/// `fixtures/oracle/manifest.json` names.
///
/// `LLClientView.SendScriptRunningReply` (`LLClientView.cs` 3697–3717 at Pin10)
/// writes it through `OutPacket(scriptRunningReply, ThrottleOutPacketType.Task)`
/// at 3706, so the circuit gives it the task outbox and the two payload flags
/// `encode_payload` derives from the template's `Unencoded` and the capture's
/// own flag byte 64 — `PacketFlags::RELIABLE` (0x40) with `ZEROCODED` (0x80)
/// off, the same pair `the_script_question_leaves_the_outbox_as_the_captured_packet`
/// holds for 188. The packet carries no `AgentData`, so there is no session for
/// the circuit to stamp.
///
/// The second message is the capture's own field one step further: `Running`
/// false and another item id, so an arm that hardcoded the capture's fields
/// would answer the first and hand the second back as the first's bytes.
#[tokio::test]
async fn the_script_running_reply_leaves_the_outbox_as_the_captured_packet() {
    use ferroan_protocol::{Msg, msgs::ScriptRunningReply};

    let bytes = script_capture("ScriptRunningReply", 0);
    let packet = parse_packet(&bytes).unwrap();
    assert_eq!(packet.id, <ScriptRunningReply as Msg>::ID);
    assert_eq!(packet.id, ferroan_protocol::MsgId::Low(244));
    assert!(packet.reliable(), "`OutPacket` writes a reliable packet");
    assert_eq!(
        packet.flags & ferroan_protocol::PacketFlags::ZEROCODED,
        0,
        "the template marks 244 Unencoded and the send path writes it plain"
    );

    let captured = ScriptRunningReply::decode(&packet.body).unwrap();
    let stepped = ScriptRunningReply {
        script: ferroan_protocol::msgs::script_running_reply::Script {
            item_id: Uuid::from_u128(0x8460_0021),
            running: false,
            ..captured.script.clone()
        },
    };

    let source = Arc::new(BlockFeed::default());
    {
        let mut packets = source.packets.lock().unwrap();
        packets.push(crate::AvatarPacket::ScriptRunningReply(Box::new(captured)));
        packets.push(crate::AvatarPacket::ScriptRunningReply(Box::new(stepped)));
    }
    let arrival = ArrivalConfig {
        updates: Some(crate::EntityFeed {
            updates: source,
            wake: Arc::new(Notify::new()),
        }),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(captured_config(), arrival);
    state.peer = Some(peer());
    let io = FakeIo::default();
    let now = state.throttle_clock.now_secs();
    assert!(state.throttle.try_spend(TASK, 10_000_000, now));
    state.maintain(&io).await.unwrap();

    let queued: Vec<_> = state
        .pending_task
        .iter()
        .filter(|payload| {
            ferroan_protocol::MsgId::decode(&payload.bytes).map(|(id, _)| id)
                == Ok(ScriptRunningReply::ID)
        })
        .collect();
    assert_eq!(queued.len(), 2, "both answers left the outbox");
    for payload in queued.iter() {
        assert!(payload.reliable, "`SendScriptRunningReply` is reliable");
        assert_eq!(
            payload.coding,
            Coding::Plain,
            "the template marks 244 Unencoded"
        );
    }
    assert_eq!(
        queued[0].bytes,
        bytes[ferroan_protocol::packet::HEADER_SIZE..],
        "the coded part of the capture"
    );
    let (_, id_len) = ferroan_protocol::MsgId::decode(&queued[1].bytes).unwrap();
    let decoded = ScriptRunningReply::decode(&queued[1].bytes[id_len..]).unwrap();
    assert_eq!(decoded.script.item_id, Uuid::from_u128(0x8460_0021));
    assert!(
        !decoded.script.running,
        "the unticked checkbox answers false"
    );
    assert_ne!(queued[1].bytes, queued[0].bytes);
}

/// The answer the stub scene gives for one record — a case or one of
/// `uuid-ladder`'s rows, which carry the same three fields: the two lists the
/// pin's handler built, or the refusal the pin's own exception produces.
///
/// The refusal is the region bridge's, not this test's invention. `service-
/// answers-null` is the connector's null (322-326), `service-throws` the stub
/// service's exception, and `echo-user-id-unparseable` the `new UUID(pi.UserID)`
/// at `PresenceModule.cs` 131 throwing on a row the constructor will not read.
/// All three send nothing, and `presence_bridge.rs`'s replay is what ties that
/// decision to `split` itself. A ladder row whose *parameter* the constructor
/// will not read is not a refusal here: its two recorded lists are both empty,
/// and two empty lists send nothing, which is what the pin sent.
fn recorded_notices(case: &serde_json::Value) -> Option<ScenePresenceNotifications> {
    let rows = match &case["answer"] {
        serde_json::Value::Null => return None,
        serde_json::Value::String(text) if text == "throws" => return None,
        serde_json::Value::Array(rows) => rows,
        other => panic!("the recording's answer is rows, null or throws, not {other}"),
    };
    for row in rows {
        let text = row.as_str().expect("a recorded UserID is text");
        if Uuid::parse_str(text).is_err() {
            return None;
        }
    }
    let lists = |key: &str| -> Vec<Uuid> {
        case[key]
            .as_array()
            .expect("the recorded lists are arrays")
            .iter()
            .map(|id| {
                Uuid::parse_str(id.as_str().expect("a recorded id is text")).expect("it parses")
            })
            .collect()
    };
    Some(ScenePresenceNotifications {
        online: lists("online"),
        offline: lists("offline"),
    })
}

/// One recorded datagram through the door, end to end: `parse_packet`, then
/// `State::handle`, then the post the circuit makes and the answer the stub
/// scene gives it, then the packets off the task outbox compared byte for byte
/// with the recording's own `sent` rows, flags and all but the four sequence
/// bytes the circuit's counter supplies.
///
/// `record` is a case or one of `uuid-ladder`'s rows, and both carry the six
/// fields this reads: the datagram the pin's send path wrote (`in`), the service
/// call that came of it (`calls`), the rows the stub service answered (`answer`),
/// the two lists the pinned handler built (`online`, `offline`) and the packets
/// it sent (`sent`).
async fn replay_recorded_datagram(expect: &CircuitExpect, name: &str, record: &serde_json::Value) {
    let pinned = hex_bytes(record["in"].as_str().unwrap());
    // The recording is the datagram the send path wrote, so it decodes: a
    // `ToBytes()` recording with the flag set and the body unencoded would
    // not, and would prove nothing about the door.
    let parsed = parse_packet(&pinned).unwrap();
    assert_eq!(parsed.id, GenericMessage::ID, "{name}: the message");
    // The pin's own encoder leaves the sequence at zero and writes no acks;
    // the circuit's counter supplies its own, so those four bytes are the
    // part not compared below.
    assert_eq!(parsed.sequence, 0, "{name}: the recording carries none");
    assert!(parsed.acks.is_empty(), "{name}: the recording carries none");

    let wanted_calls: Vec<Vec<String>> = record["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            call.as_array()
                .unwrap()
                .iter()
                .map(|term| term.as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    // A record the circuit does not post for has no answer to compare: the
    // recorded call list is empty, so what the stub would have answered
    // says nothing about the channel.
    let stubbed = if wanted_calls.is_empty() {
        None
    } else {
        recorded_notices(record)
    };

    let posted: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let recorder = Arc::clone(&posted);
    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state
        .throttle
        .set_throttles(&ferroan_bot::throttle::initial_throttle_bytes(), 1.0);
    let notices = stubbed.clone();
    // The case's own module state. `no-module` ran with the pin's module
    // configuration not naming `PresenceModule`, which is `[Modules]
    // Setup_PresenceModule = disabled` here, so the method is unregistered and
    // `request_generic`'s guard sends the packet to its `_` arm. A ladder row
    // carries no `module` field: the ladder ran with the module loaded, as every
    // case but that one did.
    state.presence_module = record["module"].as_bool().unwrap_or(true);
    let scene: LoginScene = Arc::new(move |_agent, call| {
        let mut posted = recorder.lock().unwrap_or_else(|poison| poison.into_inner());
        let SceneCall::RequestOnlineNotification(args) = call else {
            posted.push(vec!["(a post this row does not answer)".to_string()]);
            return Ok(SceneReply::Missing).into();
        };
        posted.push(args);
        match notices.clone() {
            Some(notices) => Ok(SceneReply::PresenceNotifications(notices)).into(),
            None => Err(SceneRefused).into(),
        }
    });
    state.login_scene = Some(Arc::clone(&scene));
    // The real engine and not a stand-in: the queue and the one task that drains
    // it are what keeps two requests for one agent in arrival order, and a replay
    // that built its own bridges would not be exercising that.
    let (engine, mut rx) = spawn_async_engine(scene, expect.agent_id);
    state.async_engine = Some(engine);
    let inflight = state
        .async_engine
        .as_ref()
        .expect("the worker installed the engine")
        .presence
        .clone();

    let io = FakeIo::default();
    handle_packet(&mut state, &io, expect, &pinned).await;
    // Admission is synchronous and the settling is not. The bridge raises
    // `inflight` and queues the job on this task, so a packet that posted
    // anything has left the count raised when the call above returns; the worker
    // lowers it as its last instruction, after the post and after the send. So
    // the wait below is for the count to fall back to zero *and* the post list to
    // reach the recorded length, which is what makes a negative result negative:
    // an erroneous post is in the count before the first yield and the assertion
    // after the loop reads it, where a wait on the post list alone breaks out
    // before the worker has run and passes over it.
    let mut answer = None;
    for _ in 0..256 {
        let queued = posted
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len();
        if queued >= wanted_calls.len() && inflight.load(Ordering::Acquire) == 0 {
            if let Ok(AsyncAnswer::Presence(GenericAnswer::PresenceNotifications(notices))) =
                rx.try_recv()
            {
                answer = Some(notices);
            }
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        inflight.load(Ordering::Acquire),
        0,
        "{name}: the work this packet admitted settled"
    );
    // Scoped rather than dropped by hand, so the guard is provably gone before
    // the await below and `await_holding_lock` has nothing to read.
    {
        let queued = posted.lock().unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(*queued, wanted_calls, "{name}: what the circuit posted");
    }
    match (&stubbed, &answer) {
        (Some(_), None) => panic!("{name}: the region answered and nothing came back"),
        (None, Some(_)) => panic!("{name}: an answer came back the pin threw on"),
        _ => {}
    }

    if let Some(notices) = answer {
        state.apply_generic_answer(notices).unwrap();
    }
    state.advance_throttle(Duration::from_secs(600));
    release_throttled(&mut state, &io).await;

    let sent = io.sent.lock().unwrap();
    let notifications: Vec<(&'static str, &Vec<u8>)> = sent
        .iter()
        .filter_map(|bytes| match parse_packet(bytes).unwrap().id {
            id if id == OnlineNotification::ID => Some(("OnlineNotification", bytes)),
            id if id == OfflineNotification::ID => Some(("OfflineNotification", bytes)),
            _ => None,
        })
        .collect();
    let wanted = record["sent"].as_array().unwrap();
    assert_eq!(
        notifications.len(),
        wanted.len(),
        "{name}: {} notification for {} recorded",
        notifications.len(),
        wanted.len()
    );
    for ((sent_name, raw), row) in notifications.iter().zip(wanted) {
        let recorded = hex_bytes(row["bytes"].as_str().unwrap());
        assert_eq!(
            *sent_name,
            row["name"].as_str().unwrap(),
            "{name}: the message"
        );
        // The flags and everything after the sequence, on the same
        // exception the pinned-datagram tests above make.
        assert_eq!(raw[0], recorded[0], "{name}: the flags byte");
        assert_eq!(raw[5..], recorded[5..], "{name}: the id and body");
    }
}

/// Q862's door from the datagram to the two notifications, over the recording
/// `tools/presence-module-oracle` writes from the pinned `PresenceModule`
/// (`fixtures/presence-module/observations.json`).
///
/// Each replayed case's `in` is the datagram the pin's own send path produced —
/// the zero-coded body where the coded form fitted the raw one and the flag
/// cleared where it did not — so it goes through `parse_packet` and
/// `State::handle`, the real inbound path with `valid_packet_ids` in it, and
/// not through a message assembled here. The stub scene records what the
/// circuit posted and answers with the case's own two lists, and the packets
/// that come back off the task outbox are compared byte for byte with the
/// case's `sent` rows, flags and all but the four sequence bytes.
///
/// Of the twenty cases, eighteen are replayed here. `no-module` is one of them
/// and not a skipped one: it ran with the pin's module configuration not naming
/// `PresenceModule`, so nothing was registered, nothing was posted and nothing
/// went out, and Ferroan reads that configuration as `[Modules]
/// Setup_PresenceModule = disabled` (`RegionConfig::presence_module`), which
/// leaves the method unregistered and the guard in `request_generic` sends the
/// packet to its `_` arm. The last two cases carry no case-level datagram:
/// `uuid-ctor`'s thirty rows probe the constructor and are replayed in
/// `ferroan-protocol`'s `presence_module_uuid`, and `uuid-ladder`'s fourteen rows
/// each carry one, which is replayed below after the cases — thirty-two
/// datagrams in all.
///
/// The one substituted piece in a replayed record is the serve loop's read of the
/// answer channel: this takes the answer off it and calls
/// `apply_generic_answer`, which is that arm's whole body. The worker that drains
/// the request queue is the production one.
/// `a_group_chat_session_dialog_posts_the_scene_call` stops at the post; this
/// goes past it, because the (322) and (323) are the row's answer.
#[tokio::test(start_paused = true)]
async fn the_recorded_generic_message_becomes_the_recorded_notifications() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/presence-module/observations.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(
        fixture["env"]["openmetaverse"].as_str(),
        Some("1.2.0.0"),
        "the recording's libopenmetaverse, which is where the uuid constructor \
         the two probe cases measure comes from"
    );

    // The circuit's own ids are the recording's. The packet carries them in
    // AgentData and `valid_packet_ids` compares the two, so a circuit built
    // from `identity` would drop every recorded datagram at the door.
    let expect = CircuitExpect {
        agent_id: Uuid::parse_str(fixture["env"]["agent"].as_str().unwrap()).unwrap(),
        session_id: Uuid::parse_str(fixture["env"]["session"].as_str().unwrap()).unwrap(),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };

    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 20, "the recording carries twenty cases");
    let mut replayed = 0;
    for case in cases {
        let name = case["case"].as_str().unwrap();
        if case["in"].as_str().is_none() {
            // The two constructor probes: no case-level datagram, so nothing to
            // replay here. The ladder's rows carry one each, below.
            assert!(
                matches!(name, "uuid-ladder" | "uuid-ctor"),
                "{name} carries neither a datagram nor a probe's name"
            );
            continue;
        }
        replayed += 1;
        replay_recorded_datagram(&expect, name, case).await;
    }
    assert_eq!(replayed, 18, "cases carried a datagram");

    // The ladder's fourteen rows are fourteen more datagrams of the same shape,
    // each carrying one parameter spelling instead of a whole scenario. The eight
    // whose text the constructor will not read are the ones worth here: the
    // circuit posts the text anyway, because the pin's handler does, and what
    // comes back off the outbox is nothing, which is what the pin sent.
    let rows = cases
        .iter()
        .find(|case| case["case"].as_str() == Some("uuid-ladder"))
        .expect("the recording carries the ladder")["rows"]
        .as_array()
        .expect("the ladder's rows");
    for row in rows {
        let name = format!("uuid-ladder/{}", row["row"].as_str().expect("the row name"));
        replayed += 1;
        replay_recorded_datagram(&expect, &name, row).await;
    }
    assert_eq!(rows.len(), 14, "the recording carries fourteen ladder rows");
    assert_eq!(
        replayed, 32,
        "datagrams ran end to end: the eighteen cases and the ladder's rows"
    );
}

/// One `GenericMessage` (261) datagram carrying the method and the parameters,
/// built the way the pin's send path builds one: the method text with its NUL
/// and each parameter with its own, which `Util.FieldToString` (`Util.cs`
/// 1680-1740) reads back as the text without it.
///
/// `sequence` is the viewer's own counter and every datagram on a circuit carries
/// a different one: a reliable packet whose sequence the circuit has already
/// noted is a retransmission and is dropped at `circuit.rs` 3760 before the door
/// is reached, so two requests at one sequence would be one request.
fn generic_datagram(expect: &CircuitExpect, args: &[Uuid], sequence: u32) -> Vec<u8> {
    generic_datagram_named(expect, b"requestonlinenotification\0", args, sequence)
}

/// The same datagram with any method name in it, which is the shape a
/// `UserProfileModule` read arrives in (Q860) as well as the shape
/// [`generic_datagram`]'s presence method does: the pin decodes both the same way
/// and looks both up in the one dictionary (`LLClientView.cs` 8990 reads the name,
/// 8997-9001 the parameters, 8992 the lookup), so one builder serves both halves
/// and a test that needs the two rows in one queue needs no second wire format.
fn generic_datagram_named(
    expect: &CircuitExpect,
    method: &[u8],
    args: &[Uuid],
    sequence: u32,
) -> Vec<u8> {
    use ferroan_protocol::msgs::generic_message::ParamList;
    let mut message = GenericMessage::default();
    message.agent_data.agent_id = expect.agent_id;
    message.agent_data.session_id = expect.session_id;
    message.method_data.method = method.to_vec();
    message.param_list = args
        .iter()
        .map(|id| ParamList {
            parameter: format!("{id}\0").into_bytes(),
        })
        .collect();
    wire(&message, sequence, &[])
}

/// Q862's order on one circuit: two requests, the first lookup held open.
///
/// The pin queues each method on the client's own job engine
/// (`LLClientView.cs` 786) and builds that queue with the single-worker default
/// (`JobEngine.cs` 71 and 75), running one action to completion (246) before it
/// takes the next. So the second request's lookup does not begin until the first
/// has finished, and the two answers reach the serve loop in the order the viewer
/// posted them. A task per request lets a slow first lookup land after a newer
/// one and overwrite the status it supersedes.
///
/// The hold is a gate the test opens and not a delay, so the overlap is the real
/// thing: the second request is admitted and queued while the first is still
/// running. The three assertions below are the three things a concurrent pair
/// gets in the wrong order — what started, what finished, and what the serve
/// loop's channel carries.
#[tokio::test(start_paused = true)]
async fn two_overlapping_presence_requests_finish_in_the_order_they_arrived() {
    let expect = CircuitExpect {
        agent_id: Uuid::parse_str("00000000-0000-4000-8000-000000000862").unwrap(),
        session_id: Uuid::parse_str("00000000-0000-4000-8000-000000000863").unwrap(),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let asked = [
        Uuid::parse_str("00000000-0000-4000-8000-000000000870").unwrap(),
        Uuid::parse_str("00000000-0000-4000-8000-000000000871").unwrap(),
        Uuid::parse_str("00000000-0000-4000-8000-000000000872").unwrap(),
    ];

    let started: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let finished: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let gate = Arc::new(Notify::new());
    let hold = Arc::clone(&gate);
    let seen_started = Arc::clone(&started);
    let seen_finished = Arc::clone(&finished);
    let scene: LoginScene = Arc::new(move |_agent, call| {
        let SceneCall::RequestOnlineNotification(args) = call else {
            return Ok(SceneReply::Missing).into();
        };
        let label = if args.len() == 1 { "a" } else { "b" };
        seen_started
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(label);
        let hold = Arc::clone(&hold);
        let seen_finished = Arc::clone(&seen_finished);
        SceneAnswer::wait(async move {
            // The first lookup is the slow one. It holds the worker until the
            // test opens the gate, by which time the second request is queued
            // behind it and admitted against the bound.
            if label == "a" {
                hold.notified().await;
            }
            let ids = args
                .iter()
                .map(|text| Uuid::parse_str(text).expect("the test's own text"))
                .collect();
            seen_finished
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(label);
            Ok(SceneReply::PresenceNotifications(
                ScenePresenceNotifications {
                    online: ids,
                    offline: Vec::new(),
                },
            ))
        })
    });

    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state
        .throttle
        .set_throttles(&ferroan_bot::throttle::initial_throttle_bytes(), 1.0);
    state.login_scene = Some(Arc::clone(&scene));
    let (engine, mut rx) = spawn_async_engine(scene, expect.agent_id);
    state.async_engine = Some(engine);
    let inflight = state
        .async_engine
        .as_ref()
        .expect("the worker installed the engine")
        .presence
        .clone();

    let io = FakeIo::default();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &generic_datagram(&expect, &asked[..1], 4),
    )
    .await;
    for _ in 0..256 {
        if started.lock().unwrap().len() == 1 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        *started.lock().unwrap(),
        ["a"],
        "the first lookup is running"
    );

    handle_packet(
        &mut state,
        &io,
        &expect,
        &generic_datagram(&expect, &asked[1..], 5),
    )
    .await;
    // Yield past the point where a second task would have started its own
    // lookup. A queued job cannot: the worker is inside the first one.
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        *started.lock().unwrap(),
        ["a"],
        "the second request is queued behind the first and not running beside it"
    );
    assert_eq!(
        inflight.load(Ordering::Acquire),
        2,
        "both requests are admitted against the bound"
    );

    gate.notify_one();
    let mut answers = Vec::new();
    for _ in 0..256 {
        while let Ok(AsyncAnswer::Presence(GenericAnswer::PresenceNotifications(notices))) =
            rx.try_recv()
        {
            answers.push(notices);
        }
        if answers.len() == 2 && inflight.load(Ordering::Acquire) == 0 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        inflight.load(Ordering::Acquire),
        0,
        "both lookups settled before the wait ended"
    );
    assert_eq!(
        *finished.lock().unwrap(),
        ["a", "b"],
        "the pin's one worker finishes an action before it takes the next"
    );
    assert_eq!(answers.len(), 2, "both answers reached the channel");
    assert_eq!(
        answers[0].online,
        asked[..1].to_vec(),
        "the first request's answer is first"
    );
    assert_eq!(
        answers[1].online,
        asked[1..].to_vec(),
        "the second request's answer is second"
    );
}

/// Q860's order **across** the two halves of the pin's generic-message
/// dictionary: a classifieds read held open at the region, and a presence
/// request posted behind it from the same viewer.
///
/// The review that asked for this fix found a viewer receiving one (322) before
/// the (42) it had asked for first, because Ferroan ran one worker per row and
/// the two queues were independent. The pin cannot do that. `m_asyncPacketProcess`
/// is built per client (`LLClientView.cs` 555) and left at its default concurrency
/// of one (`JobEngine.cs` 71 and 75), `HandleGenericMessage` looks the method up
/// in the one dictionary every module fills (8536, 8992) and invokes the handler
/// it found inline at 9006, and `QueueJob` puts the work on that one queue (786)
/// running one action to completion (246) before it takes the next. So
/// `PresenceModule`'s `requestonlinenotification` (`PresenceModule.cs` 113, whose
/// handler asks the presence service at 124) and `UserProfileModule`'s
/// `avatarclassifiedsrequest` (`UserProfileModule.cs` 433, whose RPC is at 563)
/// are one queue and one job at a time, and a presence lookup cannot start while
/// a classifieds call is pending.
///
/// So this holds the first service call open, posts the second from the same
/// viewer, and checks the three things two workers got wrong: the second call has
/// not started, each row has admitted its own request against its own count while
/// the one queue holds one job, and when the first is released the two answers
/// leave the engine in the order the viewer posted them. That last is the order
/// the serve loop writes their packets onto the outbox in — the loop is one task
/// reading one channel (`AsyncAnswer`) and `enqueue_task` appends to the one
/// outbox, so nothing between the engine and the wire can reorder the pair, which
/// is why two answer channels would have been the bug and not a detail.
#[tokio::test(start_paused = true)]
async fn a_presence_request_does_not_overtake_a_held_profile_read() {
    let expect = CircuitExpect {
        agent_id: Uuid::parse_str("00000000-0000-4000-8000-000000000860").unwrap(),
        session_id: Uuid::parse_str("00000000-0000-4000-8000-000000000861").unwrap(),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    // The avatar both requests ask about, so the two answers are told apart by
    // which row wrote them and not by whose id they carry.
    let asked = Uuid::parse_str("00000000-0000-4000-8000-000000000870").unwrap();

    let started: Arc<Mutex<Vec<&'static str>>> = Arc::default();
    let gate = Arc::new(Notify::new());
    let hold = Arc::clone(&gate);
    let seen = Arc::clone(&started);
    let scene: LoginScene = Arc::new(move |_agent, call| {
        // Which row this call is, by the shape the engine carries it in.
        let label = match &call {
            SceneCall::GenericMessage { .. } => "classifieds",
            SceneCall::RequestOnlineNotification(_) => "presence",
            _ => return SceneAnswer::Ready(Ok(SceneReply::Missing)),
        };
        seen.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(label);
        let hold = Arc::clone(&hold);
        SceneAnswer::wait(async move {
            // The classifieds call is the slow one: it holds the engine until the
            // test opens the gate, by which time the presence request is queued
            // behind it and admitted against its own count.
            if label == "classifieds" {
                hold.notified().await;
            }
            match label {
                "classifieds" => Ok(SceneReply::Classifieds {
                    target: asked,
                    classifieds: vec![(asked, "held".to_owned())],
                }),
                _ => Ok(SceneReply::PresenceNotifications(
                    ScenePresenceNotifications {
                        online: vec![asked],
                        offline: Vec::new(),
                    },
                )),
            }
        })
    });

    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state
        .throttle
        .set_throttles(&ferroan_bot::throttle::initial_throttle_bytes(), 1.0);
    state.login_scene = Some(Arc::clone(&scene));
    let (engine, mut answers) = spawn_async_engine(scene, expect.agent_id);
    state.async_engine = Some(engine);
    let installed = state
        .async_engine
        .as_ref()
        .expect("the engine is installed");
    let presence_inflight = Arc::clone(&installed.presence);
    let profile_inflight = Arc::clone(&installed.profile);

    let io = FakeIo::default();
    handle_packet(
        &mut state,
        &io,
        &expect,
        &generic_datagram_named(&expect, b"avatarclassifiedsrequest\0", &[asked], 4),
    )
    .await;
    for _ in 0..256 {
        if started.lock().unwrap().len() == 1 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        *started.lock().unwrap(),
        ["classifieds"],
        "the classifieds call is running and held"
    );

    // The online-notification request the review posted from the same viewer
    // while the classifieds call was still out.
    handle_packet(
        &mut state,
        &io,
        &expect,
        &generic_datagram(&expect, &[asked], 5),
    )
    .await;
    // Yield past the point where a second worker would have started its own
    // lookup. One worker cannot: it is inside the first job.
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        *started.lock().unwrap(),
        ["classifieds"],
        "the presence lookup has not started: the pin's one worker is still inside the classifieds call"
    );
    assert_eq!(
        (
            profile_inflight.load(Ordering::Acquire),
            presence_inflight.load(Ordering::Acquire)
        ),
        (1, 1),
        "each row admitted its own request against its own count while the one queue holds one job"
    );

    gate.notify_one();
    let mut order = Vec::new();
    for _ in 0..256 {
        while let Ok(answer) = answers.try_recv() {
            order.push(match answer {
                AsyncAnswer::Profile(ProfileRequest::Classifieds { classifieds, .. }) => {
                    format!("classifieds:{}", classifieds[0].1)
                }
                AsyncAnswer::Presence(GenericAnswer::PresenceNotifications(notices)) => {
                    format!("presence:{}", notices.online.len())
                }
                other => panic!("the engine answered {other:?}"),
            });
        }
        if order.len() == 2
            && profile_inflight.load(Ordering::Acquire) == 0
            && presence_inflight.load(Ordering::Acquire) == 0
        {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        profile_inflight.load(Ordering::Acquire),
        0,
        "the profile job settled before the wait ended"
    );
    assert_eq!(
        presence_inflight.load(Ordering::Acquire),
        0,
        "the presence job settled before the wait ended"
    );
    assert_eq!(
        order,
        ["classifieds:held", "presence:1"],
        "the two replies left in the order the viewer posted them, the (42) before the (322)"
    );
}

/// The shared answer channel's own bound, which Q860's review fix had to give an
/// id of its own rather than report under the two rows it is built from:
/// `client.async-answers`, its row `docs/limits/client.async-answers.md`.
///
/// The worker lowers a row's count when it **sends** an answer and not when the
/// serve loop **drains** it, so the two admission caps do not bound what that
/// channel can hold. A serve loop that is slow or stopped lets finished answers
/// pile up to the channel's depth while the counts fall back to zero, and the next
/// job's answer then finds it full and is dropped — the viewer never getting a
/// reply the region already sent.
///
/// Both caps holding throughout is the point and not a detail of the setup: the
/// two bridges' own full arms are unreachable, an admitted job occupying a slot of
/// the same depth until the worker finishes it, so this is the one place a refusal
/// can happen while both counts are inside their caps.
///
/// The expectation is Ferroan's own bound and its readout, and not a figure read
/// off the wire: the pin has no counterpart queue at all, `HandleGenericMessage`
/// invoking whichever handler the one dictionary named inline at `LLClientView.cs`
/// 9006 inside the one job `ProcessPacketMethod` queued at 786, so a handler's own
/// sends go onto the client's one packet outbox with nothing between them and the
/// wire. What the pin witnesses is the sharing — one engine, one job at a time —
/// and the drop is Ferroan's answer to a serve loop that has stopped draining.
///
/// The witness is the pair of assertions either side of the seventeenth job:
/// removing the `drop_bound` in that arm reddens the second, and shrinking the
/// channel below the two caps reddens the first, which says sixteen answers fit
/// and nothing was dropped before the seventeenth.
#[tokio::test(start_paused = true)]
async fn a_stalled_serve_loop_drops_the_answer_past_the_channel_and_reports_that_id() {
    let expect = CircuitExpect {
        agent_id: Uuid::parse_str("00000000-0000-4000-8000-000000000860").unwrap(),
        session_id: Uuid::parse_str("00000000-0000-4000-8000-000000000861").unwrap(),
        generation: Uuid::nil(),
        circuit_code: 1,
        region_id: captured_config().region_id,
    };
    let asked = Uuid::parse_str("00000000-0000-4000-8000-000000000870").unwrap();

    // A scene that answers every call at once. This test is about what happens to
    // finished answers and not about what makes them, so nothing is held open and
    // the only gate is the serve loop it never runs.
    let finished = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&finished);
    let scene: LoginScene = Arc::new(move |_agent, call| {
        counted.fetch_add(1, Ordering::AcqRel);
        let reply = match &call {
            SceneCall::GenericMessage { .. } => Ok(SceneReply::Classifieds {
                target: asked,
                classifieds: vec![(asked, "answered".to_owned())],
            }),
            SceneCall::RequestOnlineNotification(_) => Ok(SceneReply::PresenceNotifications(
                ScenePresenceNotifications {
                    online: vec![asked],
                    offline: Vec::new(),
                },
            )),
            _ => Ok(SceneReply::Missing),
        };
        SceneAnswer::Ready(reply)
    });

    let mut state = State::new(captured_config(), ArrivalConfig::default());
    state.peer = Some(peer());
    state
        .throttle
        .set_throttles(&ferroan_bot::throttle::initial_throttle_bytes(), 1.0);
    state.login_scene = Some(Arc::clone(&scene));
    let (engine, mut answers) = spawn_async_engine(scene, expect.agent_id);
    state.async_engine = Some(engine);
    let installed = state
        .async_engine
        .as_ref()
        .expect("the engine is installed");
    let presence_inflight = Arc::clone(&installed.presence);
    let profile_inflight = Arc::clone(&installed.profile);

    let before = limit_hits(ferroan_diag::CLIENT_ASYNC_ANSWERS, "drop");
    let io = FakeIo::default();
    // Sixteen jobs, each row's cap of eight, so both counts reach their caps and
    // neither bridge's own full arm is what could fire here.
    for sequence in 1..=8_u32 {
        handle_packet(
            &mut state,
            &io,
            &expect,
            &generic_datagram_named(&expect, b"avatarclassifiedsrequest\0", &[asked], sequence),
        )
        .await;
    }
    for sequence in 1..=8_u32 {
        handle_packet(
            &mut state,
            &io,
            &expect,
            &generic_datagram(&expect, &[asked], 100 + sequence),
        )
        .await;
    }

    // The worker answers all sixteen into the channel this test never drains.
    for _ in 0..4096 {
        if finished.load(Ordering::Acquire) == 16 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        finished.load(Ordering::Acquire),
        16,
        "the worker finished every admitted job"
    );
    assert_eq!(
        (
            profile_inflight.load(Ordering::Acquire),
            presence_inflight.load(Ordering::Acquire)
        ),
        (0, 0),
        "both counts are back to zero, which is what lets a seventeenth job in"
    );
    assert_eq!(
        limit_hits(ferroan_diag::CLIENT_ASYNC_ANSWERS, "drop"),
        before,
        "sixteen answers fit the channel, so nothing was dropped before the seventeenth"
    );

    // The seventeenth. Its row's count is free, so it is admitted, answered, and
    // its answer finds the channel full.
    handle_packet(
        &mut state,
        &io,
        &expect,
        &generic_datagram_named(&expect, b"avatarclassifiedsrequest\0", &[asked], 501),
    )
    .await;
    for _ in 0..4096 {
        if limit_hits(ferroan_diag::CLIENT_ASYNC_ANSWERS, "drop") > before {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(
        limit_hits(ferroan_diag::CLIENT_ASYNC_ANSWERS, "drop"),
        before + 1,
        "the seventeenth answer is dropped under the channel's own id and not under either row's"
    );
    assert_eq!(
        (
            profile_inflight.load(Ordering::Acquire),
            presence_inflight.load(Ordering::Acquire)
        ),
        (0, 0),
        "the dropped answer's job still settles its own count"
    );

    // The drop cost the seventeenth answer and none of the sixteen: the channel
    // still holds every one the worker sent before it.
    let mut kept = 0;
    while let Ok(answer) = answers.try_recv() {
        match answer {
            AsyncAnswer::Profile(ProfileRequest::Classifieds { .. })
            | AsyncAnswer::Presence(GenericAnswer::PresenceNotifications(_)) => kept += 1,
            other => panic!("the engine answered {other:?}"),
        }
    }
    assert_eq!(
        kept, 16,
        "the sixteen answers the channel already held are intact"
    );
}
