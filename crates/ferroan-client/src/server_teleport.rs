// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The circuit seat of a server-initiated teleport (Q482c).
//!
//! The pin's `EntityTransferModule` reaches the agent through its
//! `ScenePresence.ControllingClient` (`EntityTransferModule.cs` at Pin10
//! `7dbaf74dd6`: `Teleport` 612-695, `TeleportHome` 1679-1757), so the module
//! sends the `TeleportStart` / `TeleportLocal` / `TeleportFailed` packets and
//! runs the transfer from whatever thread the caller is on. Ferroan splits
//! that: the frame owns the presence check and the landing
//! (`ferroan_scene::server_teleport`), and the circuit — which owns the
//! viewer's socket, task queue and in-transit state — owns the packets and
//! the hop, exactly as it does for the viewer's own `TeleportLocationRequest`.
//!
//! This module is the region-to-circuit leg of that split. The region builds
//! one hub, installs its deliver function as the frame's teleport sink and
//! installs it on the circuit server; every served agent seats itself on the
//! hub when its `UseCircuitCode` opens, the way a chat seat does
//! (`crate::chat`), and the seat's command queue is the only path a
//! server-initiated teleport has to the loop that can send for that viewer.
//! The queue is bounded (`SERVER_TELEPORT_QUEUE`): a full queue drops the
//! command and reports `client.server-teleport-queue`, and an absent seat —
//! one that never opened or whose serve ended — drops it as the pin's null
//! presence leg does, with no packet (`Scene.cs` 5391-5393). The frame's
//! caller carries the refusal either way.
//!
//! `Home` needs one async leg the viewer's request never has: the pin's
//! `TeleportHome` reads the agent's stored home from `GridUserService`
//! (1722-1753) before it calls `Teleport`. [`HomeSource`] is that read; the
//! circuit runs it off the loop — as `begin_hop` runs the transfer — and
//! pushes the answer back onto the same seat.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use uuid::Uuid;

/// Commands one seat queues (docs/LIMITS.md, `client.server-teleport-queue`).
/// The pin has no queue: `Teleport` and `TeleportHome` run synchronously on
/// the caller's thread, and a second call while one runs answers
/// `SetInTransit`'s refusal. Ferroan's seat decouples the frame's push from
/// the loop's drain, so the queue needs a bound; sixteen is four times the
/// pin's own `llTeleportAgent` burst (`SlTeleportBurst = 4`,
/// `LSLSystemAPI.cs` 4383), which is the most a throttled script layer can
/// have in flight, and the in-transit checks on the loop refuse the rest.
pub const SERVER_TELEPORT_QUEUE: usize = 16;

/// The agent's stored home, as `EntityTransferModule.TeleportHome` resolves
/// it: the home region's handle and the `GridUserInfo.HomePosition` /
/// `HomeLookAt` it passes to `Teleport` (1753-1754).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeInfo {
    pub handle: u64,
    pub position: [f32; 3],
    pub look_at: [f32; 3],
}

/// What the region's home source answered. The three refusals carry the
/// pin's own `SendTeleportFailed` sentences (1728, 1738, 1749), and
/// [`HomeOutcome::Failed`] is the connector throwing: C# lets that exception
/// kill the script and sends no packet, so the circuit drops the command the
/// same way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HomeOutcome {
    /// `GetGridUserInfo` and `GetRegionByUUID` both answered (1722-1753).
    Found(HomeInfo),
    /// `GetGridUserInfo` answered null: "Your home region not found" (1728).
    NoUser,
    /// `HomeRegionID.IsZero()`: "Home set not" (1738). The pin's own wording
    /// — the sentence is missing its object — is what the viewer shows, so it
    /// is what Ferroan sends; `docs/TRANQUILLITY_BUGS.md` carries the typo.
    NoHomeSet,
    /// The home region is not on the grid: "Home region not found" (1749).
    NoRegion,
    /// The lookup itself failed. No packet, as C#'s exception sends none.
    Failed,
}

