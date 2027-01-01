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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/OfflineMessageModule.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Framework/ObjectJobEngine.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Addons/OpenSim.Addons.OfflineIM/OfflineIMRegionModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Services.Connectors/Presence/PresenceServicesConnector.cs
//   Source/OpenSim.Framework/WebUtil.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
//!    [`ScriptInstantMessage::undelivered`] and dropped, and `startup.rs` leaves
//!    the seat `None` only where `[Messaging] MessageTransferModule` names
//!    neither transfer module. An absent section is not that case — the pin's
//!    `MessageTransferModule.Initialise` skips its `cnf != null` guard and leaves
//!    the module enabled — so a shipped region carrying no `[Messaging]` section
//!    gets a route even when its grid services are unconfigured, and its seat
//!    misses go there. There the presence read fails, the message is counted on
//!    the route's own undeliverable counter, and the answer to a caller that
//!    there is one is `false`, no handler being installed. The region's own
//!    decision core, [`crate::instant_message`], takes the presence pages and the
//!    region lookup as caller-supplied state and answers its
//!    [`SendReport`](crate::instant_message::SendReport) from them; that core's
//!    one production caller is the hypergrid arrival's forward, held off by its
//!    `FORWARD_DELIVERS`.
//! 3. **The offline store** — `OfflineIMRegionModule.UndeliveredMessage` in
//!    `Addons/OpenSim.Addons.OfflineIM`, which the transfer module raises through
//!    `HandleUndeliverableMessage` (186-205) — **installed by Q869**
//!    ([`crate::offline_message`]), through `install`'s `offline` argument and
//!    [`OfflineArm`]. The pin reaches it from arm 2 alone, and on three of its
//!    answers: the lookup at 519 finding no row with a region of its own (547),
//!    the row naming a region the grid does not know (594-595), and the recursion
//!    at 589 coming back to a region already tried (537-540). A recipient the
//!    lookup *does* find and the grid does take is answered `result(true)` at 578
//!    with no event raised, so arm 1's "no presence here" is **not** the pin's
//!    question and Q869's first cut got it wrong by storing on it:
//!    [`undeliverable`] asks the presence service first and stores only on the
//!    confirmed answer, on the one path where nothing has been sent for. The
//!    hypergrid selection is the same question's other
//!    half: `HGMessageTransferModule.SendInstantMessage` (125-204) decides the
//!    recipient's grid at 173 and raises the undeliverable event at 199-200 only
//!    after a **failed** send to a local-grid user, so even a failed send to a
//!    foreign user produces zero stores. Q944 installs arm 2, and this row's
//!    review joined the two arms it built:
//!    [`ScriptInstantMessage::install`] subscribes the offline worker to the
//!    route's undeliverable hook whenever the region holds both, so a seat miss is
//!    handed to the route **alone** and the store is reached through the event the
//!    route raises after its send has been answered — the pin's order at
//!    531-549 and 589-600 — and not through a second hand beside it that asked the
//!    presence service its own question and stored a message the grid had
//!    delivered. [`undeliverable_routed`] runs the gates, the store and the notice
//!    and asks nothing, because the route has already decided the locality and the
//!    recipient's presence; [`undeliverable`] keeps both questions for the region
//!    with no route, where nothing has been sent for and the arm's own lookup is
//!    the only answer there is. A region holding neither keeps Q847's
//!    counted-and-dropped answer, and a message the route refuses on its own full
//!    queue is dropped and **not** stored, because this region's load is not the
//!    grid's verdict on the recipient
//!    ([`OfflineArm::from_config`] reads which
//!    of the two modules the ini selects). The core module
//!    `OfflineMessageModule.cs`, which the same `[Messaging]` key selects under
//!    its own name and which stores through a JSON `POST /SaveMessage/` instead,
//!    is **not installed** and stays open with the login retrieval.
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
//! A second named thread, `ferroan-offline-message`, runs arm 3 (Q869), over a
//! queue of its own ([`INSTANT_MESSAGE_OFFLINE_QUEUE`] deep, reported on
//! `script.instant-message-offline-queue`) and fed by two hands: the delivery
//! thread, on a region with no route, and the grid route's undeliverable hook, on
//! one with a route — which is the pin's own feeder, `HandleUndeliverableMessage`
//! running on the `IMXMLRPCSendWorkers` thread that took the message. The hook
//! hands the message over with a `try_send` and not with a store call, so a send
//! worker is never held by a store that hangs; the pin holds one for the same 30
//! seconds, and that is the one place the two part.
//!
//! The split is the pin's
//! order and not a preference: it answers a local message at 168 before it
//! enqueues the grid send at 463, and one worker doing both in sequence lets a
//! call that hangs — the presence lookup and the STORE each wait on a service
//! with no shorter deadline than the call itself — hold up delivery to every
//! recipient seated here. Arm 3 stays serial inside its own worker, as
//! `HandleUndeliverableMessage` is on the pin's.
//!
//! Both queues are Ferroan's bounds and not the pin's. The pin's module bounds
//! nothing, and the one queue it owns for the grid send, `IMXMLRPCSendWorkers`
//! (58, built at 87), is an `ObjectJobEngine` over an unbounded
//! `BlockingCollection<object>` (`ObjectJobEngine.cs` 47 and 66).

