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
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/HGMessageTransferModule.cs
//   Source/OpenSim.Services.Connectors/InstantMessage/InstantMessageServiceConnector.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// All three carry the same notice above and the repository LICENSE supplies the
// same BSD terms. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's grid send (Q944): the outbound half of the pin's instant
//! message transfer — the arm Q847's door left open at its second step and
//! Q868's inbound handler answers on the far side.
//!
//! # What the pin does
//!
//! `MessageTransferModule.cs` 140-184 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` walks its scenes and then, for a
//! recipient holding no presence here, calls `SendGridInstantMessageViaXMLRPC`
//! (183, 455-464). That hands the message to `IMXMLRPCSendWorkers`, the
//! `ObjectJobEngine` built at 87, and a worker runs
//! `SendGridInstantMessageViaXMLRPCAsync` (489-602): the remembered region of
//! the last success out of `m_UserRegionMap` (53, read at 495-500, written at
//! 567-575), or a fresh `PresenceService.GetAgents` (516-530) when there is
//! none or the remembered region is the one just tried; then
//! `GridService.GetRegionByUUID(UUID.Zero, regionID)` (553-556) for that
//! region's `ServerURI`; then `doIMSending` (610-647), which posts one
//! `grid_instant_message` XML-RPC call through an `HttpClient` carrying a 10 s
//! deadline and answers `true` only when the reply's `success` member is the
//! string `"TRUE"` (620-635). A failure recurses once with the region just
//! tried (589), and every path that cannot resolve the recipient runs
//! `HandleUndeliverableMessage` (186-205).
//!
//! This module is that, with the two lookups answered by the service clients
//! `crates/ferroan-region/src/grid.rs` already carries and the post carried by
//! a real transport.
//!
//! # Why not `crate::instant_message::MessageTransfer`
//!
//! The region's decision core is Q331's port of the same loop, and this row was
//! asked to give it real answers and a real transport. It does not drive the
//! core, and the reason is the one `instant_message_door.rs` records for Q847's
//! door: the core walks caller-supplied snapshots — `scenes`, `presence_pages`,
//! `regions`, `send_ok` — because the hypergrid arrival has no frame of its own
//! to ask and is handed the grid's answers. A running region *is* the presence
//! service the pin asks, and a snapshot would add a copy of every answer and a
//! window in which it is staler than the wire. An empty `presence_pages` would
//! also answer `Delivery::None` for every message, so feeding the core here
//! would decide nothing.
//!
//! What the core does supply this route uses is the body: `xmlrpc_fields` is
//! `ConvertGridInstantMessageToXMLRPC` (678-707), ported by Q331 and left with
//! no caller, and `request_body` below is the encoder that finally calls it.
//! The decision the route makes is the same decision the core makes, step for
//! step, and `tests/grid_send.rs` runs one case through both and compares the
//! outcome.
//!
//! # The body, and the hypergrid selection
//!
//! `HGMessageTransferModule.cs` 125-204 reaches the same wire for a local
//! recipient through `HGInstantMessageService` and
//! `InstantMessageServiceConnector.cs` 48-77, whose own
//! `ConvertGridInstantMessageToXMLRPC` (84-114) carries the same seventeen
//! members, the same `region_handle = 0`, the same method name, the same
//! ten-second client and the same `"TRUE"` test. One encoder therefore serves
//! the plain send and the hypergrid module's local send, and `request_body` is
//! the only place either is built.
//!
//! The member order is the pin's insertion order and not an ordinal one. .NET
//! randomises string hashes per process, so three separate runs of the pin's
//! own serialiser over the same eighteen keys produced three different
//! enumeration orders: the request has no stable member order at the pin, and
//! what is stable is the member set and the envelope. The tests compare those.
//!
//! Under `[Messaging] MessageTransferModule = HGMessageTransferModule` the plain
//! module is disabled (`MessageTransferModule.Initialise` 70-88, its
//! `[Messaging]` gate at 74-80) and `HGMessageTransferModule.cs` 125-204 runs
//! instead. Its one difference for this row is at 167-202. A recipient the
//! region knows to belong to **another
//! grid** is forwarded to that grid's `IMServerURI`, and when that send fails
//! `result(success)` at 201 is the whole answer — no undeliverable event, so
//! the offline store never hears of it. A recipient of the **local** grid is
//! sent here, and `if (!success && !foreigner) HandleUndeliverableMessage(im,
//! result)` at 199-200 raises the event when that send fails, which is what
//! keeps a local recipient's message out of the store only after it has been
//! tried.
//!
//! The locality is `UserManagementModule.IsLocalGridUser` (173), which is
//! `UserManagementModule.cs` 1312-1335: no scene at all answers every agent
//! local (1314-1315), so does an absent account service (1323-1324), a row
//! already tried answers from the cache (1317-1321), and a null account
//! answers false unless the cache holds a resident awaiting one (1326-1328).
//! Ferroan reads it the way the two places that already port it do —
//! `set_home_drive.rs` 185-190 and `profile_writes.rs`' `Services::endpoint`
//! — so an empty `[UserAccountService] UserAccountServerURI` is this region's
//! answer and every recipient is local, which is also what the pin answers
//! when no `IUserManagement` module is registered and its 171 guard is false.
//!
//! The foreign half — the UUI lookup at 181-195, `GetUserServerURL`, the 120 s
//! location and 300 s region caches inside `HGInstantMessageService`, and the
//! forward itself — is Q37e's and is not built here. A foreign recipient gets
//! nothing from this region: no send, no store, no event, and the `result(false)`
//! 201's `else` branch answers.
//!
//! # Bounds
//!
//! The frame never waits on any of it. At most [`GRID_SEND_QUEUE`] messages
//! wait, one long-lived worker task holds at most [`GRID_SEND_WORKERS`] sends
//! in flight, each post carries [`GRID_SEND_TIMEOUT`], and the remembered-region
//! map holds [`GRID_SEND_REMEMBERS`] agents. The pin's queue has no depth and
//! its map no cap; the three figures the pin does name — the concurrency of 3,
//! the 10 s client and the one retry — are kept. Each bound and its pin
//! comparison is in `docs/limits/im.grid-send-queue.md` and
//! `docs/limits/im.grid-send-remembers.md`.
//!
//! No secret is logged. The recipient and the region id name the target; the
//! message text, the message key and the reply body are never written, and the
//! pin's own error line at 641 carries the server URI, which a Ferroan region's
//! grid configuration is free to hold credentials in.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use ferroan_diag::{
    IM_GRID_ATTEMPTS, IM_GRID_SEND_QUEUE, IM_GRID_SEND_REMEMBERS, Kind, drop_bound, refuse,
};
use ferroan_http::xmlrpc::{ReplyBody, XmlValue, parse_response, serialize_call};
use ferroan_scene::instant_message::{
    DoorError, OffRegionResult, OffRegionSendDoor, OutboundMessage,
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::grid::{GridClient, MAX_SERVICE_REPLY, PresenceClient};
use crate::grid_instant_message::METHOD;
use crate::instant_message::{BoundError, GridInstantMessage, xmlrpc_fields};

/// Messages the route may hold for its workers. Ferroan's bound: the pin's
/// `ObjectJobEngine` queue is an unbounded `BlockingCollection<object>`
/// (`ObjectJobEngine.cs` 47 and 66). A message that finds this many waiting is
/// refused with `im.grid-send-queue` and is not sent.
pub const GRID_SEND_QUEUE: usize = 64;
/// Sends in flight at once: the concurrency the pin's
/// `new ObjectJobEngine(DoSendIMviaXMLRPC, "IMXMLRPCSendWorkers", 1000, 3)` (87)
/// names, held by one long-lived worker task rather than by three threads, as
/// the estate connector's send worker does.
pub const GRID_SEND_WORKERS: usize = 3;
/// The deadline of one post. The pin's `WebUtil.GetNewGlobalHttpClient(10000)`
/// (618) sets `HttpClient.Timeout` to that many milliseconds, and the `Send` at
/// 619 is the only call it covers: the two service lookups keep the 30 s every
/// connector in `crate::grid` uses.
pub const GRID_SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// Agents the remembered-region map holds. Ferroan's bound: the pin's
/// `m_UserRegionMap` (53) has no cap and no eviction. Past it the send is still
/// made and the entry is dropped with `im.grid-send-remembers`.
pub const GRID_SEND_REMEMBERS: usize = 1024;
/// Tries one message makes: the decision core's own figure
/// ([`crate::instant_message::GRID_ATTEMPT_CAP`]), not a second one. The pin's
/// recursion (489-602) is open-ended and ends when the agent stops moving to a
/// region it has not been tried in; the ordinary shape is the cached try and the
/// one fresh lookup the item names, and the cap is the bound on the cycle the
/// reference leaves open when the agent keeps moving. The two loops are the same
/// loop — one over `MessageTransfer`'s snapshots, one over the services — so a
/// region that chases an agent answers the same way either way.
pub const GRID_SEND_ATTEMPTS: usize = crate::instant_message::GRID_ATTEMPT_CAP;

/// `HandleUndeliverableMessage`'s `OnUndeliveredMessage` (186-205): the one
/// hook the offline store hangs off.
///
/// The hook runs on the worker, not on the frame and not on the caller's
/// thread, because the pin raises it from `SendGridInstantMessageViaXMLRPCAsync`
/// on an `ObjectJobEngine` worker (540, 547, 595 and 600).
///
/// Q869's offline arm is the subscriber, and it takes the hook through
/// [`GridSendRoute::subscribe`] and not through [`GridSendSettings`]: the region
/// builds the route before it opens the store, so a hook that had to arrive in
/// the settings could not be the store's. The pin runs in that order too — the
/// scene registers its transfer modules and
/// `OfflineIMRegionModule.RegionLoaded` 109 subscribes to the one it finds there
/// afterwards — and a message that reached `HandleUndeliverableMessage` in the
/// window before a subscription answered its caller `false` at 204, which is what
/// the pin answers when the field it tests is null.
///
/// The argument is the [`OutboundMessage`] the caller sent and not the
/// [`GridInstantMessage`] this route builds for its own post, because the
/// subscriber's whole path — the dialog gates, the store, the sender's notice —
/// reads the message as the script built it, and the two carry the same thirteen
/// fields written out twice over in `crate::instant_message` and again here would
/// be a third hand-rolled copy of them.
pub type Undeliverable = Arc<dyn Fn(&OutboundMessage) + Send + Sync>;

/// What the route reads out of the region's configuration.
#[derive(Clone)]
pub struct GridSendSettings {
    /// `[Startup] GridServerURI`, the base `GridClient` appends `/grid` to.
    pub grid_server_uri: String,
    /// `[Startup] PresenceServerURI`, the base the presence client appends
    /// `/presence` to.
    pub presence_server_uri: String,
    /// `[UserAccountService] UserAccountServerURI`. Empty is no account service
    /// and every recipient is local, as `UserManagementModule.cs` 1323-1324
    /// answers it.
    pub user_account_server_uri: String,
    /// `RegionInfo.ScopeID`, which 1326's account read needs. The region lookup
    /// at 553 passes `UUID.Zero` and not this.
    pub scope_id: Uuid,
    /// `[Messaging] MessageKey`, filled whatever `[Messaging]
    /// MessageTransferModule` names, because both selections read this same key
    /// and both write it: the plain module at `MessageTransferModule.Initialise`
    /// 82 and out at 704-705, and under the hypergrid selection
    /// `HGInstantMessageService` at 129 and out through
    /// `InstantMessageServiceConnector.ConvertGridInstantMessageToXMLRPC`
    /// 110-111. The plain module's gate at 77-79 does return before its read, so
    /// the key is *not* the module's under that selection — it is the service's,
    /// read off the same section. All three write it only when it is not empty,
    /// which is what [`crate::instant_message::xmlrpc_fields`] does, so an unset
    /// key adds no member on either side and the fill in `startup.rs` needs no
    /// selection of its own.
    pub message_key: String,
    /// `[Messaging] MessageTransferModule` names `HGMessageTransferModule`.
    /// False is the plain module, which never asks whether the recipient is a
    /// foreigner and so never takes 199's `else` branch.
    pub hypergrid: bool,
}

/// One message on the route and the callback the pin's `SendInstantMessage` was
/// handed.
///
/// `None` is `llInstantMessage`'s empty callback (`LSLSystemAPI.cs` 1710), which
/// hears nothing whatever the send answers. The give's off-region arm carries
/// the giver's alert (`InventoryTransferModule.cs` 265-269), and that is the
/// one caller whose answer is observable.
///
/// `done` is a second answer of a different kind and not a second callback:
/// [`OffRegionResult`] reports *what the send answered* and is made only by the
/// frame's give hand-off, whose constructor is crate-private in `ferroan-scene`,
/// while this reports only that the message **left the route** — delivered,
/// undeliverable or dropped — to an enqueuer that has to know when its own turn
/// is over. [`GridSendRoute::send_waiting`] is the one maker and
/// [`crate::group_notice_away`]'s wave the one holder. The pin's worker holds
/// its slot from 90's send until 87's completion source fires or the thirty
/// seconds at 51 pass (`GroupNoticeSender.cs`), and a slot freed at the queue's
/// end let a notice to a large group fill this route's whole depth while nothing
/// had been transferred and an unrelated message was refused behind it (Q768's
/// review, its first point).
pub struct GridSendJob {
    pub message: OutboundMessage,
    pub result: Option<OffRegionResult>,
    /// The enqueuer's "your turn is over", sent once when the job leaves the
    /// route whatever the send answered, and sent by the job's own drop when it
    /// never gets there — a route that ends with the message still in it finishes
    /// the wait the way the pin's deadline does. `None` is the two callers that
    /// hand over and hear nothing: [`GridSendRoute::send`] and
    /// [`GridSendOffRegionDoor::send`].
    pub done: Option<oneshot::Sender<()>>,
}

/// [`GridSendRoute::send_waiting`]'s answer to a message that asked to be told.
///
/// A receiver and not a wait of its own because a caller may want the wait
/// bounded: the away wave bounds it at its own thirty seconds, the pin's
/// `DefaultWait` (51), and a bounded wait is a [`tokio::time::timeout`] around a
/// call of this one. The receiver is taken by that call, so a deadline that fires
/// mid-wait takes the receiver with it and the route's own drop answers `Closed`
/// to a sender nobody is reading any more.
pub struct Completion(oneshot::Receiver<()>);

impl Completion {
    /// Whether the message left the route: `true` when the send answered and
    /// `false` when the route ended with the message still in it. Either way the
    /// wait is over, which is all the pin's 98 asks of its own. The receiver is a
    /// future over that answer and `Closed` is the error it answers when the
    /// sender dropped, so waiting on it cannot hang on a route that died.
    pub async fn answered(self) -> bool {
        self.0.await.is_ok()
    }
}

/// Why the route could not take a message.
#[derive(Debug, thiserror::Error)]
pub enum GridSendError {
    /// The queue holds its [`GRID_SEND_QUEUE`] messages
    /// (`im.grid-send-queue`). The send is not made and the undeliverable hook
    /// is not raised either, so the message is dropped and no store hears it: a
    /// full queue is this region's own load and not the grid's verdict on the
    /// recipient, so raising it would put a message in the offline store that
    /// was never tried. This is the answer to what a refused message does, and
    /// it is the route's and not a fallback to the store — the delivery thread
    /// does not hand a message to the offline arm of its own when a route is
    /// installed (`instant_message_door.rs`, `deliver_one`), so the hand this
    /// error refuses is the only one the message would have taken.
    #[error("the grid send queue is full; the send was refused under im.grid-send-queue")]
    QueueFull,
    /// The workers are gone — a shutdown, not a bound, so no readout: the diag
    /// catalog's ids are sizes and this is the route's own life.
    #[error("the grid send workers are gone; the send was dropped")]
    WorkerGone,
}

/// The region's outbound grid send (Q944): the bounded queue, the worker that
/// drains it, the two service lookups, the post and the remembered region.
///
/// One route per region. Q847's delivery thread feeds it when it finds no seat
/// for a recipient, and [`GridSendOffRegionDoor`] feeds it for the give's
/// off-region arm, so a region has one depth of outbound messages and not one
/// per sender.
pub struct GridSendRoute {
    /// The queue's sending end, behind a lock so that [`Self::close`] can drop
    /// it while other holders keep the route alive. The worker task holds a
    /// strong `Arc` of this route, so a sender that is only dropped by the last
    /// external holder would keep the channel open until the frame itself went —
    /// the shape Q854 recorded for the inventory worker, and the reason this is
    /// not a plain field.
    tx: Mutex<Option<mpsc::Sender<GridSendJob>>>,
    presence: PresenceClient,
    grid: GridClient,
    settings: GridSendSettings,
    /// `m_UserRegionMap` (53), under its own lock and bounded by
    /// [`GRID_SEND_REMEMBERS`].
    remember: Mutex<BTreeMap<Uuid, Uuid>>,
    /// `HandleUndeliverableMessage`'s handler, installed by
    /// [`Self::subscribe`] once the build has returned and not carried in
    /// [`GridSendSettings`]. `None` is the pin's null field, which 186-193 tests
    /// before it raises anything.
    hook: Mutex<Option<Undeliverable>>,
    /// Messages that reached `HandleUndeliverableMessage`. The pin counts none;
    /// this is the readout a running region can be watched by, and it counts the
    /// messages whether or not [`Self::subscribe`] found a handler to hand them
    /// to.
    undelivered: Arc<AtomicU64>,
}

impl GridSendRoute {
    /// Build the route and start its worker.
    ///
    /// This spawns the long-lived task and needs a tokio runtime to spawn it
    /// on: `startup.rs` calls it inside the region's start and a test calls it
    /// inside `#[tokio::test]`. The task ends when the queue closes and drains,
    /// and [`Self::close`] is the only thing that closes it. A dropped route is
    /// not that end: the task holds a strong `Arc` of this route, so dropping
    /// every external holder leaves the route, the two service clients in it and
    /// the open channel alive, and the task parked on the queue for the life of
    /// the runtime. A start that fails after this seat is filled and before
    /// `stage_shutdown` runs therefore leaves the task parked too — every such
    /// error ends the process (`run_starts` returns it unchanged and `main`
    /// prints it), and the runtime's drop is what reclaims it.
    pub fn build(settings: GridSendSettings) -> Arc<Self> {
        let (tx, rx) = mpsc::channel(GRID_SEND_QUEUE);
        let route = Arc::new(Self {
            tx: Mutex::new(Some(tx)),
            presence: PresenceClient::new(&settings.presence_server_uri),
            grid: GridClient::from_base(&settings.grid_server_uri),
            settings,
            remember: Mutex::new(BTreeMap::new()),
            hook: Mutex::new(None),
            undelivered: Arc::new(AtomicU64::new(0)),
        });
        tokio::spawn(run_worker(rx, Arc::clone(&route)));
        route
    }

    /// Install `HandleUndeliverableMessage`'s handler (186-205).
    ///
    /// The route is built before the handler exists — the region builds the
    /// route from `[Messaging]` and the service URIs and opens the offline store
    /// from a later section, and the pin's own order is the same, the scene
    /// registering its transfer modules before `OfflineIMRegionModule.RegionLoaded`
    /// 109 subscribes to the one it finds there. A message that reaches
    /// `HandleUndeliverableMessage` before this runs is counted and answers its
    /// caller `false` at 204, which is what the pin answers when the field it
    /// tests is null; nothing is sent to a store that has not subscribed yet.
    ///
    /// One handler and not a list. A second call replaces the first, and the
    /// region has one subscriber — Q869's offline arm — as the pin has one module
    /// subscribing to the event.
    ///
    /// The handler runs on the route's worker task and must not block the region
    /// down: Q869's hands the message to the offline worker's own bounded queue
    /// with a `try_send` and returns, so a store that hangs holds that worker and
    /// not this one.
    pub fn subscribe(&self, hook: Undeliverable) {
        *self
            .hook
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(hook);
    }

    /// Take one message, the `estate_connector.rs` `enqueue` shape.
    ///
    /// Runs on the frame thread or on Q847's delivery thread and never waits: a
    /// full queue answers [`GridSendError::QueueFull`] with its readout and a
    /// closed one [`GridSendError::WorkerGone`], and neither blocks the caller.
    pub fn enqueue(&self, job: GridSendJob) -> Result<(), GridSendError> {
        let sender = self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(mpsc::Sender::clone);
        let Some(sender) = sender else {
            // Closed, not full: no readout, because nothing was refused for
            // want of room and this is the route's own life ending.
            return Err(GridSendError::WorkerGone);
        };
        match sender.try_send(job) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(job)) => {
                let bound = u64::try_from(GRID_SEND_QUEUE).unwrap_or(u64::MAX);
                refuse(
                    IM_GRID_SEND_QUEUE,
                    Kind::Hard,
                    bound,
                    bound + 1,
                    "grid send",
                );
                // The job comes back out of the error to be named and then
                // dropped: the recipient says whose message the region turned
                // away, and the region is not named because the route has not
                // resolved it yet — that is the presence service's answer, taken
                // after the queue. The text, the key and the session are not
                // written, as they are nowhere in this module's log.
                tracing::warn!(
                    "ferroan-region: grid send: the queue is full; the message for {} was \
                     refused under im.grid-send-queue",
                    job.message.to_agent_id
                );
                Err(GridSendError::QueueFull)
            }
            // The worker died between the lock and the send. Nothing to do but
            // say so; the message is not carried anywhere.
            Err(mpsc::error::TrySendError::Closed(_)) => Err(GridSendError::WorkerGone),
        }
    }

    /// One message with no callback, which is what Q847's delivery thread hands
    /// over: `llInstantMessage` passes the pin an empty one
    /// (`LSLSystemAPI.cs` 1710), so there is nothing to answer and the send's
    /// outcome reaches nobody but the log and the undeliverable count.
    pub fn send(&self, message: &OutboundMessage) -> Result<(), GridSendError> {
        self.enqueue(GridSendJob {
            message: message.clone(),
            result: None,
            done: None,
        })
    }

    /// One message, waiting for a place in the queue instead of being refused
    /// when it is full, and answered with a [`Completion`] for the send itself.
    ///
    /// [`Self::send`] is a `try_send` and never waits, because both of its callers
    /// run somewhere that must not stall: Q847's delivery thread, and the give's
    /// hand-off on the frame. [`crate::group_notice_away`]'s wave is the third
    /// caller and the only one that may wait, and the difference is the reason the
    /// away queue exists: a notice to a large group is exactly the case that fills
    /// [`GRID_SEND_QUEUE`] places, and a message refused there is dropped with
    /// `im.grid-send-queue` reported against it — so a thousand members away would
    /// refuse 960 of their own messages and put the region's whole outbound depth
    /// behind the rest, which is the failure `GroupNoticeSender.cs` 36-42 describes
    /// for the pin's transfer queue with the numbers swapped.
    ///
    /// **There are two waits and this method ends only the first.** The place
    /// arrives when the route's worker takes a job, or when the route closes and
    /// the answer is [`GridSendError::WorkerGone`]; the route's own worker drains
    /// this queue under a ten-second deadline per post, so a place arrives. The
    /// second wait is the one the [`Completion`] carries, and it is the caller's
    /// to bound: a message that is *queued* is not a message that was
    /// *transferred*, and `GroupNoticeSender.cs` 90-98 holds its worker from the
    /// send until the notification at 87 fires or the thirty seconds at 51 pass.
    /// A caller that read the queue's end as the end of its turn puts every
    /// message it hands over into this route's depth at once and takes the next
    /// place while the first is still unacknowledged — the same failure one queue
    /// further in, which is the review's first point against the away wave.
    ///
    /// **No readout is written here.** A wait is not a refusal, and the message is
    /// not lost to the bound: `enqueue` reports `im.grid-send-queue` for the
    /// messages it turns away, and this answers nothing for the ones it holds.
    ///
    /// The sending end is cloned out from under the lock and the guard dropped
    /// before the await, so a worker parked here does not hold the lock and
    /// [`Self::close`] can still take the route's end from another task.
    pub async fn send_waiting(
        &self,
        message: &OutboundMessage,
    ) -> Result<Completion, GridSendError> {
        let sender = self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(mpsc::Sender::clone);
        let Some(sender) = sender else {
            // Closed, not full, and the same no-readout case `enqueue` makes.
            return Err(GridSendError::WorkerGone);
        };
        let (done, completion) = oneshot::channel();
        sender
            .send(GridSendJob {
                message: message.clone(),
                result: None,
                done: Some(done),
            })
            .await
            .map_err(|_| GridSendError::WorkerGone)?;
        Ok(Completion(completion))
    }

    /// How many messages reached `HandleUndeliverableMessage`.
    pub fn undelivered(&self) -> u64 {
        self.undelivered.load(Ordering::Acquire)
    }

    /// The region the route last remembered for `agent`.
    pub fn remembered(&self, agent: Uuid) -> Option<Uuid> {
        self.remember
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&agent)
            .copied()
    }

    /// End the queue: every message already in it is still sent, and a later
    /// [`Self::enqueue`] answers [`GridSendError::WorkerGone`]. The route stays
    /// usable as a value and the worker task ends once the queue drains, which
    /// is what stops it holding this route — and the two service clients in it —
    /// past the region.
    pub fn close(&self) {
        *self
            .tx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// `SendGridInstantMessageViaXMLRPCAsync` 489-602, iteratively.
    async fn deliver(&self, job: GridSendJob) {
        let GridSendJob {
            message,
            result,
            done,
        } = job;
        // The enqueuer's turn, held to the last line of this method. Every exit
        // below is a message that left the route — delivered, undeliverable, or
        // the nil recipient 143-144 returns on without answering anything — and
        // so is the unwind of a panic on the way through one of them, which is
        // why this is a `Drop` and not a send at each exit.
        let _done = Done(done);
        let to = message.to_agent_id;
        // 143-144: a zero recipient returns without answering.
        if to.is_nil() {
            return;
        }
        let im = GridInstantMessage::from(&message);
        // `HGMessageTransferModule.cs` 167-176 reads the locality before the
        // send, and 199-202 answers a foreigner's failure without raising the
        // undeliverable event. The read is a service call, so it runs here on
        // the worker and not on the door's thread. A foreigner's forward is
        // Q37e's: this region sends nothing, stores nothing and raises nothing,
        // and 201's `else` branch's `false` is the whole answer. The plain
        // module never asks, so `hypergrid` false skips the read entirely.
        if self.settings.hypergrid && self.foreign(to).await {
            answer(&result, false);
            return;
        }
        let mut prev = Uuid::nil();
        for _ in 0..GRID_SEND_ATTEMPTS {
            // 495-500: the remembered region, and the comparison that ends the
            // loop. A remembered region equal to the one just tried forces a
            // fresh lookup, which is the retry the item names.
            let cached = self
                .remember
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&to)
                .copied();
            let region = match cached {
                Some(found) if found != prev => found,
                _ => match self.locate(to, prev).await {
                    Some(found) => found,
                    // 534-541 and 544-549: nothing to send to, and the
                    // undeliverable event is the whole answer.
                    None => {
                        self.undeliverable(&message, &result);
                        return;
                    }
                },
            };
            // 553-556: the region's server URI, with `UUID.Zero` as the scope
            // whatever this region's own scope is.
            let server = match self.grid.region_server_by_uuid(Uuid::nil(), region).await {
                Ok(Some(server)) => server,
                Ok(None) => {
                    // 594's warning names the region and not the URI 641 logs.
                    tracing::warn!(
                        "ferroan-region: grid send: unable to find region {region} for {to}"
                    );
                    self.undeliverable(&message, &result);
                    return;
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: grid send: the region read for {region} failed: {error}"
                    );
                    self.undeliverable(&message, &result);
                    return;
                }
            };
            if self.post(&server.server_uri, &im).await {
                // 567-575: the success is what the map is for.
                self.forget(to, region);
                answer(&result, true);
                return;
            }
            // 589's recursion, with the region just tried as the previous one
            // so the next pass looks the agent up again.
            prev = region;
        }
        // The loop ran out of tries: the agent kept moving to a region this
        // message had not been tried in, which is the cycle the pin's recursion
        // (589) leaves open and [`GRID_SEND_ATTEMPTS`] bounds. 540 and 547's
        // undeliverable is what the pin reaches by recursing into it, and
        // `im.grid-attempts` is the readout the decision core raises for the same
        // exhaustion in `deliver_grid`, so one figure and one id for one loop.
        let cap = u64::try_from(GRID_SEND_ATTEMPTS).unwrap_or(u64::MAX);
        refuse(IM_GRID_ATTEMPTS, Kind::Hard, cap, cap, "grid send");
        self.undeliverable(&message, &result);
    }

    /// `UserManagementModule.IsLocalGridUser` inverted: `HGMessageTransferModule.cs`
    /// 173's `foreigner`, which is `UserManagementModule.cs` 1312-1335.
    ///
    /// An empty `[UserAccountService] UserAccountServerURI` is no account
    /// service at all and 1323-1324 answers every agent local. Otherwise 1326's
    /// account row decides, and 1327-1328's `u != null &&
    /// IsResidentAwaitingAccount(u)` answers false whenever the cache holds no row
    /// and the account is null, so a recipient whose row cannot be read is a
    /// foreigner and the send is not made. A read that throws is not that case:
    /// the pin lets it out of the module, and `set_home_drive.rs` 178-183
    /// already answers it as a stranger's, which is what this does and not a
    /// second opinion. The names the row carries are dropped: 1326 tests the
    /// account and not its contents.
    ///
    /// This is the read `set_home_drive.rs` 185-190 and `profile_writes.rs`'
    /// `Services::endpoint` already make for the same function, and it is not a
    /// second opinion: the pin's own `UserManagementModule` property
    /// (`HGMessageTransferModule.cs` 56-63) resolves to a registered
    /// `IUserManagement` module or to null, and a Ferroan region registers
    /// none, which is the 171 guard answering false and every recipient local —
    /// the same answer an empty URI gives here.
    async fn foreign(&self, to: Uuid) -> bool {
        let uri = self.settings.user_account_server_uri.as_str();
        if uri.is_empty() {
            return false;
        }
        match crate::grid::account_name(uri, self.settings.scope_id, to).await {
            Ok(Some((_first, _last))) => false,
            Ok(None) => true,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: grid send: the account read for {to} failed; the recipient \
                     is treated as a stranger's and nothing is sent: {error}"
                );
                true
            }
        }
    }

    /// `PresenceService.GetAgents` (516-530) for one recipient: the first row
    /// whose region is not zero, or `None` when the service answered nothing,
    /// answered null, or has only the region already tried.
    ///
    /// The pin's `presences != null && presences.Length > 0` and its loop over
    /// the rows collapse to one `find` here, and so do its two refusals: a null
    /// reply, an empty array and an array of nothing but zero regions all leave
    /// `upd` null, and 544-549 answers the undeliverable event for all three.
    /// As at 522-529 the returned row's user id is not compared with the id
    /// asked for.
    ///
    /// A presence service that cannot be reached is no case of its own here, and
    /// that is the pin's and not an oversight. `PresenceServicesConnector.cs`
    /// 316-331 catches the throw `MakeRequest` raises at 318, leaves `reply` at
    /// the `string.Empty` of 312 and so answers nothing at 362 — an empty array,
    /// which 520's `Length > 0` reads as no presence and 547 raises the
    /// undeliverable event for. What does reach `DoSendIMviaXMLRPC`'s catch at
    /// 475-478 is a throw from outside the connector, as 491's `new UUID` can
    /// be. `crate::grid`'s `PresenceClient::get_agents` keeps the two apart —
    /// `Some(vec![])` for the caught failure and `None` for 322-326's empty
    /// reply — and logs the first; here they meet as one answer, which is the
    /// pin's answer and not a collapse.
    async fn locate(&self, to: Uuid, prev: Uuid) -> Option<Uuid> {
        let rows = self.presence.get_agents(&[to.to_string()]).await?;
        let found = rows
            .iter()
            .map(|row| row.region_id)
            .find(|region| !region.is_nil())?;
        if found == prev {
            return None;
        }
        Some(found)
    }

    /// `doIMSending` 610-647: one `grid_instant_message` post and its one
    /// member test.
    async fn post(&self, uri: &str, im: &GridInstantMessage) -> bool {
        let body = match request_body(im, &self.settings.message_key) {
            Ok(body) => body,
            Err(error) => {
                // A cap the outbound encoder refused. The pin's encoder has no
                // cap and cannot throw here, so this is Ferroan's own and the
                // message is not sent; the bound and the size are the whole of
                // what is logged, and not the message.
                tracing::warn!(
                    "ferroan-region: grid send: the body for {} was refused: {error:?}",
                    im.to_agent_id
                );
                return false;
            }
        };
        let options = ferroan_http::FormOptions::unchecked(GRID_SEND_TIMEOUT, MAX_SERVICE_REPLY);
        match ferroan_http::post_xmlrpc(uri, &body, options).await {
            Ok(reply) => success(&reply),
            Err(error) => {
                // 641's error line, with the recipient in place of the URI.
                tracing::warn!(
                    "ferroan-region: grid send: error sending message to {} : {error}",
                    im.to_agent_id
                );
                false
            }
        }
    }

    /// `HandleUndeliverableMessage` 186-205: raise the handler when there is
    /// one, count the message either way, and answer the caller the way 193-204
    /// does.
    fn undeliverable(&self, message: &OutboundMessage, result: &Option<OffRegionResult>) {
        self.undelivered.fetch_add(1, Ordering::AcqRel);
        match &self
            .hook
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
        {
            Some(handler) => {
                handler(message);
                // 196-199: a store that took the message suppresses the
                // viewer's error text for an agent's message and not for a
                // dialog that is not one, because the giver of the other
                // dialogs is told the message did not arrive.
                answer(result, message.dialog == 0);
            }
            // 204: no handler, and the caller hears `false`.
            None => answer(result, false),
        }
    }

    /// 567-575, bounded by [`GRID_SEND_REMEMBERS`]. A map past its bound drops
    /// the entry and keeps the send: the pin's own retry path is what an
    /// unremembered agent takes, so remembering less costs a lookup and not a
    /// delivery.
    fn forget(&self, agent: Uuid, region: Uuid) {
        let mut map = self
            .remember
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !map.contains_key(&agent) && map.len() >= GRID_SEND_REMEMBERS {
            let bound = u64::try_from(GRID_SEND_REMEMBERS).unwrap_or(u64::MAX);
            drop_bound(
                IM_GRID_SEND_REMEMBERS,
                Kind::Soft,
                bound,
                bound + 1,
                "grid send remember",
            );
            return;
        }
        map.insert(agent, region);
    }
}