/// The region's read of one agent's stored home: `GridUserServicesConnector`'s
/// `GetGridUserInfo` for the `Home*` fields, then `GridServicesConnector`'s
/// `GetRegionByUUID` for the home region's handle — the two reads
/// `EntityTransferModule.TeleportHome` makes (1722, 1742), which pass
/// `UUID.Zero` as the scope, and the grid store reads as "any scope"
/// (`MySQLRegionData.cs` 147-151 drops the scope filter on a zero scope).
pub trait HomeSource: Send + Sync {
    /// Resolve one agent's home. Runs on the task the circuit spawns for the
    /// command; the boxed future is the shape the workspace's dyn-friendly
    /// async traits keep.
    fn home(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>>;
}

/// What the region's name source answered for a `RegionName` spec (Q511).
/// The pin's `Scene.RequestTeleportLocation` resolves the name before it
/// reaches the module (`Scene.cs` 5402-5417 at Pin10 `7dbaf74dd6`): a region
/// the grid knows answers its handle, a name the grid does not know leaves
/// the handle at zero and the caller sends
/// `SendTeleportFailed("The region '<name>' could not be found.")`, and a
/// connector exception propagates out of the script's own fire-and-forget
/// thread and sends no packet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TeleportNameOutcome {
    /// `GetRegionByName` answered a region: `GridRegion.RegionHandle`, which
    /// `Util.UIntsToLong(RegionLocX, RegionLocY)` packs from the reply's world
    /// location (`IGridService.cs` 496-499).
    Found(u64),
    /// No such region on the grid: the zero handle, and the pin's sentence.
    NotFound,
    /// The lookup itself failed. No packet, as C#'s exception sends none.
    Failed,
}

/// The region's read of one destination region's handle by name:
/// `GridServicesConnector.GetRegionByName` (293-327), the read
/// `Scene.RequestTeleportLocation`'s name overload makes.
///
/// [`HomeSource`] is the same split for the home leg, and for the same
/// reason: the pin runs both lookups synchronously on the caller's thread —
/// the script's, or the `Util.FireAndForget` thread the far `os*` legs hand
/// them to — and Ferroan's frame loop and script thread must not block on
/// HTTP (D6), so the read leaves the circuit's loop and its answer comes back
/// on the same seat.
pub trait TeleportNameSource: Send + Sync {
    /// Resolve one region's handle by name within `scope`. Runs on the task
    /// the circuit spawns for the command; the boxed future is the shape the
    /// workspace's dyn-friendly async traits keep. The two borrows share one
    /// lifetime, spelled out because the return type has two elided candidates
    /// and [`HomeSource::home`]'s single `'_` would not cover both.
    fn region_handle_by_name<'a>(
        &'a self,
        scope: Uuid,
        name: &'a str,
    ) -> Pin<Box<dyn Future<Output = TeleportNameOutcome> + Send + 'a>>;
}

/// The destination a `ServerTeleport::RegionName` spec names beside the name
/// itself (Q511). The read resolves only the handle, so the position, the look
/// and the flags ride back with the answer on the seat's own queue: the
/// resolved teleport is then the one the frame queued, and a second frame call
/// for the same agent cannot substitute its own destination between the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportNameDestination {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub flags: u32,
}