use std::sync::Arc;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

use ferroan_diag::{
    Kind, SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE, SCRIPT_INSTANT_MESSAGE_QUEUE, drop_bound,
};
use ferroan_scene::instant_message::{
    DoorError, InstantMessageDoor, OutboundMessage, viewer_message,
};
use ferroan_scene::{TerrainError, TerrainFrame};
use uuid::Uuid;

use crate::config::{HG_TRANSFER_MODULE, RegionConfig, RegionConfigError};
use crate::grid::PresenceClient;
use crate::offline_message::{DIALOG_MESSAGE_FROM_AGENT, OfflineMessages, Store};

use crate::grid_send::GridSendRoute;

/// The messages the door may hold for its delivery thread: the region's chat
/// route's own depth (`crate::region_scripts::START_CHAT_QUEUE`), and
/// Ferroan's bound rather than the pin's — see the module doc. A message that
/// finds this many already waiting is dropped and reported on
/// `script.instant-message-queue`.
pub const INSTANT_MESSAGE_QUEUE: usize = 64;

/// The messages the door's offline worker may hold (Q869): the frame's own
/// depth, carried over because the two queues bound one route's two halves and
/// not two different kinds of work. Ferroan's bound rather than the pin's — see
/// the module doc and `docs/limits/script.instant-message-offline-queue.md`. A
/// message that finds this many already waiting is dropped and reported on
/// `script.instant-message-offline-queue`.
pub const INSTANT_MESSAGE_OFFLINE_QUEUE: usize = 64;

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

/// What the two workers take off their queues.
///
/// [`Queued::Message`] is a seat miss the delivery thread hands straight to the
/// offline worker, which is the state Q869 shipped in and the state a region with
/// no route still runs in. [`Queued::Routed`] is the same message reaching the
/// offline worker the long way round, through the grid route's undeliverable hook
/// once its send has failed. The two are the same work and the worker tells them
/// apart because the route has already answered the two questions the direct hand
/// would otherwise have to ask again — is this recipient of the local grid
/// (`HGMessageTransferModule.cs` 173), and does the presence service hold them in
/// a region of their own (`MessageTransferModule.cs` 519-549).
///
/// [`Queued::Stop`] is the wake [`ScriptInstantMessage::close`] sends so a thread
/// waiting on an empty queue sees the stop.
enum Queued {
    Message(OutboundMessage),
    Routed(OutboundMessage),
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

/// The pin's third arm as the door runs it (Q869): the store connector, the
/// transfer module the region's ini selects, the presence connector that answers
/// whether the pin would have stored at all, and the runtime both calls block on.
///
/// The two connectors travel together because in the pin they answer one
/// question in one order. `SendGridInstantMessageViaXMLRPCAsync` looks the
/// recipient up at `MessageTransferModule.cs` 519 and stores only on the
/// `upd == null` at 544-549 that raises the undeliverable event; a recipient the
/// presence service holds in a region of its own is arm 2's input, arm 2 is not
/// installed here, and so the outcome is unknown and the store stays untouched.
/// [`OfflineMessages`] on its own cannot say which of the two a message's
/// recipient is, which is why Q869 first stored on a local seat miss alone and
/// put an online recipient's message in the offline database.
///
/// [`hypergrid`](Self::hypergrid) is the same question's other half, and
/// Q869's review-fix round added it: the ordinary module's 519 lookup answers
/// for a region whose `[Messaging] MessageTransferModule` names the ordinary
/// module or nothing, but `HGMessageTransferModule.SendInstantMessage` (125-204)
/// decides the recipient's grid at 173 — `foreigner =
/// !UserManagementModule.IsLocalGridUser(toAgentID)` — and raises the
/// undeliverable event at 199-200 only after a **failed** send to a local-grid
/// user. A failed send to a foreign user produces zero stores, so under that
/// selection, with arm 2 still not installed, the routing outcome is unknown for
/// every recipient and [`undeliverable`] leaves all three services untouched
/// rather than spending a local offline slot on a message a home grid was still
/// routing.
pub struct OfflineArm {
    store: OfflineMessages,
    /// Whether the ini's `[Messaging] MessageTransferModule` names the pin's
    /// `HGMessageTransferModule` (`Name`, 115-118), the second of
    /// `TRANSFER_MODULES`. Read once at construction, as each module's own
    /// `Initialise` reads it; `false` is the ordinary module and the absent-key
    /// default that selects it.
    hypergrid: bool,
    presence: PresenceClient,
    runtime: tokio::runtime::Handle,
}

impl OfflineArm {
    /// The third arm from the region's configuration, or `None` when no store is
    /// selected: [`OfflineMessages::from_config`] names the four ways that
    /// happens, and a region that opens no store needs neither connector. The
    /// presence connector is the one every other grid connector in
    /// [`RegionConfig`] is built from, and a region that does store needs it,
    /// because the pin's decision to store is its answer. The transfer module
    /// the region runs is read off the same ini here and not in the store: which
    /// of the two `[Messaging] MessageTransferModule` names selects is the
    /// store's own gate, and which of them **is** is the arm's, because the
    /// hypergrid module's `SendInstantMessage` answers the pin's question the
    /// ordinary module's 519 lookup does not.
    pub fn from_config(
        config: &RegionConfig,
        runtime: tokio::runtime::Handle,
    ) -> Result<Option<Self>, RegionConfigError> {
        let Some(store) = OfflineMessages::from_config(&config.server, runtime.clone())? else {
            return Ok(None);
        };
        // The store's gate has answered the key names one of the two; which one
        // it names is the arm's question, and the absent key is the ordinary
        // module's own default (`MessageTransferModule.Initialise` 70-88).
        let hypergrid = config
            .server
            .get("Messaging", "MessageTransferModule")
            .is_some_and(|value| value == HG_TRANSFER_MODULE);
        Ok(Some(Self::new(
            store,
            hypergrid,
            PresenceClient::new(&config.presence_server_uri),
            runtime,
        )))
    }

