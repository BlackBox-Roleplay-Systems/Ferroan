// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupNoticeSender.cs
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//   Source/OpenSim.Region.Framework/Interfaces/IMessageTransferModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// All three carry the notice above, and the Tranquillity repository LICENSE
// supplies the same BSD terms for code that carries none. The third is named
// for the `ToRootOnly = false` default at 49 that `GroupNoticeSender.cs` 90
// relies on by passing two arguments. Ferroan changes: Copyright (c) 2026
// Ferroan contributors, SPDX-License-Identifier: MIT

//! The away queue (Q768, row P5.28b): the group notice messages of the members
//! who are not roots in this process, and the wave that carries them.
//!
//! # What the pin does
//!
//! `GroupsModule.OnInstantMessage` declares the away list at 514 and walks the
//! member list 515 reads. 518's two tests skip a member, 522 builds one
//! `CreateGroupNoticeIM` per member who passes and 523 addresses it, 524 asks
//! `GetActiveRootClient` (1466-1477) for an active root in this process, 526
//! sends to the client it answers, and 527-528 collects the message for the list
//! when it does not. 530-531 then hands the whole list to `m_noticeSender` when
//! the list holds anything, and `GroupNoticeSender` is that sender: a channel
//! built unbounded (53-54), `InFlight` workers started at construction (69), and
//! `Send` writing every message and returning at once (72-77).
//!
//! A worker reads the transfer module out of its factory per message (83), drops
//! the message when the module is null (84-85), builds a completion source (87)
//! and calls `SendInstantMessage` with it (90) — the four lines the row cites —
//! and then waits up to `DefaultWait`, thirty seconds (98), for the notification,
//! taking the next message whether or not it came. A throw out of 90 is logged
//! and the message is not retried (92-96).
//!
//! The reason is the class's own doc comment at 36-42, and it is the whole
//! argument for the module existing: the transfer module works through **one
//! queue shared by every instant message the region sends**, and each notice
//! message costs a presence lookup and, for an offline member, an offline message
//! stored. A notice to a large group put one job per member in that queue at
//! once, so every other message waited behind all of them. Here at most
//! `InFlight` notice messages are with the transfer module at a time and the rest
//! wait here, and other messages are never behind more than those few.
//!
//! # What Ferroan does
//!
//! The same list, the same guard and the same wave, over Q944's route.
//! `GroupNoticeSend`'s fan-out collects the messages of the members who hold no
//! root here — `crates/ferroan-region/src/group_notice_send.rs`, at the arm where
//! Q942 left a `tracing::debug!` and a `continue` — and hands the list to
//! [`GroupNoticeAway::send`] once, behind 530's own `away.Count > 0`. One task
//! holds the queue and a `JoinSet` holds the wave, the shape the route's worker
//! uses and not four readers of one channel: a tokio [`mpsc::Receiver`] is not
//! clonable, and one reader makes the order the queue answers exact where the
//! pin's `SingleReader = false` leaves it to the four.
//!
//! # The downstream
//!
//! The pin's `IMessageTransferModule` is P4.30 (Q331), and this row's is Q944's
//! [`GridSendRoute`] — the region's one outbound grid send, the bounded queue and
//! the long-lived worker that Q847's delivery thread and the give's off-region
//! door both feed. Q331's `MessageTransfer` is that route's decision core and not
//! its transport: the core walks caller-supplied snapshots of the regions and the
//! scenes, and a running region *is* the presence service, which is why the route
//! makes its own lookups instead. So a message leaves here through
//! [`GridSendRoute::send_waiting`] and through nothing else.
//!
//! `send_waiting` is the route's queue with a wait in front of it and not
//! [`GridSendRoute::send`]'s refusal, and the difference is the reason this module
//! exists. `send` is a `try_send`: a message that finds the route's
//! [`GRID_SEND_QUEUE`] places taken is refused under `im.grid-send-queue` and
//! dropped. A notice to a large group is exactly the case that fills them — a
//! thousand members away would refuse 960 of their own messages and put the
//! region's whole outbound depth behind them, which is 36-42's failure with the
//! numbers swapped. A worker here waits for a place instead, and the route's own
//! worker drains that queue under a ten-second deadline per post, so a place
//! always arrives and the wait always ends.
//!
//! `InFlight`'s four come across unchanged as [`GROUP_NOTICE_AWAY_WORKERS`], and
//! in the pin the downstream queue is unbounded, so `SendInstantMessage` neither
//! refuses nor waits and the four bound the messages *unacknowledged*: a worker
//! holds one from the hand-over until its notification arrives, thirty seconds at
//! the most, and four workers therefore put four jobs into the engine per
//! notification cycle. Ferroan's hand-over is a place in a bounded queue, so the
//! bound that bites here is the route's own depth and the wait in front of it,
//! and the four are the wave carried across — but they bound the messages
//! *outstanding* here too, which is the figure the pin means by them and the one
//! Q768's review, its first point, found missing: with the slot freed at the
//! queue's end a wave of 80 notices walked 67 of them into the route's 64 places,
//! three active and 64 queued, and an unrelated IM behind them was refused.
//!
//! # The recipient this region already holds
//!
//! 90's `SendInstantMessage` is the transfer module's and not the grid's, and the
//! module walks its scenes for the recipient first: a root at
//! `MessageTransferModule.cs` 163-172 and then, at the `ToRootOnly = false`
//! default that `IMessageTransferModule.cs` 49 gives the two-argument call, a
//! child at 174-180 — `HGMessageTransferModule.cs` 159 the same — with
//! `SendGridInstantMessageViaXMLRPC` at 183 reached only when neither found
//! anybody. 524 asked the root question to put the member on the list, so what the
//! hand-over asks again is the walk's first test over the window between the
//! fan-out and the hand-over: a member who arrived in it, as a child or as a root,
//! is delivered here and the grid is not tried for them (Q768's review, its
//! second point). [`ActiveRoots::is_local`] is that test and [`GroupNoticeDelivery`]
//! is how it reaches this module. The pin decided by presence and not by success
//! and its send returns void, so a refusal here is 526's own refusal for the same
//! two reasons and is not retried over the wire.
//!
//! # The wait behind the hand-over
//!
//! 87's completion source and 98's wait on it, against 51's `DefaultWait`, thirty
//! seconds at [`GROUP_NOTICE_AWAY_WAIT`]. The pin needs both because its
//! downstream queue is unbounded and a notification may never come: the worker
//! hands the message over and then gives up on waiting for the answer, which is
//! what keeps one slow member from holding the wave.
//!
//! Ferroan's downstream is bounded at [`GRID_SEND_QUEUE`], so the wait sits on
//! both sides of the hand-over: in front of it, in [`GridSendRoute::send_waiting`],
//! which waits for a place instead of answering a refusal, and behind it, on the
//! [`Completion`] that answers when the route has posted the message or the route
//! has ended with it still in the queue. The first is the reason this module
//! exists; the second is the reason the four are a bound and not a formality, and
//! a message that never answers costs its slot for [`GROUP_NOTICE_AWAY_WAIT`] and
//! no more.
//!
//! The answer is a [`Completion`] and not an [`OffRegionResult`] because
//! `OffRegionResult`'s constructor is crate-private in `ferroan-scene` and is made
//! only by the frame's give hand-off: minting one here would be a change to
//! `ferroan-scene`'s public face for a figure the row does not cite — 527-531 and
//! 83-90 — and the fixture records the pin's own value, which is the limit
//! `crates/ferroan-region/tests/grid_send.rs` records. The route's own `done`
//! sender is the same wait over a type the route already owns, and the job sends
//! it when it leaves the route whatever the send answered and its drop sends it
//! when the route never gets there, so a route that ends with the message still
//! in it ends the wait the way the pin's deadline does.
//!
//! # What is not here
//!
//! The factory. 55's `Func<IMessageTransferModule>` is read per message because
//! the pin's transfer module is installed on the scene after the sender is built
//! at `Initialise` 90, and 84-85's null test is that window. Ferroan builds the
//! route in `startup.rs` before the dispatch does, so the handle is in hand at
//! construction. The window survives as `route: Option<…>` and 84-85's arm still
//! drops the message, which is the arm a region whose `[Messaging]` section names
//! no message transfer module takes — the same region that builds no route at all.
//!
//! # The bounds
//!
//! [`GROUP_NOTICE_AWAY_QUEUE`], 1,024 messages, reported under
//! `region.group-notice-away-queue`. The pin's channel is `CreateUnbounded` and
//! bounds nothing; the figure is the one `region.group-notice-fanout` cuts 515's
//! member list at, so that one notice's away list always fits and the bound is
//! reached only by a second notice whose messages are still waiting when the next
//! arrives. A message that finds the queue full is refused with the readout and a
//! warning naming the recipient, and the walk goes on: 530-531's guard is the
//! pin's and the refusal is Ferroan's.
//!
//! [`GROUP_NOTICE_AWAY_WORKERS`], four, is the pin's own `DefaultInFlight` (48)
//! and carries no id, as [`GRID_SEND_WORKERS`] carries none for the route's three.
//! [`GROUP_NOTICE_AWAY_WAIT`] carries none either: it is the pin's `DefaultWait`
//! and it bounds no size that comes from outside, only how long one message may
//! hold its slot of the wave.
//!
//! [`ActiveRoots::is_local`]: crate::group_notice_delivery::ActiveRoots::is_local
//! [`Completion`]: crate::grid_send::Completion
//! [`GRID_SEND_QUEUE`]: crate::grid_send::GRID_SEND_QUEUE
//! [`GRID_SEND_WORKERS`]: crate::grid_send::GRID_SEND_WORKERS
//! [`GroupNoticeDelivery`]: crate::group_notice_delivery::GroupNoticeDelivery
//! [`OffRegionResult`]: ferroan_scene::instant_message::OffRegionResult

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use ferroan_diag::{Kind, refuse};
use ferroan_scene::instant_message::OutboundMessage;
use tokio::sync::mpsc;