/// One command on a seat's queue.
#[derive(Clone, Debug)]
pub enum ServerTeleportCommand {
    /// The spec the frame queued (`ferroan_scene::ServerTeleport`).
    Request(ferroan_scene::ServerTeleport),
    /// The home resolution the circuit's task pushed back.
    Resolved(HomeOutcome),
    /// The name resolution the circuit's task pushed back (Q511): the name it
    /// resolved — the failure sentence interpolates it — the destination the
    /// spec named, and the answer.
    NameResolved {
        /// The destination's name.
        name: Box<str>,
        /// The position, look and flags the spec carried.
        destination: TeleportNameDestination,
        /// What the grid answered.
        outcome: TeleportNameOutcome,
    },
    /// A caller's pre-start `TeleportStart` (Q663): the packet the pin's
    /// estate handler sends to the prey's own client **before**
    /// `TeleportClientHome` (`EstateRequestHandler.cs` 162 and 196 at Pin10
    /// `7dbaf74dd6`, `SendTeleportStart(16)` — `TeleportFlags.ViaLocation`,
    /// `Constants.cs` 109-149). D250 leaves the pre-start with the caller:
    /// the door carries the teleport, and the caller's own pre-start packet
    /// rides the same seat queue so the per-viewer order is the pin's — 16
    /// first, then whatever the home resolution answers. The flags travel as
    /// the caller passed them; this arm sends no checks of its own, because
    /// the pin's `SendTeleportStart` is a queue-and-send with none, and the
    /// caller's gate ran before the command was queued.
    PreStart(u32),
}

#[derive(Clone)]
struct Seat {
    generation: u64,
    tx: mpsc::Sender<ServerTeleportCommand>,
}

struct Hub {
    seats: Mutex<Arc<HashMap<Uuid, Seat>>>,
    next_generation: AtomicU64,
}

/// The region's seats, one per served agent, keyed by agent id. Cloning shares
/// the map; the circuit server holds one and the frame's sink holds another.
#[derive(Clone)]
pub struct ServerTeleportHub {
    hub: Arc<Hub>,
}

impl Default for ServerTeleportHub {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerTeleportHub {
    /// An empty hub.
    pub fn new() -> Self {
        Self {
            hub: Arc::new(Hub {
                seats: Mutex::default(),
                next_generation: AtomicU64::new(1),
            }),
        }
    }

    /// Queue one spec for the agent's seat. `false` means the seat is absent
    /// or its queue is full; the full case reports the limit, and the absent
    /// case is the viewer that never opened (or one whose serve ended), which
    /// C# answers with a silent return — `GetScenePresence`'s null leg has no
    /// packet either (`Scene.cs` 5391-5393).
    pub fn deliver(&self, agent: Uuid, spec: ferroan_scene::ServerTeleport) -> bool {
        self.queue(agent, ServerTeleportCommand::Request(spec))
    }

    /// Queue a caller's pre-start `TeleportStart` for the agent's seat (Q663),
    /// with the same absence and full-queue answers as [`Self::deliver`]: the
    /// estate handler's `SendTeleportStart(16)`
    /// (`EstateRequestHandler.cs` 162 and 196 at Pin10
    /// `7dbaf74dd6`) is a packet like any other on this seat, and the queue's
    /// bound covers it the same way — D250's `client.server-teleport-queue`
    /// row bounds the seat's commands, and a pre-start is one.
    pub fn deliver_pre_start(&self, agent: Uuid, flags: u32) -> bool {
        self.queue(agent, ServerTeleportCommand::PreStart(flags))
    }

    /// One command onto the agent's seat, shared by [`Self::deliver`] and
    /// [`Self::deliver_pre_start`] so the two answer identically.
    fn queue(&self, agent: Uuid, command: ServerTeleportCommand) -> bool {
        let seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let Some(seat) = seats.get(&agent) else {
            return false;
        };
        match seat.tx.try_send(command) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                ferroan_diag::drop_bound(
                    ferroan_diag::CLIENT_SERVER_TELEPORT_QUEUE,
                    ferroan_diag::Kind::Hard,
                    SERVER_TELEPORT_QUEUE as u64,
                    SERVER_TELEPORT_QUEUE as u64 + 1,
                    "server teleport",
                );
                false
            }
            // Defensive: unreachable while the seat's own ordering holds.
            // `queue` sends under the hub's mutex, and the seat drops its
            // guard — which removes the registration under that same mutex —
            // before its receiver, so a sender that finds a seat in the map
            // always finds a live receiver. The reachable absence is the
            // branch above, the pin's silent null leg; this arm answers the
            // same `false`, and the frame's caller carries the refusal either
            // way (no command vanishes without the caller holding it).
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }

