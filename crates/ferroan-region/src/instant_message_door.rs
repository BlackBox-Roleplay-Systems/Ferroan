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
//! 2. **The hypergrid send** (183, `SendGridInstantMessageViaXMLRPC` 455):
//!    **not installed.** It needs the pin's `PresenceService.GetAgents` and
//!    `GridService.GetRegionByUUID` (489-602), and a Ferroan region has
//!    neither. The region's own decision core, [`crate::instant_message`],
//!    takes the presence pages and the region lookup as caller-supplied state
//!    and answers its [`SendReport`](crate::instant_message::SendReport) from
//!    them; that core's one production caller is the hypergrid arrival's
//!    forward, held off by its `FORWARD_DELIVERS`. A message whose recipient is
//!    not here is therefore counted on [`ScriptInstantMessage::undelivered`]
//!    and dropped, and the arm is the rest of this row.
//! 3. **The offline store** — `OfflineIMRegionModule.UndeliveredMessage` in
//!    `Addons/OpenSim.Addons.OfflineIM`, which the transfer module raises through
//!    `HandleUndeliverableMessage` (186-205) — **installed by Q869**
//!    ([`crate::offline_message`]), through `install`'s `offline` argument. The
//!    pin reaches it only from arm 2's failure, at 598-601 where the presence
//!    lookup answered no user region; a Ferroan region has no grid knowledge
//!    either, so arm 1's "no presence here" is the same question. The core
//!    module `OfflineMessageModule.cs`, which the same `[Messaging]` key selects
//!    under its own name and which stores through a JSON `POST /SaveMessage/`
//!    instead, is **not installed** and stays open with the login retrieval.
//!    `ferroan_services`' `OfflineImHttp` is the Robust side of the store; the
//!    region's `OfflineImClient` ([`crate::hg_arrival`]) reads the stored set and
//!    now carries the save client beside it.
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
use uuid::Uuid;

use crate::offline_message::{DIALOG_MESSAGE_FROM_AGENT, OfflineMessages, Store};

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
    /// Messages the delivery thread found no presence for, counted before either
    /// of the pin's other two arms is asked. The pin sends those to the grid
    /// (arm 2) and, failing that, to the offline store (arm 3); Q869 installs the
    /// third, so from Q869 on this is the count of messages arm 1 did not deliver
    /// and not of messages that went no further — what the store took and what it
    /// refused are in the log beside it. Arm 2 stays open.
    undelivered: Arc<AtomicU64>,
}

impl ScriptInstantMessage {
    /// Spawn the delivery thread and install the door on the frame.
    ///
    /// `offline` is the pin's third arm (Q869): `None` is a region that opened no
    /// store, and [`OfflineMessages::from_config`] names the four ways that
    /// happens, two of them where Ferroan and the pin part company — so a message
    /// no presence holds is then counted and dropped as Q847 shipped it.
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
        offline: Option<OfflineMessages>,
    ) -> Result<Self, InstallError> {
        let (tx, rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let undelivered = Arc::new(AtomicU64::new(0));
        let weak = Arc::downgrade(frame);
        let flag = Arc::clone(&stop);
        let count = Arc::clone(&undelivered);
        let worker = std::thread::Builder::new()
            .name("ferroan-instant-message".to_owned())
            .spawn(move || deliver(rx, &weak, &flag, &count, offline))?;
        // A refusal on the install drops `tx` on the way out and ends the
        // thread, which is blocked on a queue nobody else can feed.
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
    offline: Option<OfflineMessages>,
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
        deliver_one(&frame, &message, undelivered, offline.as_ref());
    }
}