    /// The arm over connectors a caller supplies, for a test that holds both
    /// services' replies. The pin's own constructor is the two modules'
    /// `RegionLoaded`, which find their services through the scene. `hypergrid`
    /// is the transfer module the region runs, as [`Self::from_config`] reads it
    /// off the ini; a test that holds both services' replies holds the ordinary
    /// grid's, whose 519 lookup the arm answers.
    pub fn new(
        store: OfflineMessages,
        hypergrid: bool,
        presence: PresenceClient,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            store,
            hypergrid,
            presence,
            runtime,
        }
    }
}

/// The region's `llInstantMessage` route (Q847): the bounded queue the frame's
/// door feeds, the delivery thread that drains it, and — from Q869 — the second
/// bounded queue and worker the third arm runs on.
///
/// [`ScriptInstantMessage::install`] spawns the threads and puts the door on the
/// frame in one step, so there is no window in which the frame holds a sink
/// whose queue does not exist.
pub struct ScriptInstantMessage {
    /// The route's sending end, kept only so [`ScriptInstantMessage::close`]
    /// can wake a thread that is waiting on an empty queue. The installed sink
    /// holds its own clone.
    tx: SyncSender<Queued>,
    /// The offline worker's sending end (Q869), kept for the same reason. The
    /// delivery thread holds its own clone and feeds it only when the region
    /// opened a store.
    offline_tx: SyncSender<Queued>,
    stop: Arc<AtomicBool>,
    /// `None` once [`ScriptInstantMessage::close`] has joined it.
    worker: Option<JoinHandle<()>>,
    /// The offline worker's handle (Q869), `None` when the region opened no
    /// store and no thread was spawned for it. `None` once
    /// [`ScriptInstantMessage::close`] has joined it.
    offline_worker: Option<JoinHandle<()>>,
    /// Messages the delivery thread found no presence for, counted before either
    /// of the pin's other two arms is asked: the input to the pin's second arm
    /// (183) and, when the region opened a store, its third's. Both are installed
    /// from Q944 and Q869, so this is the count of messages arm 1 did not deliver
    /// and not of messages that went no further — what the route made of each and
    /// what the store took or refused are in the log beside it.
    undelivered: Arc<AtomicU64>,
}

