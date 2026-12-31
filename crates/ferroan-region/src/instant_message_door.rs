// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region's instant-message door (Q847, row P4.F3.5a): the
//! [`InstantMessageDoor`] implementation the scene frame runs `llInstantMessage`
//! through, installed at startup over the region's transfer module.
//!
//! Q369 (P4.F3.5) ported the call and recorded the pin's null-module return.
//! It installed nothing: `scene_open.rs` opened the door `None`,
//! `set_instant_message_door` had one caller and that was a test, so every
//! `llInstantMessage` in a shipped region returned at the nil door
//! (`docs/found/Q838.md`, the survey this row answers, at its `InstantMessage`
//! line and in its gap-type list). This module is the implementation.
//!
//! # The pin's three arms
//!
//! `MessageTransferModule.SendInstantMessage`
//! (`MessageTransferModule.cs` 140-184 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a) walks its scenes and then the
//! grid. This installs the first.
//!
//! 1. **A recipient holding a presence here** (152-168): `GetScenePresence`,
//!    the deleted slot skipped, a child agent remembered rather than sent to,
//!    and `sp.ControllingClient.SendInstantMessage(im)` on the first root
//!    found. 176-180 then sends the remembered child when `ToRootOnly` is
//!    false, and `llInstantMessage` leaves it false — 1710 passes no third
//!    argument — so on a frame that holds one presence per agent the two arms
//!    are one question: is the recipient here. This is the arm installed here,
//!    the presence read through [`TerrainFrame::seated`] and the packet posted
//!    through [`TerrainFrame::send_instant_message`];
//!    [`ferroan_scene::instant_message::viewer_message`] is
//!    `LLClientView.SendInstantMessage`'s own field choices
//!    (`LLClientView.cs` 1167-1256), and the bytes it builds are compared against the
//!    C# server's own datagram at `fixtures/trailing/improved-instant-message.bin`.
//! 2. **The grid send** (183, `SendGridInstantMessageViaXMLRPC` 455):
//!    installed by Q944 as [`crate::grid_send`], and reached from here. A
//!    recipient with no presence is the pin's second arm's input, so the
//!    delivery thread hands the message to the region's [`GridSendRoute`]
//!    instead of counting it and dropping it, and the route does the presence
//!    lookup, the region lookup, the `grid_instant_message` post and the
//!    remembered region that 489-602 does. The route is optional: `None` is the
//!    state Q847 shipped in, the message is counted on
//!    [`ScriptInstantMessage::undelivered`] and dropped, and a region whose
//!    grid services are not configured takes that path.
//! 3. **The offline store** — `OfflineMessageModule.UndeliveredMessage`, which
//!    the transfer module raises through `HandleUndeliverableMessage`
//!    (186-205) — **is not installed**, and is not reachable until arm 2 has
//!    decided a message undeliverable. `ferroan_services`' `OfflineImHttp` is
//!    the Robust side of it; the region's `OfflineImClient`
//!    ([`crate::hg_arrival`]) reads the stored set and carries no save client.
//!
//! The door does not drive [`crate::instant_message::MessageTransfer`], the
//! region's own port of the pin's decision loop, and that is deliberate rather
//! than an oversight. `MessageTransfer::send` (313 in that file) walks
//! caller-supplied snapshots — `scenes`, `presence_pages`, `regions`, `send_ok` —
//! because the hypergrid arrival has no frame of its own to ask: it is handed
//! the grid's answers and decides from them. A running region *is* the scene the
//! pin's arm 1 asks, `GetScenePresence` is one [`TerrainFrame::seated`] lookup,
//! and a snapshot would add a copy of every scene's presence and a window in
//! which the snapshot is staler than the frame. Feeding the transfer module here
//! would also answer `Delivery::None` for every message, since an empty
//! `presence_pages` is what a region with no grid knowledge supplies. So the
//! door reads the frame, and [`crate::instant_message`] stays the core the
//! hypergrid routes use.
//!
//! Two more hooks the pin has are not installed. The mute check
//! (`InstantMessageMuteCheck.IsMutedByRecipient`, hooked at 146-151) is
//! [`crate::instant_message`]'s `muted` argument, whose callee is P6.38. And a
//! **group as the target is not the pin's**: `llInstantMessage` hardcodes
//! `fromGroup = false` (1697) and parses the key as one agent's UUID
//! (1681-1682), so there is no group branch to port. The pin's group path is
//! inbound only — `processXMLRPCGridInstantMessage` raises
//! `TriggerUnhandledInstantMessage` when no root presence holds the id, under
//! its own comment that on a group IM the session id and the recipient are the
//! group id (412-421) — and that is the `grid_instant_message` route, not this
//! one. `Scene.Permissions.CanInstantMessage`, which `LLClientView.cs` 1172
//! gates on, refuses nothing at the pin either: its one subscriber is
//! `PermissionsModule.cs` 1520-1522, `return true; // we still did not define this`.
//!
//! # Threading
//!
//! The door runs on the frame thread — the scene-call handler runs inside the
//! frame's request loop while the calling script thread waits — so the
//! installed sink only queues ([`INSTANT_MESSAGE_QUEUE`] deep, a full queue
//! reported on `script.instant-message-queue` and the message dropped, as the
//! region's chat sink drops a note) and returns. One named thread,
//! `ferroan-instant-message`, reads the presence and posts the packet. That
//! thread is off the frame's loop, so it may take the frame's `Pending`
//! answers, which the sink may not: a handler that waited on one would wait on
//! the loop that is running it.
//!
//! The queue is Ferroan's bound and not the pin's. The pin's module bounds
//! nothing, and the one queue it owns for the grid send, `IMXMLRPCSendWorkers`
//! (58, built at 87), is an `ObjectJobEngine` over an unbounded
//! `BlockingCollection<object>` (`ObjectJobEngine.cs` 47 and 66).