    pub(crate) fn seat(&self, agent: Uuid) -> ServerTeleportSeat {
        let (tx, rx) = mpsc::channel(SERVER_TELEPORT_QUEUE);
        let generation = self.hub.next_generation.fetch_add(1, Ordering::Relaxed);
        let mut seats = self
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Arc::make_mut(&mut seats).insert(
            agent,
            Seat {
                generation,
                tx: tx.clone(),
            },
        );
        ServerTeleportSeat {
            _guard: SeatGuard {
                hub: self.clone(),
                agent,
                generation,
            },
            rx,
            tx,
        }
    }
}

/// One agent's seat, held by its circuit serve. Dropping it — the serve
/// ending, a replacement login seating over it — removes only this
/// registration, the way a chat seat's guard does.
pub struct ServerTeleportSeat {
    _guard: SeatGuard,
    pub(crate) rx: mpsc::Receiver<ServerTeleportCommand>,
    /// The loop's own sender, so a spawned home resolution can push its answer
    /// back onto this seat's queue.
    tx: mpsc::Sender<ServerTeleportCommand>,
}

impl ServerTeleportSeat {
    /// A sender for the seat's queue, for a task the loop spawns for the
    /// agent. `try_send` on it is the bounded push-back.
    pub(crate) fn sender(&self) -> mpsc::Sender<ServerTeleportCommand> {
        self.tx.clone()
    }
}

struct SeatGuard {
    hub: ServerTeleportHub,
    agent: Uuid,
    generation: u64,
}

impl Drop for SeatGuard {
    fn drop(&mut self) {
        let mut seats = self
            .hub
            .hub
            .seats
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if seats
            .get(&self.agent)
            .is_some_and(|seat| seat.generation == self.generation)
        {
            Arc::make_mut(&mut seats).remove(&self.agent);
        }
    }
}

/// Serialises the tests in this crate's two modules that fire or read
/// `client.server-teleport-queue`'s counter: the metrics string is
/// process-wide, and a parallel test's drop would land inside another's
/// window. `a_full_queue_drops_and_reports` and
/// `the_home_door_pushback_tells_full_from_ended_seat` hold it. The lock
/// is an async mutex because the door test holds its guard across awaits;
/// tokio's constructor is not const, so it sits behind a `LazyLock` — the
/// shape the region's own metric serialisers in `groups.rs` and
/// `iar_drive.rs` use.
#[cfg(test)]
pub(crate) static TELEPORT_METRICS: std::sync::LazyLock<tokio::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ferroan_scene::ServerTeleport {
        ferroan_scene::ServerTeleport::Home
    }

    #[test]
    fn a_seat_receives_what_the_hub_delivers() {
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(7);
        let mut seat = hub.seat(agent);
        assert!(hub.deliver(agent, spec()));
        let command = seat.rx.try_recv().unwrap();
        assert!(matches!(
            command,
            ServerTeleportCommand::Request(ferroan_scene::ServerTeleport::Home)
        ));
    }

    #[test]
    fn an_absent_seat_delivers_nothing() {
        let hub = ServerTeleportHub::new();
        assert!(!hub.deliver(Uuid::from_u128(8), spec()));
    }

    #[test]
    fn a_full_queue_drops_and_reports() {
        let _hold = TELEPORT_METRICS.blocking_lock();
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(9);
        let seat = hub.seat(agent);
        for _ in 0..SERVER_TELEPORT_QUEUE {
            assert!(hub.deliver(agent, spec()));
        }
        assert!(!hub.deliver(agent, spec()));
        drop(seat);
    }

    #[test]
    fn dropping_the_seat_removes_only_its_own_generation() {
        let hub = ServerTeleportHub::new();
        let agent = Uuid::from_u128(10);
        let first = hub.seat(agent);
        let mut second = hub.seat(agent);
        drop(first);
        // The replacement seat is still there.
        assert!(hub.deliver(agent, spec()));
        assert!(second.rx.try_recv().is_ok());
        drop(second);
        assert!(!hub.deliver(agent, spec()));
    }
}