use crate::grid_send::{GridSendError, GridSendRoute};
use crate::group_notice_delivery::GroupNoticeDelivery;

/// Messages the away queue may hold (Q768). Ferroan's bound: the pin's channel is
/// `Channel.CreateUnbounded<GridInstantMessage>` (`GroupNoticeSender.cs` 53-54,
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and bounds no depth on it.
///
/// The figure is `region.group-notice-fanout`'s — 1,024, the cut that row puts
/// before the fan-out's walk of 515's member list — and for one reason: one
/// notice's away list is at most the cut, so a single notice always fits and the
/// bound is reached only by a second notice whose messages are still waiting when
/// the next arrives. It is a constant of its own and not a shared one because the
/// two bounds sit in different halves of this port — the fan-out is
/// `group_notice_send.rs` in the binary and the queue is here in the library, and
/// a library module cannot reach a constant in its parent — and the reason they
/// agree is stated in both files and in
/// `docs/limits/region.group-notice-away-queue.md`.
///
/// `docs/limits/region.group-notice-away-queue.md` holds this row.
pub const GROUP_NOTICE_AWAY_QUEUE: usize = 1024;

/// The wave: at most this many notice messages leaving the queue at once, the
/// pin's own `DefaultInFlight` (`GroupNoticeSender.cs` 48, `InFlight =
/// Math.Max(1, inFlight)` at 67 and the `Enumerable.Range(0, InFlight).Select(_
/// => Task.Run(Work))` at 69). Ferroan's figure, carrying no limit id, as
/// [`GRID_SEND_WORKERS`] carries none for the route's three.
const GROUP_NOTICE_AWAY_WORKERS: usize = 4;