/// The pin's first arm: the presence gate at `MessageTransferModule.cs`
/// 152-160, then `SendInstantMessage` at 168.
///
/// A recipient with no presence here is the module's second and third arms'
/// input. Arm 2 is not installed, so the message is counted and handed to
/// [`store_undelivered`] rather than answered as delivered. The log is at debug
/// because in a grid with regions this one does not serve that is the common case
/// and not a fault; the count is what a readout reads.
fn deliver_one(
    frame: &TerrainFrame,
    message: &OutboundMessage,
    undelivered: &AtomicU64,
    offline: Option<&OfflineMessages>,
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
        undelivered.fetch_add(1, Ordering::AcqRel);
        store_undelivered(frame, message, offline);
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

/// The pin's `FindClient` (`OfflineIMRegionModule.cs` 158-167), over the seat
/// rows either side of the port holds for it: whether any row holds the sender
/// and is **not** a child agent, which is the question the pin answers by walking
/// `m_SceneList` for `presence != null && !presence.IsChildAgent` and returning
/// that presence's `ControllingClient`, or null at 166.
///
/// `IsChildAgent` (`ScenePresence.cs` 1001) is the pin's one flag and
/// `Seat::child` carries it; `IsDeleted` is read by neither side and is not
/// read here. A frame holds one presence per agent, so its single row is the
/// whole walk, and [`TerrainFrame::seated`] answers `Some` for a child exactly as
/// it does for a root — `Request::Seat`
/// (`crates/ferroan-scene/src/frame.rs` 16313-16321) builds the seat from
/// `Body::child_agent` — so the flag is the test and not the `Some`.
///
/// The rows are passed rather than a seat because two callers ask this and they
/// hold different shapes: the delivery thread has one `Seat`, and
/// `tests/instant_message_fixtures.rs` has the recording's own per-case scene
/// list. Both read this function and neither restates it, so the rule the pin
/// walks cannot drift between the port and the fixture that checks it.
pub fn finds_a_client(seats: impl IntoIterator<Item = (Uuid, bool)>, sender: Uuid) -> bool {
    seats
        .into_iter()
        .any(|(agent, child)| agent == sender && !child)
}

/// The pin's third arm (Q869): `HandleUndeliverableMessage`
/// (`MessageTransferModule.cs` 186-205) raising `OnUndeliveredMessage`, which
/// `OfflineIMRegionModule.RegionLoaded` 109 subscribed to
/// `UndeliveredMessage` 206-241.
///
/// The pin reaches this only from its grid branch, at 598-601 where the presence
/// lookup answered no user region; a Ferroan region has no grid knowledge either,
/// so "no presence here" is the same question and the same arm.
///
/// One of the pin's answers is not carried. `HandleUndeliverableMessage` 196-199
/// takes its callback answer from the dialog — `result(true)` for
/// `MessageFromAgent` 0 and `result(false)` for every other one — and that
/// callback belongs to the outbound send, whose `MessageResultNotification` is
/// Q868's open arm; the door's sink has already answered `Ok` by the time the
/// delivery thread runs.
///
/// 229's `FindClient` is carried, by [`finds_a_client`], and the trap in carrying
/// it is worth naming where it was: [`TerrainFrame::seated`] answers `Some` for a
/// child exactly as it does for a root, so the `Some` is not the pin's test, and
/// a sender who is a child here took the notice until the flag was read.
fn store_undelivered(
    frame: &TerrainFrame,
    message: &OutboundMessage,
    offline: Option<&OfflineMessages>,
) {
    let Some(offline) = offline else {
        tracing::debug!(
            "ferroan-region: instant message: {} holds no presence here; the grid arm is not \
             installed and offline messages are not selected",
            message.to_agent_id
        );
        return;
    };
    // 208-225: the two gates answer before any socket is opened, so a dialog the
    // module does not hold costs nothing and sends no notice whatever the store
    // would have done.
    let store = offline.store(message);
    let answer = match store {
        Store::Skipped => {
            tracing::debug!(
                "ferroan-region: offline message: dialog {} is not stored",
                message.dialog
            );
            return;
        }
        Store::Answered { success, reason } => {
            // 225 answered, and the pin logs nothing here: its `StoreMessage`
            // records the reply in the `RESULT` it hands back and its caller
            // reads that. This is the region's own readout of the two outcomes
            // the counter cannot tell apart, and `reason` is the bounded one
            // `http.response-bytes` already let through.
            if success {
                tracing::debug!(
                    "ferroan-region: offline message: {} holds no presence here and the store \
                     took the message",
                    message.to_agent_id
                );
            } else {
                tracing::debug!(
                    "ferroan-region: offline message: {} holds no presence here and the store \
                     refused it: {reason}",
                    message.to_agent_id
                );
            }
            (success, reason)
        }
        // `WebUtil.cs` 1288-1292 rethrows and `DoSendIMviaXMLRPC`'s catch takes
        // it, so the pin stores nothing, logs at 477 and sends no notice: the
        // throw leaves `UndeliveredMessage` before 227 can run. `store` has
        // reported the call at error level with its destination, and this return
        // is what keeps the sender's notice suppressed.
        Store::Failed => return,
    };
    // 227: the notice is the sender's alone, and only for a dialog from an agent.
    if message.dialog != DIALOG_MESSAGE_FROM_AGENT {
        return;
    }
    // 229-231: `FindClient` on the sender, and a null answer returns without
    // sending. The store has already run, so the message is kept either way.
    let sender = frame
        .seated(message.from_agent_id)
        .and_then(|pending| pending.blocking_wait());
    let seat = match sender {
        Ok(seat) => seat,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: offline message: the sender's seat could not be read: {error}"
            );
            return;
        }
    };
    // 158-167 answers a client for a non-child presence and for nothing else, so
    // a child and an absent sender are one refusal here: the pin returns at
    // 230-231 on a null either way and says nothing, and the log names the two
    // together because the region's readout cannot tell them apart any better
    // than the pin does. `seated` was keyed on the sender, so the row it answers
    // is that id's and the walk over `m_SceneList` is over the one row.
    if !finds_a_client(
        seat.into_iter()
            .map(|found| (message.from_agent_id, found.child)),
        message.from_agent_id,
    ) {
        tracing::debug!(
            "ferroan-region: offline message: {} holds no non-child presence here, so the \
             sender is not told",
            message.from_agent_id
        );
        return;
    }
    let notice = offline.notice(message, answer.0, &answer.1);
    let packet = viewer_message(&notice);
    if let Err(error) = frame.send_instant_message(message.from_agent_id, Box::new(packet), None) {
        tracing::warn!(
            "ferroan-region: offline message: the notice for {} did not post: {error}",
            message.from_agent_id
        );
    }
}