/// The worker loop: at most [`GRID_SEND_WORKERS`] sends in flight, the rest
/// waiting on the queue, and every one of them finished before the task ends.
///
/// One task and not three threads, as the estate connector's send worker is
/// one task: the concurrency the pin names is a count of posts in flight, and a
/// `JoinSet` holds that count without a channel per worker. A send that panics
/// is logged and the next job is taken, because one message's failure is not
/// the route's.
///
/// The wait at the bottom is on the queue *and* on the sends, and not on the
/// sends alone. Waiting on the sends only is the shape this had first, and it
/// holds exactly one send at a time whenever a send is slow: the first job is
/// spawned, the queue is then empty, and `join_next` does not return until that
/// job does — so every message queued behind it waits on a post that is still
/// outstanding and the three the pin's `ObjectJobEngine` runs side by side
/// collapse to one. Slow sends are the only case the concurrency is worth
/// anything in, which is why the narrow shape was worth catching.
///
/// The cap is read at both places that spawn — the refill at the top and the
/// arm at the bottom — and the second is the one that runs while every slot is
/// out, so a full set waits on its sends instead of taking one more message.
async fn run_worker(mut rx: mpsc::Receiver<GridSendJob>, route: Arc<GridSendRoute>) {
    let mut in_flight = tokio::task::JoinSet::new();
    loop {
        while in_flight.len() < GRID_SEND_WORKERS {
            match rx.try_recv() {
                Ok(job) => {
                    in_flight.spawn(deliver_one(Arc::clone(&route), job));
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return drain(in_flight).await,
            }
        }
        if in_flight.is_empty() {
            match rx.recv().await {
                Some(job) => {
                    in_flight.spawn(deliver_one(Arc::clone(&route), job));
                }
                None => return,
            }
            continue;
        }
        tokio::select! {
            // The cap lives here and not only in the refill above, because this
            // arm is the one that runs while every slot is still out: a message
            // taken into a full set would be a fourth post in flight, and the
            // three the module's bounds, the catalog and the limits row all
            // state would be false. A disabled arm leaves the worker waiting on
            // the sends alone, which is the right wait while the slots are full
            // — the queue holds the rest and `enqueue` refuses what does not
            // fit — and the set is never empty here, so `join_next` always has
            // something to answer and no arm is left disabled.
            received = rx.recv(), if in_flight.len() < GRID_SEND_WORKERS => {
                let Some(job) = received else {
                    // Nothing more will be queued, so this is the same ending
                    // as the disconnected arm above.
                    return drain(in_flight).await;
                };
                in_flight.spawn(deliver_one(Arc::clone(&route), job));
            }
            // One finished; the loop refills from the queue with the slot it
            // freed, which is what keeps the three in flight while the queue
            // still holds messages.
            joined = in_flight.join_next() => {
                if let Some(Err(error)) = joined {
                    tracing::warn!("ferroan-region: grid send: a send died: {error}");
                }
            }
        }
    }
}

/// Finish what is in flight and end, so that no send outlives the route.
async fn drain(mut in_flight: tokio::task::JoinSet<()>) {
    while let Some(joined) = in_flight.join_next().await {
        if let Err(error) = joined {
            tracing::warn!("ferroan-region: grid send: a send died: {error}");
        }
    }
}

/// [`GridSendJob::done`], sent on the way out whatever became of the message.
///
/// A `Drop` and not a send at each of `deliver`'s six exits: one of them is
/// inside the attempts loop, one is the nil recipient at 143-144, and a panic on
/// the way through any of them has to end the caller's wait as well. The pin's
/// own 98 ends the wait on a deadline for the same reason — a notification that
/// never comes must not hold the wave — and a dropped sender is the route's
/// answer to that: the receiver reads `Closed`, which [`Completion::answered`]
/// answers `false` for, and the caller takes its next message.
struct Done(Option<oneshot::Sender<()>>);

impl Drop for Done {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            // `Err` is a receiver that went first, which is a caller that stopped
            // waiting at its own deadline and has since dropped the [`Completion`].
            let _ = sender.send(());
        }
    }
}