/// The wait behind a hand-over: 51's `DefaultWait`, thirty seconds, and 98's
/// `Task.Delay(m_wait)` that ends it. The longest one message holds its slot of
/// the wave. Ferroan's figure carrying the pin's value and no limit id, as
/// [`GRID_SEND_WORKERS`] and [`GROUP_NOTICE_AWAY_WORKERS`] carry none: it bounds
/// no size that comes from outside, only how long a slot stays taken.
const GROUP_NOTICE_AWAY_WAIT: Duration = Duration::from_secs(30);

/// The route name [`ferroan_diag::REGION_GROUP_NOTICE_AWAY_QUEUE`] reports under,
/// beside `group_notice_send`'s `ROUTE_FANOUT` and `ROUTE_POSTS`.
const ROUTE_AWAY: &str = "group-notice-away-queue";

/// The away queue (Q768): 514's list, 530-531's guard and `GroupNoticeSender`'s
/// workers, over Q944's route.
///
/// One per region, built by `circuit_dispatch.rs` beside the create path that
/// fills it and held by `GroupNoticeSend`. Its worker ends when the last handle
/// goes, the queue having drained first, so a stopped region's queued notices are
/// handed to a route that is closing and answered `WorkerGone` rather than run
/// against a region that is leaving; [`Self::close`] is the pin's `Dispose` (104)
/// and the door a test opens to end the wave without dropping the handle.
pub struct GroupNoticeAway {
    /// The queue's sending end, behind a lock so that [`Self::close`] can drop it
    /// while `GroupNoticeSend`'s clones keep the queue alive. The same shape and
    /// the same reason as [`GridSendRoute`]'s.
    tx: Mutex<Option<mpsc::Sender<OutboundMessage>>>,
    /// 83's `m_transfer()`, read once here and not per message: the route is built
    /// in `startup.rs` before the dispatch, so the factory's window is closed.
    /// `None` is 84-85's null transfer module, which drops the message.
    route: Option<Arc<GridSendRoute>>,
    /// 140-181's walk over the scenes the transfer module holds, which is the
    /// lookup 90's `SendInstantMessage` makes before it reaches the grid. `None`
    /// is a queue built with nothing to ask — the shape a test takes, and a region
    /// with no frame — and then the hand-over goes to the route whether or not this
    /// region holds the recipient.
    local: Option<GroupNoticeDelivery>,
    /// Messages the queue holds, 62's `Waiting`. Raised by [`Self::send`] ahead of
    /// the publish and lowered by the worker that takes the message, which is the
    /// count the pin's channel keeps for itself and the reason this is a counter
    /// and not a read of the channel: a tokio [`mpsc::Receiver`] shows its length
    /// only to the end that holds it. The order is the whole of its correctness
    /// and [`Self::send`] says why: the worker is a task of its own and is free to
    /// take the message in the gap between the publish and the add.
    pending: Arc<AtomicU64>,
    /// Messages the workers handed on: to the route, or to a recipient this region
    /// holds. The pin counts none — 90's `SendInstantMessage` returns void and
    /// nothing here answers it — and this is the readout a running region can be
    /// watched by.
    handed: Arc<AtomicU64>,
    /// Messages that went nowhere: 84-85's null transfer module, `WorkerGone` from
    /// a route that had closed, a local delivery the frame refused, and the
    /// messages still in the queue when the receiver went. The pin's count of none
    /// of them exists and this is the readout beside the depth.
    dropped: Arc<AtomicU64>,
    /// Set by the first hand-over that finds the route closed, so that the wave
    /// stops taking messages and the queue is not walked to its end one warning at
    /// a time. The route's own life ending is one event and not a thousand, which
    /// is the reason `enqueue` answers `WorkerGone` with no readout at all.
    ended: Arc<AtomicBool>,
    /// 51's `DefaultWait`: how long one message may hold its slot of the wave once
    /// the route has it. [`Self::with_wait`] is the pin's own third constructor
    /// argument and the door a test opens to see that deadline arrive inside a run.
    wait: Duration,
}