use std::sync::Arc;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

use ferroan_diag::{Kind, SCRIPT_INSTANT_MESSAGE_QUEUE, drop_bound};
use ferroan_scene::instant_message::{
    DoorError, InstantMessageDoor, OutboundMessage, viewer_message,
};
use ferroan_scene::{TerrainError, TerrainFrame};

use crate::grid_send::GridSendRoute;

/// The messages the door may hold for its delivery thread: the region's chat
/// route's own depth (`crate::region_scripts::START_CHAT_QUEUE`), and
/// Ferroan's bound rather than the pin's — see the module doc. A message that
/// finds this many already waiting is dropped and reported on
/// `script.instant-message-queue`.
pub const INSTANT_MESSAGE_QUEUE: usize = 64;

/// Why the door could not be installed.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// The delivery thread would not start. Ferroan's own failure and not the
    /// pin's: the pin's module is a plain object the scene constructs, and a
    /// region that cannot start a thread cannot run its frame at all. The door
    /// is left off the frame, so the scene keeps answering the pin's
    /// null-module return rather than taking messages nobody would deliver.
    #[error("the instant-message delivery thread did not start: {0}")]
    Thread(#[from] std::io::Error),
    /// The frame refused the install: stopped, or its request channel closed.
    #[error(transparent)]
    Frame(#[from] TerrainError),
}

/// What the delivery thread takes off the queue: one message the frame built,
/// or the wake [`ScriptInstantMessage::close`] sends so a thread waiting on an
/// empty queue sees the stop.
enum Queued {
    Message(OutboundMessage),
    Stop,
}

/// The sink installed on the frame: it runs on the frame thread inside the
/// scene call, so it queues and returns and never waits.
struct DoorSink {
    tx: SyncSender<Queued>,
}

impl InstantMessageDoor for DoorSink {
    fn send(&self, message: &OutboundMessage) -> Result<(), DoorError> {
        match self.tx.try_send(Queued::Message(message.clone())) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => Ok(()),
            Err(TrySendError::Full(_)) => {
                drop_bound(
                    SCRIPT_INSTANT_MESSAGE_QUEUE,
                    Kind::Hard,
                    u64::try_from(INSTANT_MESSAGE_QUEUE).unwrap_or(u64::MAX),
                    u64::try_from(INSTANT_MESSAGE_QUEUE)
                        .unwrap_or(u64::MAX)
                        .saturating_add(1),
                    "script instant message",
                );
                Ok(())
            }
        }
    }
}

/// The region's `llInstantMessage` route (Q847): the bounded queue the frame's
/// door feeds and the one delivery thread that drains it.
///
/// [`ScriptInstantMessage::install`] spawns the thread and puts the door on the
/// frame in one step, so there is no window in which the frame holds a sink
/// whose queue does not exist.
pub struct ScriptInstantMessage {
    /// The route's sending end, kept only so [`ScriptInstantMessage::close`]
    /// can wake a thread that is waiting on an empty queue. The installed sink
    /// holds its own clone.
    tx: SyncSender<Queued>,
    stop: Arc<AtomicBool>,
    /// `None` once [`ScriptInstantMessage::close`] has joined it.
    worker: Option<JoinHandle<()>>,
    /// Messages the delivery thread found no presence for: the input to the
    /// pin's second arm (183). With a route installed the message went there
    /// and this count is the arm-1 miss rate; without one it is also the count
    /// of the messages the region dropped, which is the state Q847 shipped in.
    undelivered: Arc<AtomicU64>,
}