#[cfg(test)]
mod tests {
    // Unit tests: the sink's own two answers, which the running region cannot
    // reach — a queue fills only under a burst the frame's own loop would have
    // drained, and a closed route only after the shutdown the region does not
    // run in a test — and [`finds_a_client`]'s three answers, whose child and
    // absent rows the running region cannot seat at all, for the reason
    // `tests/offline_message.rs` gives under "What this test cannot witness".
    // `the_running_region_delivers_a_scripts_message` in
    // `tests/instant_message_door.rs` is the proof the row asks for.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{DoorSink, INSTANT_MESSAGE_QUEUE, Queued, finds_a_client};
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

    /// [`finds_a_client`] over the three answers 158-167 gives, and over the two
    /// the walk's order and its id test add.
    ///
    /// The child row is the one this port used to read as a client, because
    /// `TerrainFrame::seated` answers `Some` for a child carrying `Seat::child`
    /// and the `Some` was taken for the whole of the pin's test.
    /// The row cannot be seated in a running region — the region's one
    /// dialog-0 producer is the bot door, and an NPC it created holds no viewer
    /// feed for a notice to be read off, which `tests/offline_message.rs` records
    /// under "What this test cannot witness" — so this is where the rule is
    /// witnessed, and the fixture test reads the same function rather than
    /// restating it.
    #[test]
    fn the_notice_reaches_a_sender_holding_a_root_and_no_one_else() {
        let sender = Uuid::from_u128(0x869_1001);
        let other = Uuid::from_u128(0x869_1002);
        // 160-163: a presence holding the sender's id and not a child's.
        assert!(
            finds_a_client([(sender, false)], sender),
            "a root presence answers the pin's client"
        );
        // `IsChildAgent` is the flag and the `Some` is not: `Request::Seat`
        // builds a child's seat the same way a root's.
        assert!(
            !finds_a_client([(sender, true)], sender),
            "a child presence is no client, and the notice is withheld"
        );
        // 166: no presence at all answers null.
        assert!(
            !finds_a_client(std::iter::empty(), sender),
            "an absent sender is no client"
        );
        // 160: a presence holding another agent's id is not the sender's.
        assert!(
            !finds_a_client([(other, false)], sender),
            "another agent's root is not the sender's client"
        );
        // The walk is over `m_SceneList` and takes the first match, so a root in
        // a later row still answers: one frame holds one row and the fixture's
        // recording holds one per seated agent.
        assert!(
            finds_a_client([(other, true), (sender, false)], sender),
            "the walk answers a root behind a child"
        );
    }
}