impl GroupNoticeAway {
    /// Build the queue and start the wave.
    ///
    /// `local` is 140-181's walk, the lookup 90's send makes before it reaches the
    /// grid, and `None` is a queue built with nothing to ask.
    ///
    /// This spawns the long-lived task and needs a tokio runtime to spawn it on:
    /// `circuit_dispatch.rs` builds the queue inside the dispatch and a test calls
    /// it inside `#[tokio::test]`, the same requirement [`GridSendRoute::build`]
    /// carries and for the same reason. The task ends when the queue closes and
    /// drains, and the last handle going is that end: the sending end lives inside
    /// this struct, so every clone of the handle that holds it keeps the queue
    /// open and the worker parked on it.
    pub fn new(route: Option<Arc<GridSendRoute>>, local: Option<GroupNoticeDelivery>) -> Arc<Self> {
        Self::with_wait(route, local, GROUP_NOTICE_AWAY_WAIT)
    }

    /// [`Self::new`] at a wait of the caller's choosing, which is the pin's own
    /// third constructor argument: `GroupNoticeSender.cs` 64's
    /// `TimeSpan? wait = null`, defaulting to 51's `DefaultWait`.
    ///
    /// The door a test opens to see 98's deadline arrive inside a run. At the
    /// production thirty seconds a slot held by a transfer that never answers is
    /// indistinguishable from one that has not been tried yet.
    pub fn with_wait(
        route: Option<Arc<GridSendRoute>>,
        local: Option<GroupNoticeDelivery>,
        wait: Duration,
    ) -> Arc<Self> {
        let (tx, rx) = mpsc::channel(GROUP_NOTICE_AWAY_QUEUE);
        let away = Arc::new(Self {
            tx: Mutex::new(Some(tx)),
            route: route.clone(),
            local: local.clone(),
            pending: Arc::new(AtomicU64::new(0)),
            handed: Arc::new(AtomicU64::new(0)),
            dropped: Arc::new(AtomicU64::new(0)),
            ended: Arc::new(AtomicBool::new(false)),
            wait,
        });
        // One task holds the queue and a `JoinSet` holds the wave, so the queue
        // has one reader and the messages leave it in the order they were put.
        tokio::spawn(away_worker(
            rx,
            Wave {
                route: away.route.clone(),
                local: away.local.clone(),
                wait: away.wait,
                handed: Arc::clone(&away.handed),
                dropped: Arc::clone(&away.dropped),
                ended: Arc::clone(&away.ended),
            },
            Arc::clone(&away.pending),
        ));
        away
    }