impl ScriptInstantMessage {
    /// Spawn the delivery thread and install the door on the frame.
    ///
    /// `grid` is Q944's outbound route for a recipient this region holds no
    /// presence for, or `None` when the region has no route to give. It is taken
    /// here and not set later so that there is no window in which the frame
    /// holds a door whose second arm does not exist yet, and the delivery thread
    /// holds it for as long as the thread runs: `close` joins the thread, so the
    /// route's last holder here goes with it.
    ///
    /// Call this once at startup, beside the chat sink's install and before
    /// logins are enabled: a script started later can call `llInstantMessage`
    /// on its first drive. A refusal leaves the region without a door and the
    /// caller logs it and carries on, which is the state Q369 shipped — the
    /// scene's answer is then the pin's null-module return
    /// (`LSLSystemAPI.cs` 1684-1685), and no recipient can tell that apart
    /// from a message the grid took.
    pub async fn install(
        frame: &Arc<TerrainFrame>,
        grid: Option<Arc<GridSendRoute>>,
    ) -> Result<Self, InstallError> {
        let (tx, rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let undelivered = Arc::new(AtomicU64::new(0));
        let weak = Arc::downgrade(frame);
        let flag = Arc::clone(&stop);
        let count = Arc::clone(&undelivered);
        let route = grid;
        let worker = std::thread::Builder::new()
            .name("ferroan-instant-message".to_owned())
            .spawn(move || deliver(rx, &weak, &flag, &count, &route))?;
        // A refusal on the install drops `tx` on the way out and ends the
        // thread, which is blocked on a queue nobody else can feed. The route
        // goes with it: the thread holds the only strong reference this door
        // takes, and `close` joins the thread.
        frame
            .set_instant_message_door(Some(Arc::new(DoorSink { tx: tx.clone() })))?
            .wait()
            .await?;
        Ok(Self {
            tx,
            stop,
            worker: Some(worker),
            undelivered,
        })
    }

    /// How many messages the delivery thread found no presence for. See the
    /// module doc: the pin's grid and offline arms are what those messages
    /// would have reached.
    pub fn undelivered(&self) -> u64 {
        self.undelivered.load(Ordering::Acquire)
    }

    /// The delivery thread is running.
    pub fn is_open(&self) -> bool {
        self.worker.is_some()
    }

    /// Wake the delivery thread and join it. Messages still queued are not
    /// delivered. Closing twice does nothing, and [`Drop`] calls this.
    ///
    /// The door stays on the frame. The thread's receiver dies with it, so a
    /// later `llInstantMessage` finds the sink disconnected, drops the message
    /// and answers `Ok`: the scene's handler is not stopped over a shutdown
    /// already under way, and the frame itself is dropped with the region that
    /// owns both.
    pub fn close(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        self.stop.store(true, Ordering::Release);
        // A full queue means the thread is busy and sees the flag after its
        // current message; an empty one needs the wake.
        let _ = self.tx.try_send(Queued::Stop);
        if worker.join().is_err() {
            tracing::error!("ferroan-region: instant message: the delivery thread panicked");
        }
    }
}

impl Drop for ScriptInstantMessage {
    fn drop(&mut self) {
        self.close();
    }
}

/// The delivery thread: every queued message in order, until the route closes.
///
/// The frame is held weakly, so the thread never keeps the region alive, and a
/// frame that is gone ends the thread on its first message.
fn deliver(
    rx: Receiver<Queued>,
    frame: &Weak<TerrainFrame>,
    stop: &AtomicBool,
    undelivered: &AtomicU64,
    grid: &Option<Arc<GridSendRoute>>,
) {
    while let Ok(queued) = rx.recv() {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Queued::Message(message) = queued else {
            return;
        };
        let Some(frame) = frame.upgrade() else {
            return;
        };
        deliver_one(&frame, &message, undelivered, grid);
    }
}

/// The pin's first arm: the presence gate at `MessageTransferModule.cs`
/// 152-160, then `SendInstantMessage` at 168.
///
/// A recipient with no presence here is the module's second arm's input (183),
/// so the message is handed to Q944's grid route and counted. The count is
/// raised either way and the log is at debug, because in a grid with regions
/// this one does not serve that is the common case and not a fault; what the
/// route then makes of the message is its own, and a region with no route
/// installed leaves it counted and dropped, as Q847 shipped.
fn deliver_one(
    frame: &TerrainFrame,
    message: &OutboundMessage,
    undelivered: &AtomicU64,
    grid: &Option<Arc<GridSendRoute>>,
) {
    let seat = frame
        .seated(message.to_agent_id)
        .and_then(|pending| pending.blocking_wait());
    let seat = match seat {
        Ok(seat) => seat,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: instant message: the recipient's seat could not be read: {error}"
            );
            return;
        }
    };
    if seat.is_none() {
        // 183: the message is not this region's to deliver. Q847's door counted
        // it and dropped it; Q944 hands it to the grid route, which does the
        // presence lookup, the region lookup and the post on its own worker, so
        // neither the frame nor the calling script waits on the network. A
        // region with no route keeps Q847's answer.
        undelivered.fetch_add(1, Ordering::AcqRel);
        match grid {
            Some(route) => {
                if let Err(error) = route.send(message) {
                    tracing::warn!(
                        "ferroan-region: instant message: the message for {} did not reach the \
                         grid send: {error}",
                        message.to_agent_id
                    );
                }
            }
            None => tracing::debug!(
                "ferroan-region: instant message: {} holds no presence here and the region has \
                 no grid send route; the message is dropped",
                message.to_agent_id
            ),
        }
        return;
    }
    let packet = viewer_message(message);
    // No guard, so no permit: this door posts one packet per viewer message, and
    // Q754's bound is for the group chat fan-out's amplification and not for it.
    // The `None` is where the fan-out puts the place its delivery holds.
    if let Err(error) = frame.send_instant_message(message.to_agent_id, Box::new(packet), None) {
        tracing::warn!(
            "ferroan-region: instant message: the packet for {} did not post: {error}",
            message.to_agent_id
        );
    }
}