async fn deliver_one(route: Arc<GridSendRoute>, job: GridSendJob) {
    route.deliver(job).await;
}

/// `result(success)`, as the pin calls it. `None` is the empty callback
/// `llInstantMessage` passes (`LSLSystemAPI.cs` 1710) and hears nothing.
fn answer(result: &Option<OffRegionResult>, success: bool) {
    if let Some(result) = result {
        result.call(success);
    }
}

/// `ConvertGridInstantMessageToXMLRPC` 678-707 with 562's `region_handle`, as
/// one `grid_instant_message` call body.
///
/// The members are the pin's in its insertion order: the seventeen the encoder
/// writes, `message_key` last of them and only when the key is not empty, and
/// `region_handle` after them because 562 adds it to the hashtable the encoder
/// returned. It is the only member that is not a string: 562's assignment
/// boxes an `int`, so the wire carries `<i4>0</i4>` and not a string, and a
/// receiver that reads it as text reads nothing.
pub fn request_body(im: &GridInstantMessage, message_key: &str) -> Result<Vec<u8>, BoundError> {
    let fields = xmlrpc_fields(im, message_key)?;
    let mut members: Vec<(String, XmlValue)> = Vec::with_capacity(18);
    members.push((
        "from_agent_id".to_owned(),
        XmlValue::Text(fields.from_agent_id),
    ));
    members.push((
        "from_agent_session".to_owned(),
        XmlValue::Text(fields.from_agent_session),
    ));
    members.push(("to_agent_id".to_owned(), XmlValue::Text(fields.to_agent_id)));
    members.push((
        "im_session_id".to_owned(),
        XmlValue::Text(fields.im_session_id),
    ));
    members.push(("timestamp".to_owned(), XmlValue::Text(fields.timestamp)));
    members.push((
        "from_agent_name".to_owned(),
        XmlValue::Text(fields.from_agent_name),
    ));
    members.push(("message".to_owned(), XmlValue::Text(fields.message)));
    members.push(("dialog".to_owned(), XmlValue::Text(fields.dialog)));
    members.push(("from_group".to_owned(), XmlValue::Text(fields.from_group)));
    members.push(("offline".to_owned(), XmlValue::Text(fields.offline)));
    members.push((
        "parent_estate_id".to_owned(),
        XmlValue::Text(fields.parent_estate_id),
    ));
    members.push(("position_x".to_owned(), XmlValue::Text(fields.position_x)));
    members.push(("position_y".to_owned(), XmlValue::Text(fields.position_y)));
    members.push(("position_z".to_owned(), XmlValue::Text(fields.position_z)));
    members.push(("region_id".to_owned(), XmlValue::Text(fields.region_id)));
    members.push((
        "binary_bucket".to_owned(),
        XmlValue::Text(fields.binary_bucket),
    ));
    if let Some(key) = fields.message_key {
        members.push(("message_key".to_owned(), XmlValue::Text(key)));
    }
    members.push(("region_handle".to_owned(), XmlValue::Int(0)));
    Ok(serialize_call(METHOD, &[XmlValue::struct_of(members)]))
}