    /// 73-77's `Send`: queue the messages and return at once.
    ///
    /// The pin writes each one with `TryWrite` into an unbounded channel and so
    /// never fails; a bounded one can, and a message that finds
    /// [`GROUP_NOTICE_AWAY_QUEUE`] already waiting is refused with its readout and
    /// a warning naming the recipient while the walk goes on. The list arrives
    /// whole and in one call because 530-531 hands 514's list over in one call,
    /// and because the fan-out runs on the frame's group worker and must not wait
    /// on the wave it is starting.
    pub fn send(&self, messages: impl IntoIterator<Item = OutboundMessage>) {
        let sender = self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(mpsc::Sender::clone);
        let Some(sender) = sender else {
            // Closed, not full: 84-85's shape at the queue's own end, and the
            // region is on its way out. Nothing was refused for want of room.
            return;
        };
        for message in messages {
            // Counted before the message is published and not after it, which is
            // the one ordering this figure rests on. The worker lowers it on the
            // receive, and on a multithread runtime it is free to take the message
            // in the gap between `try_send` making it visible and this add landing:
            // the receive would then subtract from a figure that does not yet hold
            // the message, and on an empty queue subtract from zero and wrap. The
            // add cannot be preempted only by the length of the gap it leaves, so
            // the reader would see the wrapped figure for as long as this thread
            // stayed out of the running. An add that precedes the publish can do
            // no worse than read one high for a message the refusal turns away,
            // and the refusal takes it straight back.
            self.pending.fetch_add(1, Ordering::AcqRel);
            match sender.try_send(message) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(message)) => {
                    self.pending.fetch_sub(1, Ordering::AcqRel);
                    let bound = u64::try_from(GROUP_NOTICE_AWAY_QUEUE).unwrap_or(u64::MAX);
                    refuse(
                        ferroan_diag::REGION_GROUP_NOTICE_AWAY_QUEUE,
                        Kind::Hard,
                        bound,
                        bound + 1,
                        ROUTE_AWAY,
                    );
                    // The message comes back out of the error to be named and then
                    // dropped, as `enqueue` names the job it refused. The body, the
                    // bucket and the session are not written, as they are nowhere
                    // in this module's log.
                    tracing::warn!(
                        "ferroan-region: the group notice away queue is full; the message for \
                         {} was refused under region.group-notice-away-queue",
                        message.to_agent_id
                    );
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    self.pending.fetch_sub(1, Ordering::AcqRel);
                    break;
                }
            }
        }
    }

    /// 62's `Waiting`: the messages still in the queue.
    ///
    /// A mirror and not a length, and it can read one high for the message a
    /// [`GroupNoticeAway::send`] has counted and not yet published. Nothing rests
    /// on the figure: [`GROUP_NOTICE_AWAY_QUEUE`] is what `try_send` enforces and
    /// what the refusal reports, and this is the readout beside them. It also
    /// comes to zero when the receiver goes, the messages still in the channel
    /// being accounted for in [`Self::dropped`] and taken out of this figure, so a
    /// depth that reads positive is a depth the wave is still working.
    pub fn waiting(&self) -> u64 {
        self.pending.load(Ordering::Acquire)
    }

    /// How many messages the workers handed on: to the route, or to a recipient
    /// this region holds.
    pub fn handed(&self) -> u64 {
        self.handed.load(Ordering::Acquire)
    }

    /// How many messages went nowhere: no route, or a route that had closed.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Acquire)
    }

    /// 104's `Dispose`: stop taking messages, those queued still going.
    ///
    /// The route needs this and the away queue does not, because the route's
    /// sending end outlives every external holder in the task that drains it and
    /// this one does not: dropping the last handle closes the queue here by
    /// itself. The method is the pin's, it is the door a test opens to end the
    /// wave without dropping the handle, and calling it costs one lock.
    pub fn close(&self) {
        *self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// The queue's one reader: at most [`GROUP_NOTICE_AWAY_WORKERS`] hand-overs in
/// flight, the rest waiting on the queue, and every one of them finished before
/// the task ends.
///
/// The shape is the route worker's in `crate::grid_send` and for the same three
/// reasons: the cap is read at both places that take a message, because the arm at
/// the bottom is the one that runs while every hand-over is out; a hand-over that
/// dies is logged and the next message is taken, because one message's failure is
/// not the queue's; and the wait at the bottom is on the queue *and* on the
/// hand-overs, so that a full wave waits on its own hand-overs instead of parking
/// on a queue that may hold nothing.
///
/// One task and not four readers of one channel is not a choice about concurrency
/// but about the type: a tokio [`mpsc::Receiver`] is not clonable, so four readers
/// would be four queues and four bounds. One reader also makes the order exact.
async fn away_worker(mut rx: mpsc::Receiver<OutboundMessage>, wave: Wave, pending: Arc<AtomicU64>) {
    let mut in_flight = tokio::task::JoinSet::new();
    loop {
        if wave.ended.load(Ordering::Acquire) {
            // The route's life ended. The hand-overs out are answered
            // `WorkerGone` too and the queue's rest goes with them, so this is the
            // same ending as the disconnected arm below.
            return drain(&mut rx, in_flight, &pending, &wave.dropped).await;
        }
        while in_flight.len() < GROUP_NOTICE_AWAY_WORKERS {
            match rx.try_recv() {
                Ok(message) => {
                    pending.fetch_sub(1, Ordering::AcqRel);
                    in_flight.spawn(wave.clone().hand_over(message));
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    return drain(&mut rx, in_flight, &pending, &wave.dropped).await;
                }
            }
        }
        if in_flight.is_empty() {
            match rx.recv().await {
                Some(message) => {
                    pending.fetch_sub(1, Ordering::AcqRel);
                    in_flight.spawn(wave.clone().hand_over(message));
                }
                None => return,
            }
            continue;
        }
        tokio::select! {
            received = rx.recv(), if in_flight.len() < GROUP_NOTICE_AWAY_WORKERS => {
                let Some(message) = received else {
                    // Nothing more will be queued, so this is the same ending as
                    // the disconnected arm above.
                    return drain(&mut rx, in_flight, &pending, &wave.dropped).await;
                };
                pending.fetch_sub(1, Ordering::AcqRel);
                in_flight.spawn(wave.clone().hand_over(message));
            }
            // One finished; the loop takes another with the place it freed, which
            // is what keeps the wave at four while the queue still holds messages.
            joined = in_flight.join_next() => {
                if let Some(Err(error)) = joined {
                    tracing::warn!("ferroan-region: a group notice away hand-over died: {error}");
                }
            }
        }
    }
}

/// What a hand-over reads and the figures it moves: the queue's downstream, the
/// walk in front of it, the wait behind it, and the three counters.
///
/// One value and not six arguments, because a hand-over is a task of its own,
/// every one of them travels together and three of the six are [`Arc`]s of
/// counters the handle reads back.
#[derive(Clone)]
struct Wave {
    /// 83's `m_transfer()`, or `None` for 84-85's null transfer module.
    route: Option<Arc<GridSendRoute>>,
    /// 140-181's walk, or `None` for a queue built with nothing to ask.
    local: Option<GroupNoticeDelivery>,
    /// 51's `DefaultWait`, the wait behind the hand-over.
    wait: Duration,
    /// [`GroupNoticeAway::handed`].
    handed: Arc<AtomicU64>,
    /// [`GroupNoticeAway::dropped`].
    dropped: Arc<AtomicU64>,
    /// [`GroupNoticeAway::ended`]'s flag.
    ended: Arc<AtomicBool>,
}

impl Wave {
    /// 83-96 for one message: the transfer module, its null test, the walk over
    /// the scenes it holds, the hand-over, and 98's wait on it.
    ///
    /// The pin's 83-96 is those five in order and this is them in the same order.
    /// 83-85's `m_transfer()` and the null test: a region whose `[Messaging]`
    /// section names no message transfer module builds no route, and its notices
    /// are collected, queued and dropped here exactly as the pin's are. Then the
    /// walk 90's `SendInstantMessage` makes through the module's own scenes, a root
    /// at 163-172 and then a child at 174-180 under the `ToRootOnly = false`
    /// default, and 183's `SendGridInstantMessageViaXMLRPC` only when the walk
    /// found nobody. Then 90's answer, which is the wait: 87's completion source
    /// has its counterpart in the route's [`Completion`], and 98 waits on it
    /// against 51's thirty seconds, so a slot is held from the hand-over to the
    /// answer and not to the queue's end (Q768's review, its first point).
    ///
    /// A throw out of 90 is the pin's 92-96, logged and not retried; in Rust it
    /// lands on [`JoinSet::join_next`], which `away_worker` logs the same way.
    async fn hand_over(self, message: OutboundMessage) {
        let Wave {
            route,
            local,
            wait,
            handed,
            dropped,
            ended,
        } = self;
        // 83-85: `m_transfer()` and the null test. A region whose `[Messaging]`
        // section names no message transfer module builds no route, and its notices
        // are collected, queued and dropped here exactly as the pin's are.
        let Some(route) = route.as_ref() else {
            dropped.fetch_add(1, Ordering::AcqRel);
            tracing::debug!(
                "ferroan-region: the group notice away queue holds no route; the message for {} \
                 was dropped, which the pin answers with the null transfer module at \
                 GroupNoticeSender.cs 84-85",
                message.to_agent_id
            );
            return;
        };
        // 163-172 and 174-180's walk, in front of 183's grid. 524 asked the root
        // question to put the member on this list, so what is asked here is the
        // walk's own first test over the window between the fan-out and the
        // hand-over: a member who arrived in it is a recipient here, as a child or
        // as a root, and the grid is not tried for them.
        if let Some(local) = local.as_ref()
            && local.is_local(message.to_agent_id).await
        {
            // 163-172 and 174-180's `SendInstantMessage` on the client the walk
            // found. The packet goes to the viewer and the grid is not tried:
            // the pin decided by presence and not by success and its send
            // returns void, so a refusal here is 526's own refusal for the same
            // two reasons and is not retried over the wire.
            match local.send(message.to_agent_id, &message) {
                Ok(()) => {
                    handed.fetch_add(1, Ordering::AcqRel);
                }
                Err(error) => {
                    dropped.fetch_add(1, Ordering::AcqRel);
                    tracing::warn!(
                        "ferroan-region: a group notice to {} could not be delivered in \
                         this region: {error:?}",
                        message.to_agent_id
                    );
                }
            }
            // The hand-over is over: 174-180's child send returns and 183's post is
            // the `else`, so neither is reached for a member this region holds.
            return;
        }
        // 183: `SendGridInstantMessageViaXMLRPC(im, result)`, over Q944's route,
        // and 90's notification is the completion the route answers with.
        let completion = match route.send_waiting(&message).await {
            Ok(completion) => {
                handed.fetch_add(1, Ordering::AcqRel);
                completion
            }
            Err(GridSendError::WorkerGone) => {
                dropped.fetch_add(1, Ordering::AcqRel);
                // Once, and not once per message left in the queue: the route's own
                // life ending is one event, and the wave stops taking messages on
                // the next turn of its loop.
                if !ended.swap(true, Ordering::AcqRel) {
                    tracing::warn!(
                        "ferroan-region: the group notice away queue's route has closed; the \
                         message for {} went with it and the queue ends",
                        message.to_agent_id
                    );
                }
                return;
            }
            // The wait ended on the route's queue being full a second time, which
            // `send_waiting` cannot answer while the route's worker is draining it.
            // The arm is here for the shape and not for a figure this module sets.
            Err(GridSendError::QueueFull) => {
                dropped.fetch_add(1, Ordering::AcqRel);
                tracing::warn!(
                    "ferroan-region: the group notice away queue found no place after the wait; \
                     the message for {} was dropped",
                    message.to_agent_id
                );
                return;
            }
        };
        // 98's wait, against 51's thirty seconds. The slot is held for all of it,
        // which is the review's first point: a slot freed at the queue's end is a
        // slot that never bounded anything, and a wave of 80 notices put 67 of them
        // into the route's 64 places while every other message the region sends
        // waited behind them.
        match tokio::time::timeout(wait, completion.answered()).await {
            Ok(true) => {}
            // The route ended with the message still in it, which the job's own
            // drop answers for. 98 has no case for it, the pin's queue being
            // unbounded and a message in it still being sent.
            Ok(false) => tracing::debug!(
                "ferroan-region: the group notice away queue's route ended with the message for \
                 {} still in it; the slot goes to the next",
                message.to_agent_id
            ),
            Err(_) => tracing::debug!(
                "ferroan-region: a group notice to {} took longer than {}s; sending the next",
                message.to_agent_id,
                wait.as_secs()
            ),
        }
    }
}

/// Finish what is in flight, take the messages still in the channel with them, and
/// end, so that no hand-over outlives the queue.
///
/// The second loop is the review's NIT, and the reason `drain` reads the queue and
/// not only the `JoinSet`: a message the wave never took disappears with the
/// receiver, and a depth still counting it is a figure for a message nobody is
/// going to send. It is accounted for in `dropped` and taken out of `pending`, so
/// the reported depth returns to zero and the message is not silently lost.
async fn drain(
    rx: &mut mpsc::Receiver<OutboundMessage>,
    mut in_flight: tokio::task::JoinSet<()>,
    pending: &AtomicU64,
    dropped: &AtomicU64,
) {
    while let Some(joined) = in_flight.join_next().await {
        if let Err(error) = joined {
            tracing::warn!("ferroan-region: a group notice away hand-over died: {error}");
        }
    }
    let mut left = 0u64;
    while rx.try_recv().is_ok() {
        left += 1;
    }
    if left > 0 {
        pending.fetch_sub(left, Ordering::AcqRel);
        dropped.fetch_add(left, Ordering::AcqRel);
        tracing::debug!(
            "ferroan-region: the group notice away queue ended with {left} messages still in \
             it; they went with the queue and are counted as dropped"
        );
    }
}

#[cfg(test)]
mod tests;
