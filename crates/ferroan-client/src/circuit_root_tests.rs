// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Root-transition ordering and cancellation through the actual circuit handler.
//! C# sources and their licences are recorded in circuit.rs.

use super::*;
use ferroan_protocol::msgs::AgentMovementComplete;
use ferroan_protocol::{build_packet, parse_packet};
use std::sync::Mutex;

#[derive(Default)]
struct RecordedIo(Mutex<Vec<Vec<u8>>>);
impl DatagramIo for RecordedIo {
    async fn recv_from(&self, _: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        std::future::pending().await
    }
    async fn send_to(&self, bytes: &[u8], _: SocketAddr) -> io::Result<usize> {
        self.0.lock().unwrap().push(bytes.to_vec());
        Ok(bytes.len())
    }
}
impl RecordedIo {
    fn arrivals(&self) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|bytes| parse_packet(bytes).unwrap().id == AgentMovementComplete::ID)
            .count()
    }
}
fn peer() -> SocketAddr {
    "127.0.0.1:9000".parse().unwrap()
}
fn identity() -> CircuitExpect {
    CircuitExpect {
        agent_id: Uuid::from_u128(1),
        session_id: Uuid::from_u128(2),
        generation: Uuid::nil(),
        circuit_code: 42,
        region_id: Uuid::from_u128(3),
    }
}
fn wire<M: Msg>(message: &M, sequence: u32) -> IncomingPacket {
    let mut bytes = Vec::new();
    build_packet(message, sequence, true, false, &[], &mut bytes).unwrap();
    parse_packet(&bytes).unwrap()
}
fn movement() -> CompleteAgentMovement {
    let mut movement = CompleteAgentMovement::default();
    movement.agent_data.agent_id = identity().agent_id;
    movement.agent_data.session_id = identity().session_id;
    movement.agent_data.circuit_code = identity().circuit_code;
    movement
}
fn state() -> (State, oneshot::Receiver<RootArrival>) {
    let mut state = State::new(
        HandshakeConfig::for_region(identity().region_id),
        ArrivalConfig::default(),
    );
    let (sender, receiver) = oneshot::channel();
    state.root_arrival = Some(sender);
    (state, receiver)
}
async fn connect(state: &mut State, io: &RecordedIo) {
    let mut login = UseCircuitCode::default();
    login.circuit_code.id = identity().agent_id;
    login.circuit_code.session_id = identity().session_id;
    login.circuit_code.code = identity().circuit_code;
    assert!(
        !state
            .handle(io, peer(), &identity(), &wire(&login, 1), 0)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn validated_root_transition_notifies_before_arrival_and_only_once() {
    let (mut state, mut notification) = state();
    let io = RecordedIo::default();
    let expected = identity();
    let packet = wire(&movement(), 2);
    // An unestablished endpoint must not promote itself with movement alone.
    state
        .handle(&io, peer(), &expected, &packet, 0)
        .await
        .unwrap();
    assert!(matches!(
        notification.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    connect(&mut state, &io).await;
    state
        .handle(&io, peer(), &expected, &packet, 0)
        .await
        .unwrap();
    let token = notification.await.unwrap();
    assert_eq!(io.arrivals(), 0);
    token.complete();
    state.arrival_completion.take().unwrap().await.unwrap();
    state.send_arrival(&io, peer(), &expected).await.unwrap();
    assert_eq!(io.arrivals(), 1);
    assert!(state.arrived);
    assert!(state.root_arrival.is_none());
    // Both retransmitted and newly sequenced movement remain a single root visit.
    for sequence in [2, 3] {
        state
            .handle(&io, peer(), &expected, &wire(&movement(), sequence), 0)
            .await
            .unwrap();
    }
    assert_eq!(io.arrivals(), 1);
}

#[tokio::test]
async fn invalid_peer_identity_and_circuit_do_not_notify_root_arrival() {
    let (mut state, mut notification) = state();
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    let mut sequence = 2;
    let wrong_peer = "127.0.0.1:9001".parse().unwrap();
    state
        .handle(
            &io,
            wrong_peer,
            &identity(),
            &wire(&movement(), sequence),
            0,
        )
        .await
        .unwrap();
    for field in 0..3 {
        let mut message = movement();
        match field {
            0 => message.agent_data.agent_id = Uuid::nil(),
            1 => message.agent_data.session_id = Uuid::nil(),
            _ => message.agent_data.circuit_code += 1,
        }
        sequence += 1;
        state
            .handle(&io, peer(), &identity(), &wire(&message, sequence), 0)
            .await
            .unwrap();
    }
    let mut malformed = wire(&movement(), 10);
    malformed.body.clear();
    state
        .handle(&io, peer(), &identity(), &malformed, 0)
        .await
        .unwrap();
    assert!(matches!(
        notification.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(!state.arrived);
    assert_eq!(io.arrivals(), 0);
}

#[tokio::test]
async fn cancelled_generation_cannot_send_arrival_when_its_token_completes() {
    let (mut old, notification) = state();
    let io = RecordedIo::default();
    connect(&mut old, &io).await;
    let expected = identity();
    let packet = wire(&movement(), 2);
    old.handle(&io, peer(), &expected, &packet, 0)
        .await
        .unwrap();
    let token = notification.await.unwrap();
    drop(old);
    token.complete();
    assert_eq!(io.arrivals(), 0);
    let (new, notification) = state();
    drop(new);
    assert!(
        notification.await.is_err(),
        "a generation without movement must not notify"
    );
}

#[tokio::test]
async fn reporting_receiver_or_token_loss_does_not_refuse_movement() {
    for drop_receiver in [true, false] {
        let (mut state, notification) = state();
        let io = RecordedIo::default();
        connect(&mut state, &io).await;
        let expected = identity();
        let packet = wire(&movement(), 2);
        if drop_receiver {
            drop(notification);
            state
                .handle(&io, peer(), &expected, &packet, 0)
                .await
                .unwrap();
        } else {
            state
                .handle(&io, peer(), &expected, &packet, 0)
                .await
                .unwrap();
            let token = notification.await.unwrap();
            drop(token);
        }
        assert!(state.arrival_completion.take().unwrap().await.is_err());
        state.send_arrival(&io, peer(), &expected).await.unwrap();
        assert_eq!(io.arrivals(), 1);
    }
}

struct QueuedIo {
    incoming: tokio::sync::Mutex<tokio::sync::mpsc::Receiver<Vec<u8>>>,
    outgoing: RecordedIo,
}
impl DatagramIo for QueuedIo {
    async fn recv_from(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let bytes = self.incoming.lock().await.recv().await.unwrap();
        buffer[..bytes.len()].copy_from_slice(&bytes);
        Ok((bytes.len(), peer()))
    }
    async fn send_to(&self, bytes: &[u8], target: SocketAddr) -> io::Result<usize> {
        self.outgoing.send_to(bytes, target).await
    }
}
async fn enqueue<M: Msg>(sender: &tokio::sync::mpsc::Sender<Vec<u8>>, message: &M, sequence: u32) {
    let mut bytes = Vec::new();
    build_packet(message, sequence, true, false, &[], &mut bytes).unwrap();
    sender.send(bytes).await.unwrap();
}
async fn wait_packet(io: &QueuedIo, matches: impl Fn(&IncomingPacket) -> bool) {
    for _ in 0..128 {
        if io
            .outgoing
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|bytes| matches(&parse_packet(bytes).unwrap()))
        {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("transport stopped while root reporting was held");
}

#[tokio::test(start_paused = true)]
async fn held_reporting_keeps_transport_running_and_allows_completion_logout_or_inactivity() {
    use ferroan_protocol::msgs::RegionHandshake;
    use std::sync::Arc;

    for ending in ["completion", "logout", "inactivity"] {
        let (incoming, receiver) = tokio::sync::mpsc::channel(8);
        let io = Arc::new(QueuedIo {
            incoming: tokio::sync::Mutex::new(receiver),
            outgoing: RecordedIo::default(),
        });
        let (notify, notification) = oneshot::channel();
        let serving_io = Arc::clone(&io);
        let serving = tokio::spawn(async move {
            serve_socket_reporting(
                serving_io.as_ref(),
                identity(),
                HandshakeConfig::for_region(identity().region_id),
                ArrivalConfig::default(),
                CircuitTiming {
                    ack_timeout: Duration::from_secs(10),
                    ..CircuitTiming::default()
                },
                None,
                SceneThrottle::stock(),
                ServeExtra {
                    root_arrival: Some(notify),
                    connected: None,
                    pending: None,
                    stop: None,
                    chat: None,
                    login_scene: None,
                    outfit: ferroan_scene::outfit_window::OutfitWindow::default(),
                    names: None,
                    world_map: None,
                    groups_module: false,
                    presence_module: true,
                    caps: None,
                    teleport_hub: None,
                    home: None,
                    name: None,
                    landmark: None,
                    landmark_asset: None,
                    region_handle: None,
                    throttles: None,
                    peers: None,
                    seated: None,
                },
            )
            .await
        });
        let mut login = UseCircuitCode::default();
        login.circuit_code.id = identity().agent_id;
        login.circuit_code.session_id = identity().session_id;
        login.circuit_code.code = identity().circuit_code;
        enqueue(&incoming, &login, 1).await;
        enqueue(&incoming, &movement(), 2).await;
        let token = notification.await.unwrap();
        let mut ping = StartPingCheck::default();
        ping.ping_id.ping_id = 71;
        enqueue(&incoming, &ping, 3).await;
        wait_packet(&io, |packet| packet.id == CompletePingCheck::ID).await;
        tokio::time::advance(Duration::from_millis(500)).await;
        wait_packet(&io, |packet| {
            packet.id == PacketAck::ID && packet.sequence != 0
        })
        .await;
        tokio::time::advance(Duration::from_millis(500)).await;
        wait_packet(&io, |packet| {
            packet.id == RegionHandshake::ID && packet.resent()
        })
        .await;
        tokio::time::advance(Duration::from_secs(4)).await;
        wait_packet(&io, |packet| packet.id == StartPingCheck::ID).await;
        assert_eq!(io.outgoing.arrivals(), 0);
        if ending == "inactivity" {
            tokio::time::advance(Duration::from_millis(5100)).await;
            assert!(matches!(serving.await.unwrap(), Err(CircuitError::Timeout)));
            token.complete();
            assert_eq!(io.outgoing.arrivals(), 0);
        } else {
            let held = if ending == "completion" {
                token.complete();
                wait_packet(&io, |packet| packet.id == AgentMovementComplete::ID).await;
                None
            } else {
                Some(token)
            };
            let mut logout = LogoutRequest::default();
            logout.agent_data.agent_id = identity().agent_id;
            logout.agent_data.session_id = identity().session_id;
            enqueue(&incoming, &logout, 4).await;
            serving.await.unwrap().unwrap();
            wait_packet(&io, |packet| packet.id == LogoutReply::ID).await;
            if let Some(token) = held {
                token.complete();
                assert_eq!(io.outgoing.arrivals(), 0);
            } else {
                assert_eq!(io.outgoing.arrivals(), 1);
            }
        }
    }
}

/// The source the serve-path test below runs its installed map on: one row per
/// cell of the metre rectangle it was asked for, named after the cell as the
/// grid service lists the regions inside a requested range.
struct ServeCells;

fn cell(value: i32) -> i32 {
    value / 256
}

impl crate::MapBlockSource for ServeCells {
    fn range(
        &self,
        _scope: Uuid,
        min_x: i32,
        max_x: i32,
        min_y: i32,
        max_y: i32,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<crate::MapBlockRow>> + Send + '_>>
    {
        let rows = (cell(min_x)..=cell(max_x))
            .flat_map(move |x| {
                (cell(min_y)..=cell(max_y)).map(move |y| crate::MapBlockRow {
                    region_name: format!("{x},{y}"),
                    loc_x: x * 256,
                    loc_y: y * 256,
                    size_x: 256,
                    size_y: 256,
                    access: 13,
                    terrain_image: Uuid::from_u128(0x11),
                    parcel_image: Uuid::from_u128(0xaa),
                })
            })
            .collect();
        Box::pin(std::future::ready(rows))
    }
}

/// The name source the serve-path test's installed map carries: this test
/// sends no `MapNameRequest`, so the worker it spawns is never asked, and an
/// answer of nothing is the shape a failed grid call takes anyway
/// (GridServicesConnector.cs 412-417).
struct ServeNames;

impl crate::MapNameSource for ServeNames {
    fn names(
        &self,
        _scope: Uuid,
        _name: &str,
        _max: usize,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<crate::MapBlockRow>> + Send + '_>>
    {
        Box::pin(std::future::ready(Vec::new()))
    }
}

/// The serve path hands the circuit the region's world map and the map answers
/// a `MapBlockRequest` off the wire. This drives `serve_socket_reporting` with
/// the `ServeExtra.world_map` slot filled — production's one construction site
/// for it — sends a real request and waits for the `MapBlockReply` on Land.
/// The circuit-level test in `circuit_tests.rs` assigns `state.map_blocks` by
/// hand and the State-level harnesses here pass `world_map: None`, so this is
/// the only test the assignment in the serve path has: remove it, and no
/// request is ever answered.
#[tokio::test(start_paused = true)]
async fn a_served_circuit_answers_a_map_block_request_on_land() {
    use ferroan_protocol::msgs::MapBlockReply;

    let (incoming, receiver) = tokio::sync::mpsc::channel(8);
    let io = Arc::new(QueuedIo {
        incoming: tokio::sync::Mutex::new(receiver),
        outgoing: RecordedIo::default(),
    });
    let (notify, notification) = oneshot::channel();
    let source = Arc::new(ServeCells);
    let world = WorldMap::start(
        Arc::clone(&source) as Arc<dyn crate::MapBlockSource>,
        Arc::new(ServeNames) as Arc<dyn crate::MapNameSource>,
        identity().region_id,
        "Region".to_owned(),
    );
    let serving_io = Arc::clone(&io);
    let serving = tokio::spawn(async move {
        serve_socket_reporting(
            serving_io.as_ref(),
            identity(),
            HandshakeConfig::for_region(identity().region_id),
            ArrivalConfig::default(),
            CircuitTiming {
                ack_timeout: Duration::from_secs(10),
                ..CircuitTiming::default()
            },
            None,
            SceneThrottle::stock(),
            ServeExtra {
                root_arrival: Some(notify),
                connected: None,
                pending: None,
                stop: None,
                chat: None,
                login_scene: None,
                outfit: ferroan_scene::outfit_window::OutfitWindow::default(),
                names: None,
                world_map: Some(world),
                groups_module: false,
                presence_module: true,
                caps: None,
                teleport_hub: None,
                home: None,
                name: None,
                landmark: None,
                landmark_asset: None,
                region_handle: None,
                throttles: None,
                peers: None,
                seated: None,
            },
        )
        .await
    });
    let mut login = UseCircuitCode::default();
    login.circuit_code.id = identity().agent_id;
    login.circuit_code.session_id = identity().session_id;
    login.circuit_code.code = identity().circuit_code;
    enqueue(&incoming, &login, 1).await;
    enqueue(&incoming, &movement(), 2).await;
    let token = notification.await.unwrap();
    // The root visit completes as it does in production: the notification's
    // token is completed and the arrival's own land packets go out beside the
    // map reply, which the filter below picks out by message number.
    token.complete();

    let mut request = MapBlockRequest::default();
    request.agent_data.agent_id = identity().agent_id;
    request.agent_data.session_id = identity().session_id;
    request.agent_data.flags = 0x10002;
    request.position_data.min_x = 16;
    request.position_data.max_x = 17;
    request.position_data.min_y = 32;
    request.position_data.max_y = 32;
    enqueue(&incoming, &request, 3).await;

    // The worker answers on its own pass; the serve loop drains the answer and
    // sends it on Land on a later iteration, which the clock advance wakes.
    tokio::time::advance(Duration::from_millis(500)).await;
    for _ in 0..128 {
        let replies: Vec<_> = io
            .outgoing
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|bytes| parse_packet(bytes).unwrap())
            .filter(|packet| packet.id == MapBlockReply::ID)
            .collect();
        if !replies.is_empty() {
            assert_eq!(replies.len(), 1, "one reply for a two-cell rectangle");
            let decoded = replies[0]
                .decode::<MapBlockReply>()
                .expect("the reply decodes");
            assert_eq!(decoded.agent_data.agent_id, identity().agent_id);
            assert_eq!(
                decoded.agent_data.flags, 2,
                "the reply carries the low 16 bits of the request's flag"
            );
            let names: Vec<String> = decoded
                .data
                .iter()
                .map(|block| {
                    // The field carries its terminator (LLClientView.cs
                    // 2167-2170), as in the circuit-level test.
                    let mut name = block.name.clone();
                    name.pop();
                    String::from_utf8_lossy(&name).into_owned()
                })
                .collect();
            assert_eq!(
                names,
                ["16,32", "17,32"],
                "one block per region in the rectangle, from the installed map"
            );
            assert!(
                decoded
                    .data
                    .iter()
                    .all(|block| block.access == 13 && block.map_image_id == Uuid::from_u128(0xaa)),
                "the blocks carry the row's access and, under flag 2, its parcel image"
            );
            assert!(
                !serving.is_finished(),
                "the circuit is still serving after the reply"
            );
            return;
        }
        tokio::time::advance(Duration::from_millis(250)).await;
        tokio::task::yield_now().await;
    }
    panic!("no MapBlockReply came back on Land");
}

fn handshakes(io: &RecordedIo) -> usize {
    use ferroan_protocol::msgs::RegionHandshake;
    io.0.lock()
        .unwrap()
        .iter()
        .filter(|bytes| parse_packet(bytes).unwrap().id == RegionHandshake::ID)
        .count()
}

fn child_state(
    child: bool,
) -> (
    State,
    crate::return_hop::ReturnSlot,
    oneshot::Receiver<RootArrival>,
) {
    let slot = crate::return_hop::ReturnSlot::new(child);
    let arrival = ArrivalConfig {
        return_slot: Some(slot.clone()),
        position: [10.0, 10.0, 10.0],
        look_at: [0.0, 1.0, 0.0],
        ..ArrivalConfig::default()
    };
    let mut state = State::new(HandshakeConfig::for_region(identity().region_id), arrival);
    let (sender, receiver) = oneshot::channel();
    state.root_arrival = Some(sender);
    (state, slot, receiver)
}

#[tokio::test]
async fn a_new_child_waits_for_the_update_without_a_second_handshake() {
    let (mut state, slot, mut notification) = child_state(true);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    assert_eq!(handshakes(&io), 1);
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 2), 0)
        .await
        .unwrap();
    assert!(state.return_wait);
    assert_eq!(handshakes(&io), 1);
    assert!(matches!(
        notification.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(slot.is_child());
    assert!(!slot.is_view());
}

#[tokio::test]
async fn a_view_child_completes_movement_without_a_root_report() {
    let slot = crate::return_hop::ReturnSlot::new_view();
    let arrival = ArrivalConfig {
        return_slot: Some(slot.clone()),
        position: [-56.0, 128.0, 6.916],
        look_at: [0.0, 1.0, 0.0],
        ..ArrivalConfig::default()
    };
    let mut state = State::new(HandshakeConfig::for_region(identity().region_id), arrival);
    let (sender, mut notification) = oneshot::channel();
    state.root_arrival = Some(sender);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 2), 0)
        .await
        .unwrap();
    assert!(state.arrived);
    assert!(!state.return_wait);
    assert!(!state.return_started);
    assert_eq!(io.arrivals(), 0);
    assert!(matches!(
        notification.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(slot.is_view());
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 3), 0)
        .await
        .unwrap();
    assert!(!state.return_wait);
    assert_eq!(io.arrivals(), 0);
    assert!(matches!(
        notification.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert!(slot.is_view());
}

/// The pin raises `OnCompleteMovementToRegion` for every
/// `CompleteAgentMovement` whose circuit code matches — `LLClientView.cs`
/// 9456–9463 carries no root-or-child guard and no dedup — so the region's
/// arrival listener sees a second root packet too, and a packet with another
/// circuit code raises nothing.
#[tokio::test]
async fn the_arrival_listener_fires_on_every_matching_complete_movement() {
    let (tx, mut rx) = mpsc::channel(4);
    let arrival = ArrivalConfig {
        movement: Some(tx),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(HandshakeConfig::for_region(identity().region_id), arrival);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    for sequence in [2, 3] {
        state
            .handle(&io, peer(), &identity(), &wire(&movement(), sequence), 0)
            .await
            .unwrap();
        assert_eq!(rx.try_recv(), Ok(MovementComplete));
    }
    let mut other = movement();
    other.agent_data.circuit_code += 1;
    state
        .handle(&io, peer(), &identity(), &wire(&other, 4), 0)
        .await
        .unwrap();
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

/// A view child's and a staged child's completed movement fire the listener
/// as well: the pin's event has no root-or-child guard, so a Hypergrid
/// visitor's arrival on either circuit kind reaches the handler.
#[tokio::test]
async fn a_view_child_and_a_child_complete_movement_fire_the_arrival_listener() {
    for slot in [
        crate::return_hop::ReturnSlot::new_view(),
        crate::return_hop::ReturnSlot::new(true),
    ] {
        let (tx, mut rx) = mpsc::channel(4);
        let arrival = ArrivalConfig {
            return_slot: Some(slot.clone()),
            movement: Some(tx),
            ..ArrivalConfig::default()
        };
        let mut state = State::new(HandshakeConfig::for_region(identity().region_id), arrival);
        let io = RecordedIo::default();
        connect(&mut state, &io).await;
        state
            .handle(&io, peer(), &identity(), &wire(&movement(), 2), 0)
            .await
            .unwrap();
        assert_eq!(rx.try_recv(), Ok(MovementComplete));
    }
}

/// A full listener channel drops the event and the packet loop moves on: a
/// dropped firing costs nothing, because the region's wiring holds its fetch
/// back while its forward delivers nothing, so no firing consumes the stored
/// set. The dropped firing is the bound hit, so its readout reports the
/// channel's configured depth — the bound the
/// `docs/limits/region.movement-listener.md` entry names — and not the live
/// remaining capacity, which is 0 at the instant the full send failed. A channel whose receiver is gone is closed rather than full: its
/// drop is not a bound hit and reports nothing. Both phases live in one test
/// because the counter is process-global and no other test in this binary
/// raises the id.
#[tokio::test]
async fn a_full_listener_channel_drops_without_stalling_the_packet_loop() {
    let (tx, mut rx) = mpsc::channel(4);
    let arrival = ArrivalConfig {
        movement: Some(tx),
        ..ArrivalConfig::default()
    };
    let mut state = State::new(HandshakeConfig::for_region(identity().region_id), arrival);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    // Five firings on the depth-4 channel: the first four queue, the fifth
    // is dropped, and the packet loop never waits on the listener.
    for sequence in [2, 3, 4, 5, 6] {
        state
            .handle(&io, peer(), &identity(), &wire(&movement(), sequence), 0)
            .await
            .unwrap();
    }
    for _ in 0..4 {
        assert_eq!(rx.try_recv(), Ok(MovementComplete));
    }
    assert!(matches!(
        rx.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    assert!(state.arrived);
    // The drop is a bound, so it leaves a readout
    // (`docs/limits/region.movement-listener.md`) with the configured depth
    // as the bound and one past it as the value.
    let report = ferroan_diag::render();
    assert!(
        report.contains(
            "limit region.movement-listener hard drop configured=4 observed=5 route=movement"
        ),
        "the dropped firing reported the configured depth, not the live capacity: {report}"
    );
    assert!(
        ferroan_diag::metrics().lines().any(|line| line.starts_with(
            "ferroan_limit_hits_total{limit=\"region.movement-listener\",action=\"drop\"}"
        )),
        "the dropped firing reported its limit"
    );
    // The receiver is gone: the next firing fails closed, which is not the
    // bound, so the counter stands still.
    drop(rx);
    let hits = || {
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| {
                line.strip_prefix(
                    "ferroan_limit_hits_total{limit=\"region.movement-listener\",action=\"drop\"} ",
                )
                .and_then(|count| count.parse::<u64>().ok())
            })
            .expect("the full channel's drop was counted above")
    };
    let before = hits();
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 7), 0)
        .await
        .unwrap();
    assert_eq!(
        hits(),
        before,
        "a closed listener is gone, not full: its drop is not a bound hit"
    );
}

#[tokio::test]
async fn a_parked_circuit_returns_with_one_handshake_and_the_update_pose() {
    let (mut state, slot, notification) = child_state(false);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 2), 0)
        .await
        .unwrap();
    notification.await.unwrap().complete();
    assert_eq!(handshakes(&io), 1);
    slot.arm_child();
    io.0.lock().unwrap().clear();
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 3), 0)
        .await
        .unwrap();
    assert!(state.return_wait);
    assert_eq!(handshakes(&io), 1);
    state
        .handle(&io, peer(), &identity(), &wire(&movement(), 4), 0)
        .await
        .unwrap();
    assert_eq!(handshakes(&io), 1);
    let origin = Uuid::from_u128(9);
    assert!(slot.store_update(
        crate::return_hop::ReturnPose {
            position: [128.0, 128.0, 30.0],
            look_at: [1.0, 0.0, 0.0],
            origin,
            ..crate::return_hop::ReturnPose::default()
        },
        None,
    ));
    let pose = slot
        .wait_update(std::time::Duration::from_secs(1))
        .await
        .unwrap();
    state.return_wait = false;
    state
        .finish_return(identity().agent_id, pose)
        .await
        .unwrap();
    let mut promotions = slot.take_promotions().unwrap();
    let promoted = promotions.try_recv().unwrap();
    assert_eq!(io.arrivals(), 0);
    slot.note_rooted();
    promoted.complete();
    state.arrival_completion.take().unwrap().await.unwrap();
    state.send_arrival(&io, peer(), &identity()).await.unwrap();
    assert_eq!(io.arrivals(), 1);
    let packet = parse_packet(io.0.lock().unwrap().last().unwrap())
        .unwrap()
        .decode::<AgentMovementComplete>()
        .unwrap();
    assert_eq!(packet.data.position.to_array(), [128.0, 128.0, 30.0]);
    assert_eq!(packet.data.look_at.to_array(), [1.0, 0.0, 0.0]);
    assert!(!slot.is_child());
}

#[tokio::test]
async fn a_child_circuit_moves_to_a_new_endpoint_and_cannot_teleport() {
    use ferroan_protocol::msgs::TeleportFailed;
    let (mut state, slot, _notification) = child_state(true);
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    let other: SocketAddr = "127.0.0.1:9001".parse().unwrap();
    let mut login = UseCircuitCode::default();
    login.circuit_code.id = identity().agent_id;
    login.circuit_code.session_id = identity().session_id;
    login.circuit_code.code = identity().circuit_code;
    assert!(
        state
            .retarget_child(&io, other, &identity(), &wire(&login, 2))
            .await
            .unwrap()
    );
    assert_eq!(state.peer, Some(other));
    assert_eq!(handshakes(&io), 2);
    assert!(slot.is_child());
    login.circuit_code.code += 1;
    assert!(
        state
            .retarget_child(&io, peer(), &identity(), &wire(&login, 3))
            .await
            .unwrap()
    );
    assert_eq!(state.peer, Some(other));
    let (mut rooted, _slot, _notification) = child_state(false);
    rooted.peer = Some(peer());
    assert!(
        !rooted
            .retarget_child(&io, other, &identity(), &wire(&login, 4))
            .await
            .unwrap()
    );

    let region = crate::teleport::TeleportRegion::flat([128.0, 128.0, 25.0]);
    let (mut state, _slot, _notification) = child_state(true);
    state.arrival.teleport = Some(region);
    state.peer = Some(peer());
    state.arrived = true;
    let request = |sequence| {
        let mut message = TeleportLocationRequest::default();
        message.agent_data.agent_id = identity().agent_id;
        message.agent_data.session_id = identity().session_id;
        message.info.region_handle = 0;
        message.info.position = [40.0, 200.0, 30.0].into();
        message.info.look_at = [1.0, 0.0, 0.0].into();
        wire(&message, sequence)
    };
    io.0.lock().unwrap().clear();
    state
        .handle(&io, peer(), &identity(), &request(5), 0)
        .await
        .unwrap();
    let failed = parse_packet(&io.0.lock().unwrap()[0])
        .unwrap()
        .decode::<TeleportFailed>()
        .unwrap();
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        crate::teleport::FAIL_CHILD
    );
    state.in_transit = true;
    io.0.lock().unwrap().clear();
    state
        .handle(&io, peer(), &identity(), &request(6), 0)
        .await
        .unwrap();
    let failed = parse_packet(&io.0.lock().unwrap()[0])
        .unwrap()
        .decode::<TeleportFailed>()
        .unwrap();
    assert_eq!(
        ferroan_protocol::field_str(&failed.info.reason),
        FAIL_INCOMPLETE
    );
}

/// Q374a: open `expect`'s circuit from `from`, as [`connect`] does for the
/// identity and the loopback peer. The address a viewer's circuit is reached
/// from is the only input the published address has, so a test that varies it
/// varies the transport and nothing else.
async fn connect_from(
    state: &mut State,
    io: &RecordedIo,
    expect: &CircuitExpect,
    from: SocketAddr,
) {
    let mut login = UseCircuitCode::default();
    login.circuit_code.id = expect.agent_id;
    login.circuit_code.session_id = expect.session_id;
    login.circuit_code.code = expect.circuit_code;
    assert!(
        !state
            .handle(io, from, expect, &wire(&login, 1), 0)
            .await
            .unwrap()
    );
}

/// Q374a, the owner-absent case and the serve's own lifetime. The pin's
/// `IsFromOwnersViewerInRegion` answers false when it finds no presence for the
/// group's owner (`LSLSystemAPI.cs` 15384), so Ferroan holds no address for an
/// agent whose viewer has not published one either, and the lease removes it
/// when the serve ends — the way the pin's `ControllingClient` goes null with
/// the presence.
#[tokio::test]
async fn the_published_viewer_address_is_the_circuit_peer_and_leaves_with_the_serve() {
    let board = ViewerPeerBoard::new();
    let (mut first_state, _first_notification) = state();
    // The owner is absent: nothing has published for this agent yet.
    assert_eq!(board.address(identity().agent_id), None);
    first_state.peers = Some(Arc::clone(&board));
    let io = RecordedIo::default();
    connect(&mut first_state, &io).await;
    assert_eq!(board.address(identity().agent_id), Some(peer()));

    // A proxy header must not count where the pin does not count it. The pin
    // reads `x-remote-ip` off the request and compares it to the owner's own
    // `RemoteEndPoint.Address` (`LSLSystemAPI.cs` 15387, 15389–15390) and never
    // reads `x-forwarded-for`; Ferroan's circuit opens no HTTP socket at all, so
    // the only value that can reach this board is the UDP peer the serve was
    // handed. A second viewer from a second endpoint proves the entry follows
    // its own transport peer and is not a value derived from the first.
    let second = CircuitExpect {
        agent_id: Uuid::from_u128(11),
        ..identity()
    };
    let other: SocketAddr = "203.0.113.9:40000".parse().unwrap();
    let (mut second_state, _second_notification) = state();
    second_state.peers = Some(Arc::clone(&board));
    connect_from(&mut second_state, &io, &second, other).await;
    assert_eq!(board.address(second.agent_id), Some(other));
    assert_eq!(board.address(identity().agent_id), Some(peer()));

    // Each serve ended, so each lease removed its own entry and the other's
    // stayed until its own serve ended.
    drop(second_state);
    assert_eq!(board.address(second.agent_id), None);
    assert_eq!(board.address(identity().agent_id), Some(peer()));
    drop(first_state);
    assert_eq!(board.address(identity().agent_id), None);
}

/// Q374a, two viewers behind one address. The board is keyed by the agent the
/// circuit serves and not by the address, so two agents reached from one UDP
/// peer each hold their own entry and both read back the same address; neither
/// removal takes the other's with it.
#[tokio::test]
async fn two_viewers_behind_one_address_keep_their_own_entries() {
    let board = ViewerPeerBoard::new();
    let first = CircuitExpect {
        agent_id: Uuid::from_u128(21),
        ..identity()
    };
    let second = CircuitExpect {
        agent_id: Uuid::from_u128(22),
        ..identity()
    };
    let shared: SocketAddr = "203.0.113.8:9000".parse().unwrap();
    let io = RecordedIo::default();
    let (mut first_state, _a) = state();
    let (mut second_state, _b) = state();
    first_state.peers = Some(Arc::clone(&board));
    second_state.peers = Some(Arc::clone(&board));
    connect_from(&mut first_state, &io, &first, shared).await;
    connect_from(&mut second_state, &io, &second, shared).await;
    assert_eq!(board.address(first.agent_id), Some(shared));
    assert_eq!(board.address(second.agent_id), Some(shared));

    drop(second_state);
    assert_eq!(board.address(second.agent_id), None);
    assert_eq!(
        board.address(first.agent_id),
        Some(shared),
        "one viewer leaving does not take the address the other still holds"
    );
}

/// Q374a, the child-presence case. A child viewer that re-opens the circuit from
/// another endpoint moves the published address with the peer, and the earlier
/// lease — superseded at the assignment — does not remove the newer entry. The
/// pin's address follows the presence's `ControllingClient` rather than the
/// arrival that created it (`LSLSystemAPI.cs` 15387).
#[tokio::test]
async fn a_child_reopening_from_another_endpoint_moves_the_published_address() {
    let board = ViewerPeerBoard::new();
    let (mut state, _slot, _notification) = child_state(true);
    state.peers = Some(Arc::clone(&board));
    let io = RecordedIo::default();
    connect(&mut state, &io).await;
    assert_eq!(board.address(identity().agent_id), Some(peer()));

    let other: SocketAddr = "127.0.0.1:9001".parse().unwrap();
    let mut login = UseCircuitCode::default();
    login.circuit_code.id = identity().agent_id;
    login.circuit_code.session_id = identity().session_id;
    login.circuit_code.code = identity().circuit_code;
    assert!(
        state
            .retarget_child(&io, other, &identity(), &wire(&login, 2))
            .await
            .unwrap()
    );
    assert_eq!(state.peer, Some(other));
    // The superseded lease for `peer()` is gone by the time this runs, and the
    // entry still names the child's new endpoint: the generation guard held.
    assert_eq!(board.address(identity().agent_id), Some(other));

    drop(state);
    assert_eq!(board.address(identity().agent_id), None);
}

/// Q374a, IPv4 mapped into IPv6. The expectation is the oracle's and not ours:
/// `tools/lsl-http-oracle` on .NET 10.0.14 records
/// `IPAddress.Parse("::ffff:203.0.113.8").ToString()` as the string
/// `::ffff:203.0.113.8`, mapped form kept, and the plain and pure-IPv6 readings
/// of the same run as `203.0.113.8` and `::1` (fixture digest
/// `c04b505271369bd27bff515c03ba68ac634bf228285f96c80cf8483411322384`). The pin
/// compares that string to the `x-remote-ip` header, which the URL module writes
/// from `request.RemoteIPEndPoint.Address.ToString()` (`UrlModule.cs` 781) — the
/// same call — so both sides of the comparison carry the mapped form. Q374a
/// therefore holds the peer the circuit was given, verbatim: un-mapping it here
/// would make Q374's comparison disagree with the pin for exactly this client.
#[tokio::test]
async fn an_ipv4_mapped_circuit_peer_is_carried_in_the_mapped_form() {
    let board = ViewerPeerBoard::new();
    let (mut state, _notification) = state();
    state.peers = Some(Arc::clone(&board));
    let io = RecordedIo::default();
    let from: SocketAddr = "[::ffff:203.0.113.8]:9000".parse().unwrap();
    connect_from(&mut state, &io, &identity(), from).await;

    let published = board.address(identity().agent_id).expect("published");
    assert_eq!(published, from, "the peer is carried whole");
    assert_eq!(
        published.ip().to_string(),
        "::ffff:203.0.113.8",
        "the string the pin compares, as .NET 10.0.14 records it"
    );
    // The port is the circuit's and not part of the pin's read, which is the
    // `.Address` half alone; carrying it is what lets Q374 take that half.
    assert_eq!(published.port(), 9000);
}

/// Q374a: the handle the region's login-scene closure holds must be the address
/// board and not the server, and this is the only witness that can tell the two
/// shapes apart. The closure is stored on `CircuitInner`'s `login_scene` field,
/// and `CircuitServer` is a cloneable `Arc<CircuitInner>`, so a closure capturing
/// a server holds an `Arc` from inside the very field that owns it: the strong
/// count never reaches zero, `Drop for CircuitInner` never runs to abort the
/// reader task or stop the installed map's workers, and the shared UDP socket is
/// never dropped. No serve-level test can see that — the count is private, and
/// nothing asserts on the socket or the reader after a stop — so the weak half of
/// the `Arc` is the witness: it upgrades only while the strong count is above
/// zero. The first half below is the shape an earlier draft of this part had,
/// kept here so the hazard is measured rather than asserted in a comment.
#[tokio::test]
async fn a_login_scene_holding_the_server_keeps_it_alive_and_holding_the_board_does_not() {
    let agent = Uuid::from_u128(1);

    // The cyclic shape: the closure holds a server, and the closure lives on the
    // inner that server points at. Dropping the outer handle leaves the one the
    // closure took, which is the whole of the leak.
    let server = CircuitServer::bind().await.unwrap();
    let cyclic = Arc::downgrade(&server.inner);
    let holding = server.clone();
    server.set_login_scene(Arc::new(move |_agent, _call| {
        let _ = holding.viewer_addresses();
        let result: crate::circuit::SceneResult = Ok(crate::circuit::SceneReply::Missing);
        result.into()
    }));
    drop(server);
    assert!(
        cyclic.upgrade().is_some(),
        "a closure holding a CircuitServer keeps the Arc<CircuitInner> alive, so \
         Drop for CircuitInner never runs and the reader and the map stay up"
    );

    // The shape the arrival seat uses: the handle holds the board and nothing
    // that points back, so the same install leaves the count free to reach zero
    // and the closure, the board and the socket all go with it.
    let server = CircuitServer::bind().await.unwrap();
    let freed = Arc::downgrade(&server.inner);
    let addresses = server.viewer_addresses();
    server.set_login_scene(Arc::new(move |_agent, _call| {
        let _ = addresses.address(agent);
        let result: crate::circuit::SceneResult = Ok(crate::circuit::SceneReply::Missing);
        result.into()
    }));
    drop(server);
    assert!(
        freed.upgrade().is_none(),
        "the handle points only at the board, so the circuit is dropped and its \
         reader task and map workers stop with it"
    );
}