/// 620-635: the reply's first parameter, its `success` member, and the string
/// `"TRUE"` and nothing else.
///
/// A fault, a non-struct parameter, a missing member and a member of another
/// type are all the pin's `false`: 620 casts the value to a hashtable inside the
/// `try`, 621 tests the key and 623 compares the string. Only a
/// `methodResponse` whose one parameter is a struct holding `success` as text
/// can answer `true`.
fn success(reply: &[u8]) -> bool {
    let Ok(ReplyBody::Param(value)) = parse_response(reply) else {
        return false;
    };
    matches!(value.member("success"), Some(XmlValue::Text(text)) if text == "TRUE")
}

/// The frame's off-region slot over one route: the give's hand-off
/// (`InventoryTransferModule.cs` 260-271), which Q666 left `None` pending a row
/// that mounts a region-wide transfer module. This is that row.
pub struct GridSendOffRegionDoor {
    route: Arc<GridSendRoute>,
}

impl GridSendOffRegionDoor {
    /// One door over `route`.
    pub fn new(route: Arc<GridSendRoute>) -> Self {
        Self { route }
    }
}

impl OffRegionSendDoor for GridSendOffRegionDoor {
    /// `IMessageTransferModule.SendInstantMessage(im, result => ...)` with the
    /// callback at 265-269. `Ok(())` means the route took the message; the
    /// answer arrives later through `result`, or never arrives, which is the
    /// pin's zero-recipient return at 143-144 and the pin's fire-and-forget
    /// send at 183.
    fn send(&self, message: &OutboundMessage, result: OffRegionResult) -> Result<(), DoorError> {
        let job = GridSendJob {
            message: message.clone(),
            result: Some(result),
            // The give's arm is answered through `result` and not through the
            // route's turn-end: the frame waits on the alert, which is 265-269's
            // callback, and a second answer to the same message would be a second
            // thing for nobody to read.
            done: None,
        };
        match self.route.enqueue(job) {
            Ok(()) => Ok(()),
            // `DoorError` has the one variant the frame can hear, and the
            // frame's arm reads `Err` as "nothing was sent and no callback ran"
            // (`frame.rs` 23220-23223), which is true of a full queue and of a
            // gone worker alike: neither sends, and neither raises the alert.
            Err(_) => Err(DoorError::Bound),
        }
    }
}

impl From<&OutboundMessage> for GridInstantMessage {
    /// The two structs are field for field the same
    /// (`GridInstantMessage.cs` 35-48 at Pin10, ported twice: here and in
    /// `ferroan-scene`), so the conversion is the fields and no decision.
    fn from(message: &OutboundMessage) -> Self {
        Self {
            from_agent_id: message.from_agent_id,
            from_agent_name: message.from_agent_name.clone(),
            to_agent_id: message.to_agent_id,
            dialog: message.dialog,
            from_group: message.from_group,
            message: message.message.clone(),
            im_session_id: message.im_session_id,
            offline: message.offline,
            position: message.position,
            binary_bucket: message.binary_bucket.clone(),
            parent_estate_id: message.parent_estate_id,
            region_id: message.region_id,
            timestamp: message.timestamp,
        }
    }
}