#[cfg(test)]
mod tests {
    // Unit tests: the sink's own two answers, which the running region cannot
    // reach — a queue fills only under a burst the frame's own loop would have
    // drained, and a closed route only after the shutdown the region does not
    // run in a test. `the_running_region_delivers_a_scripts_message` in
    // `tests/instant_message_door.rs` is the proof the row asks for.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{DoorSink, INSTANT_MESSAGE_QUEUE, Queued};
    use ferroan_diag::SCRIPT_INSTANT_MESSAGE_QUEUE;
    use ferroan_scene::instant_message::{DoorError, InstantMessageDoor, OutboundMessage};
    use std::sync::mpsc::sync_channel;
    use uuid::Uuid;

    fn message() -> OutboundMessage {
        OutboundMessage {
            from_agent_id: Uuid::from_u128(0x1111),
            from_agent_name: "Rita Object".to_owned(),
            to_agent_id: Uuid::from_u128(0x2222),
            dialog: 19,
            from_group: false,
            message: "hello".to_owned(),
            im_session_id: Uuid::from_u128(0x3333),
            offline: 1,
            position: [96.0, 96.0, 20.0],
            binary_bucket: b"Region/96/96/20".to_vec(),
            parent_estate_id: 1,
            region_id: Uuid::from_u128(0x4444),
            timestamp: 1_767_000_000,
        }
    }

    /// One bound's drop counter, the way the give drive's refusal counters are
    /// read: the counter is process-global and the tests share it, so what is
    /// asserted is the step and not the total.
    fn drops() -> u64 {
        let prefix = format!(
            "ferroan_limit_hits_total{{limit=\"{SCRIPT_INSTANT_MESSAGE_QUEUE}\",action=\"drop\"}} "
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// [`DoorSink::send`] on a full queue: the message is dropped, the bound is
    /// reported, and the scene's handler is not stopped over it. The pin's
    /// module bounds nothing and its `llInstantMessage` callback is empty
    /// (`LSLSystemAPI.cs` 1710), so the script learns nothing either way.
    #[test]
    fn a_full_queue_drops_the_message_and_reports_the_bound() {
        // `_rx` holds the receiving end open for the length of the test; the
        // queue is filled through the sink's own `try_send`, the path the
        // frame's handler takes, so nothing here can block.
        let (tx, _rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        let sink = DoorSink { tx };
        for _ in 0..INSTANT_MESSAGE_QUEUE {
            assert!(sink.send(&message()).is_ok());
        }
        let before = drops();
        assert_eq!(
            sink.send(&message()),
            Ok(()),
            "the refusal is reported and not returned as a bound error"
        );
        assert_eq!(
            drops(),
            before + 1,
            "the drop reports `script.instant-message-queue`"
        );
    }

    /// [`DoorSink::send`] on a closed route, which is what a scene call finds
    /// after [`ScriptInstantMessage::close`] has joined the delivery thread:
    /// the message is dropped and the handler answers `Ok`, as the frame is not
    /// stopped over a shutdown already under way.
    #[test]
    fn a_closed_route_drops_the_message() {
        let (tx, rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        drop(rx);
        let sink = DoorSink { tx };
        assert_eq!(sink.send(&message()), Ok::<(), DoorError>(()));
    }
}