impl ScriptInstantMessage {
    /// Spawn the delivery thread, the offline worker and the door, and put the
    /// door on the frame.
    ///
    /// `offline` is the pin's third arm (Q869): `None` is a region that opened no
    /// store, and [`OfflineArm::from_config`] names the four ways that happens,
    /// two of them where Ferroan and the pin part company — so a message no
    /// presence holds is then counted and dropped as Q847 shipped it, and no
    /// second thread is spawned for it.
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
        offline: Option<OfflineArm>,
    ) -> Result<Self, InstallError> {
        let (tx, rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        let (offline_tx, offline_rx) = sync_channel::<Queued>(INSTANT_MESSAGE_OFFLINE_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let undelivered = Arc::new(AtomicU64::new(0));
        let weak = Arc::downgrade(frame);
        let delivery_weak = weak.clone();
        let armed = offline.is_some();
        let flag = Arc::clone(&stop);
        let count = Arc::clone(&undelivered);
        let route = grid;
        // The join Q944's review asked for: a region holding both arms reaches the
        // store through the route's undeliverable event and not through the
        // delivery thread's own hand, so the store runs after the send has been
        // answered and not beside it — `MessageTransferModule.cs` 531-549 and
        // 589-600 raise it and `OfflineIMRegionModule.cs` 109 subscribes to it.
        // The hook hands the message to the offline worker's own bounded queue and
        // not to the store, so no send worker ever waits on a store call, and the
        // route holds no reference back into this door: the closure owns a sender
        // and nothing else.
        //
        // The window between the route's build and this call is the pin's own
        // order — `startup.rs` builds the route from `[Messaging]` and then opens
        // the store, and at the pin the scene registers its transfer modules
        // before `OfflineIMRegionModule.RegionLoaded` 109 subscribes to the one it
        // finds there — and a message that reached `HandleUndeliverableMessage` in
        // it is counted and answers its caller `false` at 204, which is what the
        // pin answers when the field it tests is null.
        if let (true, Some(route)) = (armed, route.as_ref()) {
            let hand = offline_tx.clone();
            route.subscribe(Arc::new(move |message: &OutboundMessage| {
                hand_off(&hand, message, true);
            }));
        }
        let hand = offline_tx.clone();
        let worker = std::thread::Builder::new()
            .name("ferroan-instant-message".to_owned())
            .spawn(move || deliver(rx, &hand, &delivery_weak, &flag, &count, armed, &route))?;
        let offline_worker = match offline {
            Some(arm) => {
                let flag = Arc::clone(&stop);
                Some(
                    std::thread::Builder::new()
                        .name("ferroan-offline-message".to_owned())
                        .spawn(move || deliver_offline(offline_rx, &weak, &flag, arm))?,
                )
            }
            None => None,
        };
        // A refusal on the install drops both senders on the way out and ends
        // both threads, each of which is blocked on a queue nobody else can feed.
        // The route goes with the delivery thread: it holds the only strong
        // reference this door takes, and `close` joins the thread.
        frame
            .set_instant_message_door(Some(Arc::new(DoorSink { tx: tx.clone() })))?
            .wait()
            .await?;
        Ok(Self {
            tx,
            offline_tx,
            stop,
            worker: Some(worker),
            offline_worker,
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

    /// Wake both workers and join them. Messages still queued are not delivered.
    /// Closing twice does nothing, and [`Drop`] calls this.
    ///
    /// The door stays on the frame. The workers' receivers die with it, so a
    /// later `llInstantMessage` finds the sink disconnected, drops the message
    /// and answers `Ok`: the scene's handler is not stopped over a shutdown
    /// already under way, and the frame itself is dropped with the region that
    /// owns both.
    ///
    /// A worker inside a presence lookup or a store call finishes it first, as
    /// the join beside it already waits for; neither call has a shorter deadline
    /// than the shutdown it is part of.
    pub fn close(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        let offline_worker = self.offline_worker.take();
        self.stop.store(true, Ordering::Release);
        wake(&self.tx);
        wake(&self.offline_tx);
        if worker.join().is_err() {
            tracing::error!("ferroan-region: instant message: the delivery thread panicked");
        }
        if let Some(worker) = offline_worker
            && worker.join().is_err()
        {
            tracing::error!("ferroan-region: instant message: the offline worker panicked");
        }
    }
}

/// Wake one worker on the way out.
///
/// An empty queue takes the stop at once. A full one means the worker is still
/// draining it and would block in `recv` once it had, with the stop lost and
/// nothing left to send it, so the stop waits for room instead — a wait no
/// longer than the `join` beside it, which is inside the same worker already.
fn wake(tx: &SyncSender<Queued>) {
    if tx.try_send(Queued::Stop).is_err() {
        let _ = tx.send(Queued::Stop);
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
    offline_tx: &SyncSender<Queued>,
    frame: &Weak<TerrainFrame>,
    stop: &AtomicBool,
    undelivered: &AtomicU64,
    armed: bool,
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
        deliver_one(&frame, &message, offline_tx, undelivered, armed, grid);
    }
}

/// The offline worker (Q869): one undeliverable message at a time, in order,
/// until the route closes.
///
/// Serial, as the pin's store path is — `HandleUndeliverableMessage`
/// (`MessageTransferModule.cs` 186-205) runs on the worker that took the message
/// and waits for `StoreMessage` — and on its own queue, so a store that hangs
/// holds up other stores and no other delivery. The frame is held weakly here as
/// it is on the delivery thread.
///
/// Two feeders reach it and the worker reads which one from
/// [`Queued`], because the two have already had different questions answered for
/// them: see [`undeliverable`] and [`undeliverable_routed`].
fn deliver_offline(
    rx: Receiver<Queued>,
    frame: &Weak<TerrainFrame>,
    stop: &AtomicBool,
    arm: OfflineArm,
) {
    while let Ok(queued) = rx.recv() {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Some(frame) = frame.upgrade() else {
            return;
        };
        match queued {
            // The delivery thread's hand on a seat miss with no route installed,
            // so the arm asks the presence service what the route would have
            // answered.
            Queued::Message(message) => undeliverable(&arm, &frame, &message),
            // The route's undeliverable event, raised after a send that failed or
            // a recipient it could not resolve. The route has already decided the
            // locality and the recipient's presence, so nothing is asked again.
            Queued::Routed(message) => undeliverable_routed(&arm, &frame, &message),
            Queued::Stop => return,
        }
    }
}

/// The pin's first arm: the presence gate at `MessageTransferModule.cs`
/// 152-160, then `SendInstantMessage` at 168.
///
/// A recipient with no presence here is the module's second and third arms'
/// input (183), and since Q944 both are installed: the message is counted and
/// handed to the grid route, which answers the third arm's question itself and
/// raises the undeliverable event when the answer is that the message cannot be
/// delivered. The store is reached from that event and not from a hand beside it,
/// so one seat miss asks the presence service one question and not two, and a
/// message the grid delivered is not stored as well.
///
/// A region with no route keeps Q869's direct hand, because there is no send for
/// the store to wait on, and a region with neither keeps Q847's counted-and-dropped
/// answer.
///
/// The hand to the store, on the route-less path, is a `try_send` onto the second
/// queue and not a call ([`hand_off`]), so a store still waiting on the grid
/// service cannot hold up this thread's next message: the pin answers a local
/// message at 168 before it enqueues the grid send at 463, and one worker doing
/// both in order could not. The route's hook hands over the same way and from the
/// route's own worker, so a send worker is not held by a store either.
///
/// The log is at debug because in a grid with regions this one does not serve
/// that is the common case and not a fault; the count is what a readout reads.
fn deliver_one(
    frame: &TerrainFrame,
    message: &OutboundMessage,
    offline_tx: &SyncSender<Queued>,
    undelivered: &AtomicU64,
    armed: bool,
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
        // neither the frame nor the calling script waits on the network.
        //
        // Q869's store is reached from there and not from here. The route raises
        // `HandleUndeliverableMessage` when its send fails or its recipient cannot
        // be resolved, and [`ScriptInstantMessage::install`] subscribes the
        // offline worker to that event, so the store runs after the send has been
        // answered and not beside it — the pin's order at 531-549 and 589-600 —
        // and the presence service is asked one question and not two. Handing the
        // message to both was the shape this had, and it lost a message whose send
        // failed under the plain selection and stored one that had been delivered
        // from a remembered region while the presence service then answered
        // nothing.
        //
        // A region with no route keeps Q869's direct hand, because there is no
        // send for the store to wait on and the arm's own [`undeliverable`] asks
        // the presence service the question the route would have answered. A
        // region with neither keeps Q847's counted-and-dropped answer.
        //
        // A refusal by the route is **not** a hand to the store: a full queue is
        // this region's own load and not the grid's verdict on the recipient, as
        // `GridSendError::QueueFull` names, so the message is dropped with its
        // readout and no offline slot is spent on a message the grid never
        // refused.
        undelivered.fetch_add(1, Ordering::AcqRel);
        match grid {
            Some(route) => {
                if let Err(error) = route.send(message) {
                    tracing::warn!(
                        "ferroan-region: instant message: the message for {} did not reach the \
                         grid send and is not stored: {error}",
                        message.to_agent_id
                    );
                }
            }
            None if armed => hand_off(offline_tx, message, false),
            None => {
                tracing::debug!(
                    "ferroan-region: instant message: {} holds no presence here; the grid arm is not \
                     installed and offline messages are not selected, so the message is dropped",
                    message.to_agent_id
                );
            }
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

/// Hand one seat-missed message to the offline worker (Q869).
///
/// `routed` says which of the two feeders the message arrives by, and the worker
/// reads it as [`Queued::Routed`] and not as a flag beside the message: the
/// direct hand is the delivery thread's on a seat miss with no route installed,
/// and the routed one is the grid route's undeliverable hook after a failed send.
/// Both report a full queue on the same bound, because both fill the same queue.
///
/// A full queue is a drop reported on its own bound, as the frame's sink answers
/// a full first queue, and a disconnected one is [`ScriptInstantMessage::close`]'s
/// doing and not a bound. Neither stops the caller, which has already counted the
/// message and posted nothing.
fn hand_off(offline_tx: &SyncSender<Queued>, message: &OutboundMessage, routed: bool) {
    let queued = if routed {
        Queued::Routed(message.clone())
    } else {
        Queued::Message(message.clone())
    };
    match offline_tx.try_send(queued) {
        Ok(()) | Err(TrySendError::Disconnected(_)) => {}
        Err(TrySendError::Full(_)) => {
            let bound = u64::try_from(INSTANT_MESSAGE_OFFLINE_QUEUE).unwrap_or(u64::MAX);
            drop_bound(
                SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE,
                Kind::Hard,
                bound,
                bound.saturating_add(1),
                "script instant message offline",
            );
        }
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

/// The offline worker's one message on the path with **no route installed**
/// (Q869): is the recipient confirmed undeliverable, and then the store and the
/// sender's notice. A region with a route reaches the same work through
/// [`undeliverable_routed`], which the route's own answers spare the two questions
/// asked here.
///
/// The confirmation is what Q869 was missing. A local seat miss says only that no
/// presence holds the recipient *here*; the pin reaches `HandleUndeliverableMessage`
/// from arm 2 alone, at 544-549 where `GetAgents` answered no row with a region of
/// its own, and a recipient it does find is sent over the grid and answered
/// `result(true)` at 578 without the event ever being raised. Storing on the seat
/// miss alone put an online recipient's message in the offline database and spent
/// one of their limited slots on it.
///
/// The hypergrid selection answers before all of this (Q869's review-fix
/// round). `HGMessageTransferModule.SendInstantMessage` (125-204) decides the
/// recipient's grid at 173 and raises the undeliverable event at 199-200 only
/// after a **failed** send to a local-grid user; even a failed send to a foreign
/// user produces zero stores. With no route installed nothing has been sent for
/// any recipient, so the routing outcome is unknown for every one of them —
/// foreign or not — and the store, the lookup and the notice are all left
/// untouched rather than spending a local offline slot on a message a home grid
/// may have been routing. `startup.rs` cannot produce that shape: it builds the
/// route wherever the key names either transfer module, so this early return is
/// the arm on its own and not a region's behavior. The ordinary module's behavior
/// below is unchanged.
///
/// Public so a test can drive one undeliverable event through the production
/// handler rather than rebuild the notice it should have sent; the notice's
/// delivery target is read off the seated sender's feed in
/// `tests/offline_message.rs`.
pub fn undeliverable(arm: &OfflineArm, frame: &TerrainFrame, message: &OutboundMessage) {
    // The hypergrid selection first, because the pin's HG module raises the
    // event only after a failed send to a local-grid user (199-200) and nothing
    // has been sent for: the routing outcome is unknown for every recipient, so
    // nothing below runs — no gate, no lookup, no store, no notice.
    if arm.hypergrid {
        tracing::debug!(
            "ferroan-region: offline message: {} holds no presence here and the region runs \
             HGMessageTransferModule, whose 199-200 raises the offline event only after a failed \
             send to a local-grid user; no send was made and nothing is stored",
            message.to_agent_id
        );
        return;
    }
    // 208-222 first, so a dialog the module does not hold costs no lookup. The
    // pin runs its lookup at 519 before these gates and spends one `GetAgents` on
    // a message it then refuses at 208-215; nothing observable differs and the
    // cost does, so the order is the port's and not the pin's.
    if !arm.store.holds(message.dialog) {
        tracing::debug!(
            "ferroan-region: offline message: dialog {} is not stored",
            message.dialog
        );
        return;
    }
    if online_elsewhere(arm, message.to_agent_id) {
        tracing::debug!(
            "ferroan-region: offline message: {} is online in another region, so the grid arm's \
             outcome is unknown and nothing is stored",
            message.to_agent_id
        );
        return;
    }
    store_undelivered(&arm.store, frame, message);
}

/// The same event as [`undeliverable`], raised by the grid route's undeliverable
/// hook after a send that failed or a recipient the route could not resolve.
///
/// Both questions [`undeliverable`] asks have already been answered by the route,
/// so neither is asked again here. The locality read is `deliver`'s: a foreigner's
/// failed forward answers `result(false)` at `HGMessageTransferModule.cs` 201 and
/// raises nothing, so a message reaching this function under the hypergrid
/// selection is a **local** recipient's failed send, which 199-200 raises for. The
/// presence lookup is `locate`'s: the event is raised at 547 when the service
/// holds no row with a region of its own, and a recipient it does find is sent for
/// and answered at 578 with no event. What is left of the pin's third arm is
/// therefore its gates and its work and nothing before them — the five dialogs at
/// 208-215, the group gate at 217-222, `StoreMessage` and the sender's notice at
/// 227-240 — which is the order the pin runs them in, after the send.
///
/// A dialog the module does not hold still costs no socket, and the store and the
/// notice are [`store_undelivered`]'s, shared with the other path so the two
/// cannot drift.
fn undeliverable_routed(arm: &OfflineArm, frame: &TerrainFrame, message: &OutboundMessage) {
    // 208-222, as on the other path. The pin runs its gates inside
    // `UndeliveredMessage` 208-222 and so does this, and neither runs the lookup
    // that would repeat the route's `locate`.
    if !arm.store.holds(message.dialog) {
        tracing::debug!(
            "ferroan-region: offline message: dialog {} is not stored after the send",
            message.dialog
        );
        return;
    }
    store_undelivered(&arm.store, frame, message);
}

/// `MessageTransferModule.cs` 519-549 as one question: does the presence service
/// hold the recipient in a region of its own?
///
/// `true` is the pin's `upd != null` — a row whose `RegionID` is not
/// `UUID.Zero`, which `PresenceClient`'s row leaves nil when the field is absent
/// or does not parse — whose message goes over the grid. `false` is the
/// `upd == null` at 544-549 that raises
/// the undeliverable event, and it covers every answer the pin's lookup can give
/// but that one: a null reply (`PresenceServicesConnector.cs` 322-326), an empty
/// array after a caught exception (328-362), a `null` or `Failure` result, and a
/// row holding no region. [`PresenceClient::get_agents`] collapses those the same
/// way and no differently, so the two agree on which messages are confirmed
/// undeliverable.
fn online_elsewhere(arm: &OfflineArm, recipient: Uuid) -> bool {
    let users = [recipient.to_string()];
    let Some(rows) = arm.runtime.block_on(arm.presence.get_agents(&users)) else {
        // 322-326: the reply arrived and held nothing, which is the pin's `null`
        // and not a lookup that failed.
        return false;
    };
    rows.iter().any(|row| !row.region_id.is_nil())
}

/// The pin's third arm (Q869): `HandleUndeliverableMessage`
/// (`MessageTransferModule.cs` 186-205) raising `OnUndeliveredMessage`, which
/// `OfflineIMRegionModule.RegionLoaded` 109 subscribed to
/// `UndeliveredMessage` 206-241.
///
/// [`undeliverable`] has answered the gates and the recipient's presence already,
/// so this is the store and the notice and nothing before them.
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
fn store_undelivered(offline: &OfflineMessages, frame: &TerrainFrame, message: &OutboundMessage) {
    // 208-225 once more: [`undeliverable`] answered these before the lookup and
    // the store answers them itself, so a dialog the module does not hold reaches
    // no socket whatever the lookup said and sends no notice whatever the store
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
    // run in a test — [`hand_off`]'s answer on the second queue (Q869), which
    // fills the same way a parked store call fills it and reports on an id of
    // its own, and [`finds_a_client`]'s three answers, whose child and absent
    // rows the running region cannot seat at all, for the reason
    // `tests/offline_message.rs` gives under "What this test cannot witness".
    // `the_running_region_delivers_a_scripts_message` in
    // `tests/instant_message_door.rs` is the proof the row asks for.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{
        DoorSink, INSTANT_MESSAGE_OFFLINE_QUEUE, INSTANT_MESSAGE_QUEUE, Queued, finds_a_client,
        hand_off,
    };
    use ferroan_diag::{SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE, SCRIPT_INSTANT_MESSAGE_QUEUE};
    use ferroan_scene::instant_message::{DoorError, InstantMessageDoor, OutboundMessage};
    use std::sync::Mutex;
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

    /// The readout the two drop tests measure, held across each of their windows.
    ///
    /// Both meters are process-global and libtest runs tests in parallel threads,
    /// so a test that asserts a step on one of them has to be the only thing
    /// moving it while it measures. Without this the sibling test's own drop on
    /// `script.instant-message-queue` lands inside the second queue's window and
    /// the assertion that the first queue did not move reads a step it did not
    /// cause — which is exactly how this was found: the first full debug run of
    /// the suite answered 1632 passed and this test FAILED, on the second of its
    /// two assertions and not the first.
    ///
    /// The lock is enough, and that is measured rather than assumed. `DoorSink`
    /// is built here and by [`ScriptInstantMessage::install`], and the one test in
    /// this binary that calls `stage_environment` for real — `startup.rs` 5085 —
    /// installs the door and sends no message through it, so the sibling is the
    /// only other mover of the first meter and nothing else moves the second.
    /// Poisoning is not a failure here: a test that panicked has already reported
    /// itself, and the other one still has to run and say what it saw.
    static DROP_READOUT: Mutex<()> = Mutex::new(());

    /// One bound's drop counter, the way the give drive's refusal counters are
    /// read: the counter is process-global and the tests share it, so what is
    /// asserted is the step and not the total, and a test that asserts one takes
    /// [`DROP_READOUT`] first.
    fn drops(id: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"drop\"}} ");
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
        // The readout is shared with the second queue's test and both measure a
        // step on this meter, so one of them holds it at a time. See
        // [`DROP_READOUT`].
        let _readout = DROP_READOUT.lock().unwrap_or_else(|p| p.into_inner());
        // `_rx` holds the receiving end open for the length of the test; the
        // queue is filled through the sink's own `try_send`, the path the
        // frame's handler takes, so nothing here can block.
        let (tx, _rx) = sync_channel::<Queued>(INSTANT_MESSAGE_QUEUE);
        let sink = DoorSink { tx };
        for _ in 0..INSTANT_MESSAGE_QUEUE {
            assert!(sink.send(&message()).is_ok());
        }
        let before = drops(SCRIPT_INSTANT_MESSAGE_QUEUE);
        assert_eq!(
            sink.send(&message()),
            Ok(()),
            "the refusal is reported and not returned as a bound error"
        );
        assert_eq!(
            drops(SCRIPT_INSTANT_MESSAGE_QUEUE),
            before + 1,
            "the drop reports `script.instant-message-queue`"
        );
    }

    /// [`hand_off`] on a full second queue (Q869): the message is dropped, the
    /// bound is reported on **its own** id, and the caller is not stopped over it.
    ///
    /// The second queue fills the way the running region fills it. The offline
    /// worker parks inside `undeliverable`'s store call, which has no shorter
    /// deadline than the 30 seconds `WebUtil.cs` 297 gives the pin's own POST, so
    /// nothing drains the queue and every hand-off after its depth finds it full —
    /// which is what [`DoorSink::send`]'s test cannot say, that the two bounds are
    /// separate and a readout has to tell them apart. Filling to the const and no
    /// further also pins the const: a queue deeper than `INSTANT_MESSAGE_OFFLINE_QUEUE`
    /// would take the last send and leave this test with no report to read.
    #[test]
    fn a_full_offline_queue_drops_the_message_and_reports_its_own_bound() {
        // Held across the whole window, because the second assertion is that the
        // *first* queue's meter did not move and a step taken by the sibling test
        // inside this window would read as this drop having moved it. See
        // [`DROP_READOUT`].
        let _readout = DROP_READOUT.lock().unwrap_or_else(|p| p.into_inner());
        // `_rx` is held open and never read, which is the parked worker: the store
        // call inside it does not return for the length of the test.
        let (tx, _rx) = sync_channel::<Queued>(INSTANT_MESSAGE_OFFLINE_QUEUE);
        for _ in 0..INSTANT_MESSAGE_OFFLINE_QUEUE {
            hand_off(&tx, &message(), false);
        }
        let offline = drops(SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE);
        let first = drops(SCRIPT_INSTANT_MESSAGE_QUEUE);

        hand_off(&tx, &message(), false);

        assert_eq!(
            drops(SCRIPT_INSTANT_MESSAGE_OFFLINE_QUEUE),
            offline + 1,
            "the overflow reports `script.instant-message-offline-queue`"
        );
        assert_eq!(
            drops(SCRIPT_INSTANT_MESSAGE_QUEUE),
            first,
            "and not the first queue's id: one message was dropped on one of two \
             bounds and the readout has to name the one that dropped it"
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
