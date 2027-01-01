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
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/InstantMessageModule.cs
//   Source/OpenSim.Region.Framework/Scenes/EventManager.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Both source files carry the file header above, unchanged and identical to
// each other. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's one dispatch point for an incoming instant message (Q868).
//!
//! `MessageTransferModule.processXMLRPCGridInstantMessage` 402-411 at Pin10
//! `7dbaf74dd6` does not deliver anything. For every scene whose
//! `GetScenePresence` returns a recipient that is not a child it raises
//! `scene.EventManager.TriggerIncomingInstantMessage(gim)`, and the loop
//! carries no `break`, so a recipient seated twice is raised on twice. What the
//! raise *does* is decided by whoever subscribed: `EventManager.cs` 409-410
//! declares `OnIncomingInstantMessage`, 2125-2144 triggers it, and 2130-2141
//! invokes every subscription in turn, catching what one throws and logging
//! "Delegate for TriggerIncomingInstantMessage failed - continuing." so one
//! subscriber's failure reaches neither the next subscription nor the caller.
//!
//! This module is that event and nothing more. [`Dispatch`] holds the
//! subscriptions and [`Dispatch::trigger`] is the raise; it knows no dialog,
//! sends no packet and answers no caller. The reply the sending region reads is
//! the presence search's (`InboundReport::success`) and is decided before the
//! first raise, so a message nobody takes still answers `"TRUE"`.
//!
//! Subscriptions at this pin. `InstantMessageModule.RegionLoaded` 96 subscribes
//! the text subscriber, and [`TextSubscriber`] below is the subscription whose
//! body is `OnInstantMessage` 141-190 — the five-dialog switch at 146-156 and
//! both edits with it — so the filter lives in the subscription and not in the
//! handler. `InventoryTransferModule.cs` 78 and `LureModule.cs` 69-70 subscribe
//! the other two this tree builds, and [`crate::grid_arms`] is the pair: Q907
//! ported the inventory arm's four answer dialogs (507-512), the lure arm's
//! three invitations (203-213) and the arm's two offer cases (429-506), the last
//! of which [`crate::offer_drive`]'s worker finishes after the raise. No dialog
//! the text subscriber passes is one either of them takes, so an incoming
//! message no built subscription took leaves one warning line carrying its
//! dialog number (`crate::grid_instant_message`).
//! `GroupsMessagingModule.cs` 170 and `CallingCardModule.cs` 71 subscribe in
//! optional modules this tree does not load, and `OnUnhandledInstantMessage`
//! 411 — the raise 412-422 makes when no scene held a recipient — has no
//! subscriber anywhere in the pin's tree.
//!
//! The dispatch point is the region's and not the frame's. The pin raises it
//! from the XML-RPC thread on the scene's own `EventManager`, and Ferroan's
//! frame owns its scene on its own thread, so a raise from the HTTP server's
//! task would have to be posted to the frame and the subscriber would then post
//! again. Raising where the pin raises keeps one post per message, which is
//! [`TextSubscriber`]'s delivery and no more.
//!
//! [`Admission`] is the bound Q868's finding 6 asked for on that post and on the
//! presence read that precedes it. A per-body byte limit leaves the number of
//! outstanding frame requests unrestricted, and both reach the frame's
//! unbounded request channel, so a slot is held from the post until the frame
//! consumes it and saturation is reported under `im.grid-inflight` rather than
//! left to grow the channel.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_diag::{IM_GRID_INFLIGHT, Kind, refuse};
use ferroan_scene::FramePermit;
use ferroan_scene::TerrainFrame;
use ferroan_scene::instant_message::{OutboundMessage, viewer_message};

use crate::instant_message::{GridInstantMessage, on_incoming};

/// The target every line in this module carries.
pub const TARGET: &str = "ferroan::incoming-instant-message";

/// Deliveries and presence reads one inbound grid message handler may have
/// outstanding at the frame at once (`im.grid-inflight`, Q868).
///
/// Ferroan's own number, as `im.grid-inbound-body` is: the pin raises the event
/// on the scene's own thread and its `EventManager` holds one subscription list
/// with no queue, so it has no backlog to bound. 256 is the depth
/// `ferroan_scene::SCENE_INBOUND` gives the frame's own bounded inbound channel
/// and for the same reason — a frame that runs at its own tick clears this in
/// well under a second, so a handler still holding all of them is behind a frame
/// that is not running, and refusing there tells the sending region to look the
/// recipient up again rather than queue behind it.
pub const GRID_INFLIGHT: usize = 256;

/// What one subscription did with the message it was handed.
///
/// The pin has no answer for this: `EventManager.cs` 2130-2141 invokes a
/// subscription and reads nothing back, and one that throws is caught and logged
/// there. [`Outcome::Refused`] is a subscription's own filter having returned —
/// `InstantMessageModule.OnInstantMessage` 146-156's `default: return;` — and
/// not a failure, so it is not the case the pin logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The subscription took the message and its delivery entered the frame.
    Taken,
    /// The subscription took the message and no delivery entered the frame:
    /// either the region holds no frame to post to, or the frame would not take
    /// the post, or the slot the delivery was handed had already gone. The pin
    /// has no answer for this — `EventManager.cs` 2130-2141 invokes a
    /// subscription and reads nothing back — so what it decides is the handler's
    /// reply and not the raise, and `grid_instant_message` turns it into
    /// `FALSE` (Q868's finding 6).
    Undelivered,
    /// The subscription took the message and its delivery is not this raise's to
    /// answer (Q907). Two shapes reach it and both are the pin's own. The first is
    /// an offer the arm handed to a region-side worker: `InventoryTransferModule`
    /// 445, 457, 483 and 491 read the recipient's copy through the inventory
    /// service, which is I/O the frame thread does none of and which
    /// [`Subscriber::receive`] may not wait for, so the read, the bulk update and
    /// the post all happen after this raise has answered, under
    /// `im.grid-offer-jobs`. The second is one of the pin's own silent returns
    /// inside that read — 431's short bucket, 436's link, 447-448's null folder
    /// and 459-460's null item — where the case took the message and posted
    /// nothing at all, and will post nothing later.
    ///
    /// What the two have in common is that the raise is over and the reply is
    /// already written: 402-411 set `successful` from the presence search and 409
    /// answers from it, so the pin tells the sending region `TRUE` whatever the
    /// arm decided, and [`Triggered::owed`] is what keeps
    /// [`crate::grid_instant_message`]'s `FALSE` branch — which exists for a
    /// message the region accepted and dropped — from firing on either.
    Owed,
    /// The subscription's own filter refused this message and edited nothing.
    Refused,
}

/// One subscription of [`Dispatch`], the shape `EventManager.cs` 2130's
/// `GetInvocationList()` walks.
///
/// A subscription carries no name: the pin's invocation list is a list of
/// delegates and `EventManager.cs` 2136-2140 logs the failure without one.
pub trait Subscriber: Send + Sync + 'static {
    /// One raise of the event, which is `d(message)` at `EventManager.cs` 2131.
    /// `message` is the `GridInstantMessage` 386-399 built and is `&mut` because
    /// the pin's subscription edits it in place: 158-159 clears `offline` and
    /// 162-163 fills a zero `timestamp`.
    ///
    /// A subscription that panics takes the rest of the list with it. The loop at
    /// [`Dispatch::trigger`] carries no `catch_unwind`, so the panic leaves the
    /// raise whole: the subscriptions behind it are not invoked and the handler
    /// unwinds before it builds a reply. The pin does not do that —
    /// `EventManager.cs` 2136-2140 catches, logs and walks on to the next
    /// delegate — and the divergence is recorded in
    /// `crates/ferroan-region/entries/grid-instant-message-q868.md` rather than
    /// left to be found.
    ///
    /// So nothing in a `receive` may panic on a message from outside, and that is
    /// the subscription's contract and Q907's two inherit it. The workspace's
    /// denial of `panic`, `unwrap_used` and `expect` at `Cargo.toml` 38-44 holds
    /// the hand-written ones and not an overflow or an index, so the lint is a
    /// backstop and not the proof.
    ///
    /// `slot` is the message's own place at the frame, which the handler took
    /// before it asked the presence question and which travels inside it (Q868's
    /// ruling 2). A subscription that posts takes it out of the slot and gives
    /// the frame its ownership; one that refuses leaves it where it is, so the
    /// subscription behind it can still use it and the handler's own bound holds
    /// the message rather than the raise. One that answers [`Outcome::Owed`]
    /// takes it out as well and hands it to whatever owes the delivery — in
    /// Q907's case a worker's queue, which carries it through the service read
    /// and the bulk update and gives it to the frame with the post — and a
    /// subscription that owes nothing, one of `InventoryTransferModule`
    /// 429-471's silent returns, takes it out and drops it, which is the same
    /// freeing the raise would have done. A slot that no subscription takes is
    /// dropped when the raise ends, which frees it: the round trip it stood for
    /// is over.
    ///
    /// The answer is a boxed future and not an `Outcome`, because a subscription
    /// has to cross into the frame to answer and the frame's reads are not
    /// synchronous here: Q942's first finding mounts
    /// [`crate::group_notice_delivery::GroupNoticeSubscriber`], whose 745 root
    /// read is a `TerrainFrame` request. The pin's delegate is a synchronous call,
    /// but what it is called **on** is not — `processXMLRPCGridInstantMessage`
    /// runs on the client stack's async packet queue (`LLClientView.cs` 786 and
    /// 801 over the engine 555 builds) — and the three other seams in this crate
    /// that cross into the frame (`ActiveRoots::is_root`, `Presence::get_agents`
    /// and `EstateAsk::parent_estate`) answer the same way. A subscription that
    /// never awaits still allocates one box per raise, which is not a new class
    /// of cost on this path: [`TextSubscriber`]'s own delivery boxes the viewer
    /// message it posts.
    fn receive<'a>(
        &'a self,
        message: &'a mut GridInstantMessage,
        slot: &'a mut Option<FramePermit>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;
}

/// What one [`Dispatch::trigger`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triggered {
    /// How many subscriptions were invoked. The pin invokes every one for every
    /// raise and filters inside each, so this is the length of the subscription
    /// list and not a count of messages taken.
    pub invoked: usize,
    /// Whether any subscription took the message. False with `invoked` above
    /// zero means every subscription's own filter refused it; false with
    /// `invoked` zero means none is built.
    pub taken: bool,
    /// Whether any subscription that took the message got its delivery into the
    /// frame (Q868's finding 6). False with `taken` true is a message the region
    /// accepted and did not hand over, which the handler answers `FALSE` for and
    /// not with the presence search's answer; false with `taken` false is the
    /// Q907 case and the presence answer stands.
    pub delivered: bool,
    /// Whether any subscription took the message and left its delivery to
    /// something after this raise (`Outcome::Owed`, Q907): an offer a region-side
    /// worker owes the recipient, or one of `InventoryTransferModule` 429-471's
    /// own silent returns. True with `taken` true is not a failure and not a
    /// delivery, and the handler's `FALSE` branch has to read it as neither, or
    /// the pin's `TRUE` at 409 would be answered with a `FALSE` for every offer
    /// the grid sent.
    pub owed: bool,
}

/// The region's subscriptions to an incoming instant message, built once at
/// startup the way `InstantMessageModule.RegionLoaded` 81-96 subscribes once
/// per scene, and cloned per request by the router's state.
#[derive(Default)]
pub struct Dispatch {
    subscribers: Vec<Arc<dyn Subscriber>>,
}

impl Dispatch {
    /// An empty dispatch point: every raise finds no subscription, which is the
    /// pin's `handlerIncomingInstantMessage != null` at 2128 being false.
    pub fn new() -> Self {
        Self::default()
    }

    /// Subscribe, the way 96's `+=` does. A second subscription of the same
    /// subscriber is two invocations, as the pin's invocation list would hold.
    pub fn subscribe(&mut self, subscriber: Arc<dyn Subscriber>) {
        self.subscribers.push(subscriber);
    }

    /// How many subscriptions are built.
    pub fn subscribers(&self) -> usize {
        self.subscribers.len()
    }

    /// `EventManager.TriggerIncomingInstantMessage` (`EventManager.cs`
    /// 2125-2144) for one message: every subscription in turn, in the order it
    /// was subscribed, and whether any took it. The subscription list and its
    /// order are the pin's; the catch at 2136-2140 is not reproduced, and
    /// [`Subscriber::receive`] records why.
    ///
    /// The raise happens whether or not anything is subscribed. The pin raises
    /// on the scene's event manager and the list may be empty, and the caller's
    /// reply is the presence search's either way.
    ///
    /// `slot` is the message's one place at the frame (Q868's ruling 2). One
    /// message holds one slot however many subscriptions the list carries, and
    /// the first that takes the message and has somewhere to post takes it; a
    /// subscription behind it that also would post finds the slot gone and
    /// answers [`Outcome::Undelivered`].
    ///
    /// Four subscriptions are built today. `Handler::new` builds the text one,
    /// the inventory arm's answers and the lure arm's invitations, all three
    /// through [`deliver_untouched`] and the slot with them, and the group notice
    /// one Q942's first finding mounts while the connector is registered, whose
    /// delivery rides Q754's `Delivery` seam and the region's delivery budget and
    /// **not** this message's slot: 745's root read and 524's are the same read
    /// and neither carries a slot, so `im.grid-inflight` counts the presence
    /// question and not the group arm's own read. The inventory arm's two offers
    /// hand theirs to a region-side worker instead, which is where
    /// `im.grid-offer-jobs` belongs and not here: one offer holds one
    /// `im.grid-inflight` slot from the presence read to the frame's application
    /// of it, straddling the service read and the bulk update, and the queue in
    /// front of the worker is bounded on its own.
    ///
    /// The raise is awaited and runs on the handler's own task, one subscription
    /// after another in the order it was subscribed, so a subscription that holds
    /// the frame's answer holds the request and not a thread.
    pub async fn trigger(
        &self,
        message: &mut GridInstantMessage,
        mut slot: Option<FramePermit>,
    ) -> Triggered {
        let mut taken = false;
        let mut delivered = false;
        let mut owed = false;
        for subscriber in &self.subscribers {
            match subscriber.receive(message, &mut slot).await {
                Outcome::Taken => {
                    taken = true;
                    delivered = true;
                }
                Outcome::Undelivered => taken = true,
                Outcome::Owed => {
                    taken = true;
                    owed = true;
                }
                Outcome::Refused => {}
            }
        }
        Triggered {
            invoked: self.subscribers.len(),
            taken,
            delivered,
            owed,
        }
    }
}

/// The deliveries and presence reads an inbound grid message handler holds at
/// the frame, bounded by [`GRID_INFLIGHT`] and reported under
/// `im.grid-inflight`.
///
/// A slot goes back where the work it stands for is consumed and not where the
/// work is asked for: [`Admission::admit`] hands out a [`FramePermit`], the
/// handler posts it to the frame inside the presence question it is about to ask
/// (Q868's ruling 2), the frame answers it with the rows and the slot together,
/// and the delivery the rows earned posts the same slot back. The bound therefore
/// counts the requests this handler has outstanding and not the requests the HTTP
/// server has accepted, and one message holds one slot from the presence question
/// to the delivery — never two, and never one that the HTTP side let go of while
/// the frame was still working on it.
///
/// No path leaves a slot held. A frame that stopped refuses the post and drops
/// the request it built, which drops that permit; [`TerrainFrame::stop`] drops
/// the requests already queued without an answer, which drops their permits with
/// them; a caller that stops waiting drops the answer, and the frame's send into
/// the closed channel drops the value it carried and the slot with it; and a
/// message no subscription took drops its slot when the raise ends.
#[derive(Debug)]
pub struct Admission {
    counter: Arc<AtomicUsize>,
    limit: usize,
}

impl Admission {
    pub fn new() -> Self {
        Self {
            counter: Arc::new(AtomicUsize::new(0)),
            limit: GRID_INFLIGHT,
        }
    }

    /// The bound, for the readout and for a line that says what was refused.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// How many slots are held now.
    pub fn outstanding(&self) -> usize {
        self.counter.load(Ordering::Acquire)
    }

    /// Take one slot, reporting the saturation under `im.grid-inflight` and
    /// answering `None` when the bound is already reached.
    ///
    /// The report carries the bound and one past it, the shape every other
    /// refusal in this tree uses, so a readout says the handler was holding
    /// [`GRID_INFLIGHT`] and was asked for another. A refusal puts its slot back
    /// before it reports, so a request the bound turned away holds nothing.
    pub fn admit(&self) -> Option<FramePermit> {
        let held = self.counter.fetch_add(1, Ordering::AcqRel);
        if held >= self.limit {
            self.counter.fetch_sub(1, Ordering::AcqRel);
            refuse(
                IM_GRID_INFLIGHT,
                Kind::Hard,
                self.limit as u64,
                (held + 1) as u64,
                "grid-instant-message",
            );
            return None;
        }
        Some(FramePermit::new(Arc::clone(&self.counter)))
    }
}

impl Default for Admission {
    fn default() -> Self {
        Self::new()
    }
}

/// The text subscriber: `InstantMessageModule.OnInstantMessage` 141-190 at
/// Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, which
/// `OnGridInstantMessage` 196-204 calls with a null client and which
/// `RegionLoaded` 96 subscribes to the scene's event.
///
/// The switch at 146-156 belongs to this subscription and to nothing else, which
/// is what Q868's finding 3 asked for: [`crate::instant_message::on_incoming`] is
/// the pin's 141-190 and this is the thing that calls it, so the handler reaches
/// the message only through the event. The two edits 158-163 makes run inside
/// that one function, which the fixture replay and this subscription call alike,
/// so a recording cannot drift from what ships.
///
/// `frame` is `None` for a region whose scene has not loaded. The pin's
/// subscription is per scene and a scene with no frame has no client to send
/// to, so the filter still runs and the edits still happen — 162-163 fills the
/// timestamp on the message the pin holds — and only the post is skipped.
///
/// The subscription `InstantMessageModule.RegionLoaded` 81-96 folds off when the
/// scene holds no message-transfer module is this one not being subscribed at
/// all, which [`crate::config::Messaging::text_subscriber`] decides at startup.
///
/// The subscription holds no bound of its own (Q868's ruling 2). The handler
/// took the message's slot before it asked the presence question and the slot
/// arrives here inside the raise, so a delivery is posted with the place the
/// message already holds and not with a second one the subscription has to ask
/// for — which is what left a window for another request to take between the
/// presence read answering and the post being made.
pub struct TextSubscriber {
    frame: Option<Arc<TerrainFrame>>,
}

impl TextSubscriber {
    pub fn new(frame: Option<Arc<TerrainFrame>>) -> Self {
        Self { frame }
    }
}

impl Subscriber for TextSubscriber {
    fn receive<'a>(
        &'a self,
        message: &'a mut GridInstantMessage,
        slot: &'a mut Option<FramePermit>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
        Box::pin(async move {
            // 141-190, and `default: return;` at 155 is the subscription's own
            // refusal: the message reached the event and nothing took it. The slot
            // is left where it is, for the subscription behind this one and for the
            // handler's bound to drop.
            let incoming = on_incoming(message, unix_seconds());
            if !incoming.passed {
                return Outcome::Refused;
            }
            // 165-188's `SendInstantMessage`. The client is null on this path, so
            // the callback at 168-169 answers immediately and no `BusyAutoResponse`
            // goes back to the sending region. A region with no frame has no client
            // to send to, so the filter still ran and the edits still happened and
            // no delivery can follow. That is [`Outcome::Undelivered`] and not
            // [`Outcome::Taken`], because `Taken` is the subscription having got its
            // delivery into the frame and this is the one case in which it cannot.
            // The handler never raises on one — its `scenes` answers an empty list,
            // so 402-411's loop raises on nothing and `report.raises()` is zero — so
            // no reply turns on this arm and it answers the variant that says what
            // happened rather than the one its own documentation denies.
            let Some(frame) = self.frame.as_ref() else {
                return Outcome::Undelivered;
            };
            deliver(
                frame,
                message,
                incoming.offline,
                incoming.timestamp,
                slot.take(),
            )
        })
    }
}

/// `GridInstantMessage` as the [`OutboundMessage`] the delivery seam takes.
///
/// One type at the pin and two here. `GridInstantMessage.cs` 35-48 is
/// [`crate::instant_message`]'s, and the argument `LLClientView.SendInstantMessage`
/// takes is `ferroan_scene::instant_message::OutboundMessage`; the thirteen fields
/// agree name for name and this is the whole of the crossing.
///
/// [`TextSubscriber`] does not use it. 158-163's two edits are that subscription's
/// own and it posts `Incoming`'s `offline` and `timestamp` rather than the
/// message's — the same two values today, since `on_incoming` writes the stamp it
/// reports back into the message, but the subscription's answer and not the
/// message's is what 165-188 sends. [`crate::group_notice_delivery::GroupNoticeSubscriber`]
/// has no edits of its own: 748 hands `msg` on unedited and case 11a records
/// `sent_is_the_same_object=1`, so its outbound is the message as the event holds
/// it after every subscription ahead of it in the list has had its turn.
pub fn outbound(message: &GridInstantMessage) -> OutboundMessage {
    OutboundMessage {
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

/// `LLClientView.SendInstantMessage` over the message the subscription left,
/// which is the pin's `im` after 141-190.
///
/// The post answers nothing and the caller does not wait on it, which is what
/// makes this safe from a task that is not the frame loop.
///
/// `permit` is the message's own slot, posted here and owned by the frame from
/// then: the frame consumes the request by dropping it, which drops the permit,
/// and a frame that refuses the post drops the request it built, which drops it
/// there (Q868's finding 6). Neither is a warning that calls the message posted,
/// and both answer [`Outcome::Undelivered`] so the handler turns the reply into
/// `FALSE` — the sending region is told the text did not arrive and looks the
/// recipient up again, which is what `MessageTransferModule.cs` 425-429's own
/// catch does for a request it could not finish.
fn deliver(
    frame: &Arc<TerrainFrame>,
    message: &GridInstantMessage,
    offline: u8,
    timestamp: u32,
    permit: Option<FramePermit>,
) -> Outcome {
    let Some(permit) = permit else {
        // The message reached a subscription that would post and the slot was
        // gone: another subscription took it, or the handler's raise is being
        // driven somewhere that did not carry one. Nothing is posted and the
        // sender is told so.
        tracing::warn!(
            target: TARGET,
            "A grid instant message to {} was not posted: the message carried no slot at the frame",
            message.to_agent_id
        );
        return Outcome::Undelivered;
    };
    let mut outbound = outbound(message);
    outbound.offline = offline;
    outbound.timestamp = timestamp;
    if let Err(error) = frame.send_instant_message_inbound(
        message.to_agent_id,
        Box::new(viewer_message(&outbound)),
        permit,
    ) {
        // The frame refused the post and dropped it, so `permit` went with it
        // and this caller holds no slot; the warning is the only record left,
        // and the sender is told the text did not arrive.
        tracing::warn!(
            target: TARGET,
            "A grid instant message to {} was not posted to the frame: {error}",
            message.to_agent_id
        );
        return Outcome::Undelivered;
    }
    Outcome::Taken
}

/// One grid inventory offer's delivery, with the bulk update 451 or 461 owes it
/// ahead of it (Q907).
///
/// This is [`deliver`] over a message the arm rewrote, posted through
/// [`TerrainFrame::offer_delivered`] rather than
/// [`TerrainFrame::send_instant_message_inbound`] so that the update and the
/// offer are one request applied in that order on the frame thread: the pin
/// writes 451's or 461's `SendBulkUpdateInventory` to the recipient's own client
/// and then 469's or 504's `SendInstantMessage(im)` to the same client, and a
/// viewer that heard the offer before the copy arrived would be told of an item
/// it cannot see. `update` is `None` when the read answered nothing the pin would
/// send, which is `TaskInventoryOffered`'s null branch at 485-486 and 493-495:
/// the bulk update is skipped and 504 still posts.
///
/// The reply is the presence search's either way. `message` is the arm's copy,
/// bucket and all, and 402-411 and 409 give `TRUE` whatever the arm decided, so
/// an `Err` here is the same `FALSE` [`deliver`] answers for — the frame refused
/// the post and dropped it, `permit` went with it, and the sending region is told
/// to look the recipient up again.
pub(crate) fn deliver_offer(
    frame: &Arc<TerrainFrame>,
    message: &GridInstantMessage,
    update: Option<ferroan_scene::inventory_transfer::OfferUpdate>,
    permit: Option<FramePermit>,
) -> Outcome {
    let Some(permit) = permit else {
        tracing::warn!(
            target: TARGET,
            "An inventory offer to {} was not posted: the message carried no slot at the frame",
            message.to_agent_id
        );
        return Outcome::Undelivered;
    };
    let outbound = outbound(message);
    if let Err(error) = frame.offer_delivered(
        message.to_agent_id,
        update,
        Box::new(viewer_message(&outbound)),
        Some(permit),
    ) {
        tracing::warn!(
            target: TARGET,
            "An inventory offer to {} was not posted to the frame: {error}",
            message.to_agent_id
        );
        return Outcome::Undelivered;
    }
    Outcome::Taken
}

/// [`deliver`] over a message no subscription edited, which is what both
/// subscriptions in [`crate::grid_arms`] hand it. `InventoryTransferModule`
/// 507-512 posts `im` as it arrived and `LureModule` 203-213 forwards `msg`
/// unchanged, so neither edit `InstantMessageModule.OnInstantMessage` makes —
/// `im.offline = 0` at 158-159 and the timestamp fill at 162-163 — runs on them.
/// The text subscription is not skipped for them: where its gate is on, its
/// `receive` calls [`on_incoming`] on every message it is given and the switch
/// at 146-156 answers `passed=false` for these dialogs, returning at 155 before
/// either edit; where the gate is folded off, there is no subscription and no
/// call. The two values the packet carries are therefore the two the wire bound,
/// and a zero timestamp reaches the viewer as a zero.
pub(crate) fn deliver_untouched(
    frame: &Arc<TerrainFrame>,
    message: &GridInstantMessage,
    permit: Option<FramePermit>,
) -> Outcome {
    deliver(frame, message, message.offline, message.timestamp, permit)
}

/// `(uint)Util.UnixTimeSinceEpoch()` (`InstantMessageModule.cs` 163), the C#
/// `uint` truncation of the seconds since the epoch. A clock before 1970 answers
/// 0, which the pin's own fill would then overwrite on the next message.
fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as u32)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{
        Admission, Dispatch, GRID_INFLIGHT, Outcome, Subscriber, TextSubscriber, Triggered,
    };
    use crate::instant_message::GridInstantMessage;
    use ferroan_diag::IM_GRID_INFLIGHT;
    use ferroan_scene::{FramePermit, ObjectGroup, TerrainFrame};
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use uuid::Uuid;

    /// A subscription that writes what it saw, which is what
    /// `EventManager.cs` 2130's invocation list gives a test to walk.
    #[derive(Clone)]
    struct Recorder {
        seen: std::sync::Arc<Mutex<Vec<(u8, u32)>>>,
        outcome: Outcome,
    }

    impl Recorder {
        fn new(outcome: Outcome) -> Self {
            Self {
                seen: std::sync::Arc::new(Mutex::new(Vec::new())),
                outcome,
            }
        }

        fn seen(&self) -> Vec<(u8, u32)> {
            self.seen
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone()
        }
    }

    impl Subscriber for Recorder {
        fn receive<'a>(
            &'a self,
            message: &'a mut GridInstantMessage,
            _slot: &'a mut Option<FramePermit>,
        ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
            Box::pin(async move {
                self.seen
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((message.dialog, message.timestamp));
                self.outcome
            })
        }
    }

    fn message(dialog: u8, timestamp: u32, offline: u8) -> GridInstantMessage {
        GridInstantMessage {
            dialog,
            timestamp,
            offline,
            ..GridInstantMessage::new(Uuid::nil(), Uuid::nil())
        }
    }

    /// `EventManager.cs` 2128 tests the handler for null before it walks the
    /// list, and 2125-2144 raises whether or not anything is subscribed. The
    /// pin's own `m_Scenes[0]` at 421 is the other empty case and it throws into
    /// the catch at 425-429, so the reply is false either way; what this pins is
    /// that an empty list raises nothing and edits nothing.
    #[tokio::test]
    async fn an_empty_dispatch_point_raises_on_nothing() {
        let dispatch = Dispatch::new();
        assert_eq!(dispatch.subscribers(), 0);
        let mut message = message(0, 0, 0);
        let triggered: Triggered = dispatch.trigger(&mut message, None).await;
        assert_eq!(
            triggered,
            Triggered {
                invoked: 0,
                taken: false,
                delivered: false,
                owed: false,
            }
        );
        assert_eq!(
            message.timestamp, 0,
            "nothing was subscribed, so 162-163 did not run"
        );
    }

    /// 2130-2134 walks `GetInvocationList()` and invokes every delegate, so a
    /// subscription added second is invoked second and one that refuses does not
    /// stop the next. `trigger` is the raise and not a search for a handler.
    #[tokio::test]
    async fn every_subscription_is_invoked_and_one_taking_takes_the_raise() {
        let first = Recorder::new(Outcome::Refused);
        let second = Recorder::new(Outcome::Taken);
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(std::sync::Arc::new(first.clone()));
        dispatch.subscribe(std::sync::Arc::new(second.clone()));
        assert_eq!(dispatch.subscribers(), 2);
        let triggered = dispatch.trigger(&mut message(0, 0, 0), None).await;
        assert_eq!(triggered.invoked, 2);
        assert!(triggered.taken, "one subscription took the message");
        assert!(
            triggered.delivered,
            "the one that took it is the one that delivered"
        );
        assert_eq!(first.seen().len(), 1, "the refusing one still ran");
        assert_eq!(second.seen().len(), 1);
    }

    /// Q868's finding 6, at the raise: a subscription that took the message and
    /// got no delivery into the frame is `taken` and not `delivered`, which is
    /// the pair the handler turns into `FALSE`. The pin has no case for it —
    /// `EventManager.cs` 2130-2141 invokes and reads nothing back — so the pair
    /// is Ferroan's and what it decides is the reply and not the raise.
    #[tokio::test]
    async fn a_subscription_that_took_the_message_and_posted_nothing_is_undelivered() {
        for (outcome, taken, delivered) in [
            (Outcome::Taken, true, true),
            (Outcome::Undelivered, true, false),
            (Outcome::Refused, false, false),
        ] {
            let only = Recorder::new(outcome);
            let mut dispatch = Dispatch::new();
            dispatch.subscribe(Arc::new(only.clone()));
            let triggered = dispatch.trigger(&mut message(0, 0, 0), None).await;
            assert_eq!(
                triggered,
                Triggered {
                    invoked: 1,
                    taken,
                    delivered,
                    owed: false,
                },
                "{outcome:?}"
            );
        }
    }

    /// Q907's third answer at the raise. An offer the arm handed to a region-side
    /// worker, and one of `InventoryTransferModule` 429-471's own silent returns,
    /// both took the message and neither posted: `taken` is true, `delivered` is
    /// false and `owed` is what says the second of those is not a failure. The
    /// pair the handler reads is therefore `(true, false, true)` and not the
    /// `(true, false, false)` above, and the difference is the whole of the pin's
    /// `TRUE` at `MessageTransferModule.cs` 409 surviving the port.
    #[tokio::test]
    async fn a_subscription_that_owes_its_delivery_is_reported_owed_and_not_delivered() {
        let only = Recorder::new(Outcome::Owed);
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(only.clone()));
        let triggered = dispatch.trigger(&mut message(0, 0, 0), None).await;
        assert_eq!(
            triggered,
            Triggered {
                invoked: 1,
                taken: true,
                delivered: false,
                owed: true,
            }
        );
        assert_eq!(only.seen().len(), 1, "the subscription ran once");
    }

    /// The slot is the message's one place at the frame and it travels inside the
    /// raise (Q868's ruling 2): the subscription that posts takes it out and gives
    /// the frame its ownership, and one that refuses leaves it for the next. A
    /// raise in which nothing takes it ends with the slot dropped, which frees it
    /// — the round trip it stood for is over and no delivery follows.
    #[tokio::test]
    async fn the_slot_travels_inside_the_raise_and_only_a_posting_subscription_takes_it() {
        let admission = Admission::new();
        // What the frame would hold: a post gives the slot to the request and the
        // request owns it until the frame consumes it, so the test stands in for
        // the frame by keeping what a post took.
        let frame_held: Arc<Mutex<Vec<FramePermit>>> = Arc::new(Mutex::new(Vec::new()));
        let poster = |outcome: Outcome| -> Arc<dyn Subscriber> {
            struct Post {
                outcome: Outcome,
                held: Arc<Mutex<Vec<FramePermit>>>,
            }
            impl Subscriber for Post {
                fn receive<'a>(
                    &'a self,
                    _message: &'a mut GridInstantMessage,
                    slot: &'a mut Option<FramePermit>,
                ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
                    Box::pin(async move {
                        if self.outcome == Outcome::Taken
                            && let Some(permit) = slot.take()
                        {
                            self.held
                                .lock()
                                .unwrap_or_else(|poison| poison.into_inner())
                                .push(permit);
                        }
                        self.outcome
                    })
                }
            }
            Arc::new(Post {
                outcome,
                held: Arc::clone(&frame_held),
            })
        };

        // A subscription that refuses leaves the message's slot where it was, for
        // the one behind it and not for the bound to drop.
        let permit = admission.admit().expect("the bound has room");
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(poster(Outcome::Refused));
        dispatch.subscribe(poster(Outcome::Taken));
        let triggered = dispatch.trigger(&mut message(0, 0, 0), Some(permit)).await;
        assert!(
            triggered.taken && triggered.delivered,
            "the refusing one ran and the one behind it took and delivered"
        );
        // Nothing below is asserted on a local the caller emptied. `trigger` takes
        // the permit by value, so an `is_none` on the option it was handed could
        // not fail whether or not any subscription touched it, and the take is
        // witnessed by the count instead: it reads 1 only while the permit the
        // posting subscription handed over is still alive, where a raise nothing
        // took ends with the permit dropped and the count back at 0.
        assert_eq!(
            admission.outstanding(),
            1,
            "the permit is owned by the frame now and not by this test"
        );
        {
            let held = frame_held
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            assert_eq!(
                held.len(),
                1,
                "and it is the one place the raise handed over"
            );
        }
        frame_held
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clear();
        assert_eq!(admission.outstanding(), 0, "the frame consumed it");

        // A raise nothing took ends with the slot dropped: there is no delivery,
        // the round trip is over, and the bound does not leak.
        let permit = admission.admit().expect("the bound has room");
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(poster(Outcome::Refused));
        let _ = dispatch.trigger(&mut message(0, 0, 0), Some(permit)).await;
        assert_eq!(
            admission.outstanding(),
            0,
            "a raise no subscription took frees the slot when it ends"
        );
    }

    /// Every subscription refusing is the case the warning line in
    /// `crate::grid_instant_message` reports: the raise happened, a recipient was
    /// here, and nothing took it. Q907's two subscriptions are the ones missing
    /// for the dialogs only they take.
    #[tokio::test]
    async fn a_raise_no_subscription_took_is_reported_untaken() {
        let only = Recorder::new(Outcome::Refused);
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(only.clone()));
        let triggered = dispatch.trigger(&mut message(33, 0, 0), None).await;
        assert_eq!(
            triggered,
            Triggered {
                invoked: 1,
                taken: false,
                delivered: false,
                owed: false,
            }
        );
        assert_eq!(only.seen(), vec![(33, 0)], "the message reached it whole");
    }

    /// `InstantMessageModule.OnInstantMessage` 146-156: `GroupInvitation` 3 is
    /// not one of the five, so the subscription returns before either edit and
    /// the message keeps the timestamp and the offline byte the wire gave it.
    #[tokio::test]
    async fn the_text_subscription_refuses_a_dialog_the_viewer_does_not_show() {
        let subscriber = TextSubscriber::new(None);
        let mut message = message(3, 1_700_000_000, 1);
        // A slot this refusal could have taken and did not. Handed `None`, the
        // assertion below would hold of a subscription that dropped the message's
        // place on the way out, which is the one thing it is here to refuse.
        let admission = Admission::new();
        let mut slot = Some(admission.admit().expect("the bound has room"));
        assert_eq!(
            subscriber.receive(&mut message, &mut slot).await,
            Outcome::Refused
        );
        assert!(
            slot.is_some(),
            "a refusal leaves the message's slot where it was, for the subscription \
             behind it and for the handler's bound to drop"
        );
        assert_eq!(
            admission.outstanding(),
            1,
            "and it is still the one this test gave it"
        );
        assert_eq!(message.timestamp, 1_700_000_000, "162 did not run");
        assert_eq!(message.offline, 1, "158-159 needs a client and has none");
    }

    /// The same subscription on one of the five: the filter at 146-156 passed,
    /// 162-163's fill runs on a zero stamp while a carried one stands, and the
    /// offline byte is the wire's on both, because the inbound call passes a null
    /// client (196-204) and 158-159 is `if (client != null)`.
    ///
    /// The outcome is [`Outcome::Undelivered`] and not [`Outcome::Taken`]: there
    /// is no frame, so no delivery entered one, and `Taken` is the variant that
    /// says it did. The handler never raises on a frameless region — its
    /// `scenes` answers an empty list and 402-411's loop raises on nothing — so
    /// no reply turns on this arm and the test decides the subscription's own
    /// answer and its two edits and nothing else.
    #[tokio::test]
    async fn the_text_subscription_takes_one_of_the_five_and_edits_only_the_stamp() {
        let subscriber = TextSubscriber::new(None);
        let mut slot = None;
        let mut filled = message(0, 0, 1);
        assert_eq!(
            subscriber.receive(&mut filled, &mut slot).await,
            Outcome::Undelivered
        );
        assert!(
            filled.timestamp > 1_700_000_000,
            "162-163 filled the zero stamp, and it is {}",
            filled.timestamp
        );
        assert_eq!(filled.offline, 1);

        let mut carried = message(19, 1_700_000_000, 0);
        assert_eq!(
            subscriber.receive(&mut carried, &mut slot).await,
            Outcome::Undelivered
        );
        assert_eq!(
            carried.timestamp, 1_700_000_000,
            "`if (im.timestamp == 0)` at 162 left the carried stamp"
        );
    }

    /// `grid_instant_message::tests::a_saturated_bound_answers_false_without_posting_a_read`
    /// crosses the same bound in another thread, so one read here is that test's
    /// number as often as this one's and would pass with [`Admission::admit`]
    /// reporting nothing at all. A delta is the claim that survives the
    /// concurrency.
    fn limit_refusals(limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// Q868's finding 6: `im.grid-inflight` refuses past its own bound, reports
    /// the refusal under that id so a readout says what was held and what crossed
    /// it, and holds nothing for the request it turned away.
    ///
    /// Ruling 3's fifth case — a full queue — is this bound and not the frame's:
    /// the request channel is unbounded, so the only queue there is is the one
    /// this counter counts, and the refusal is the handler's `admit` answering
    /// `FALSE` before it asks the presence question.
    #[test]
    fn the_bound_refuses_past_itself_reports_itself_and_holds_nothing() {
        let admission = Admission::new();
        assert_eq!(admission.limit(), GRID_INFLIGHT);
        let mut held = Vec::new();
        for index in 0..GRID_INFLIGHT {
            let permit = admission.admit();
            assert!(
                permit.is_some(),
                "slot {index} of {GRID_INFLIGHT} had room and was refused"
            );
            held.push(permit);
        }
        assert_eq!(admission.outstanding(), GRID_INFLIGHT);
        // The two reads are adjacent on purpose: the delta below is this refusal
        // and nothing else that fits between them.
        let before = limit_refusals(IM_GRID_INFLIGHT);
        assert!(
            admission.admit().is_none(),
            "the request past the bound is turned away"
        );
        let after = limit_refusals(IM_GRID_INFLIGHT);
        assert_eq!(
            admission.outstanding(),
            GRID_INFLIGHT,
            "a turned-away request holds nothing"
        );
        assert!(
            after > before,
            "the refusal is reported under its own limit id, which stood at {before} before this \
             request and at {after} after it; the readout was\n{}",
            ferroan_diag::metrics()
        );
        drop(held.pop());
        assert_eq!(admission.outstanding(), GRID_INFLIGHT - 1);
        assert!(
            admission.admit().is_some(),
            "the freed slot is taken again, so a permit's drop is what releases it"
        );
    }

    /// The other half of the same bound (Q868's ruling 2): the message holds its
    /// one slot from the presence question to the delivery, and the frame
    /// **consumes** the post and not the caller makes it, which is what makes the
    /// count a measure of outstanding frame work.
    ///
    /// The count is not read while the post is in the channel. The frame drains
    /// it on its own thread and drops the permit there, so a count taken between
    /// the trigger and the read is the frame's schedule and not this bound: on a
    /// loaded host the post can be gone before the next line runs. What is read
    /// instead is a presence read posted *after* the delivery, which runs after it
    /// on the frame's request channel — `TerrainFrame::request` sends on the
    /// `std::sync::mpsc::Sender<Request>` one thread's posts admit in order — so
    /// its answer says the delivery has been consumed and its slot dropped there.
    /// The count then stands at the slots this test still holds and not at zero,
    /// which is what tells a delivery that charged and released from one that
    /// charged nothing at all: a permit whose drop gave nothing back leaves the
    /// count one high, and one taken twice leaves it two.
    #[tokio::test]
    async fn a_delivery_holds_its_slot_until_the_frame_consumes_it() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let admission = Arc::new(Admission::new());
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(TextSubscriber::new(Some(Arc::clone(&frame)))));
        let mut message = GridInstantMessage {
            dialog: 0,
            ..GridInstantMessage::new(Uuid::nil(), Uuid::nil())
        };

        // The handler's own admit, which is where the slot is taken: before the
        // presence question and not inside the delivery, so there is no window
        // between the read answering and the post being made in which another
        // request takes the message's place.
        let mut held = Vec::new();
        for index in 0..GRID_INFLIGHT - 1 {
            let permit = admission.admit();
            assert!(
                permit.is_some(),
                "slot {index} of {GRID_INFLIGHT} had room and was refused"
            );
            held.push(permit);
        }
        let permit = admission.admit().expect("the last slot had room");
        let triggered = dispatch.trigger(&mut message, Some(permit)).await;
        assert!(
            triggered.taken,
            "dialog 0 is one of the five, so the text subscription took it"
        );
        assert!(
            triggered.delivered,
            "and the frame took the post the message's slot bought"
        );

        // The read posted after the delivery, which is the witness that the
        // delivery has been consumed.
        frame
            .presence_rows(None)
            .expect("a running frame answers a read")
            .wait()
            .await
            .expect("the read");
        assert_eq!(
            admission.outstanding(),
            GRID_INFLIGHT - 1,
            "the frame consumed the post and gave the message's slot back, so \
             the {} this test still holds are the whole count",
            held.len()
        );
        drop(held);
        assert_eq!(admission.outstanding(), 0);
    }

    /// Ruling 3's sixth case: a stopped frame refuses the post, and the delivery
    /// that did not enter the frame answers [`Outcome::Undelivered`] and not
    /// [`Outcome::Taken`]. Q868's finding 6 is that the handler acknowledged
    /// success for text that never entered the frame; the refused post is one of
    /// the two ways that happened, the other being a delivery the bound turned
    /// away, which is the handler's own `admit` and not this one.
    ///
    /// The slot goes with the request the frame dropped, so a refusal holds
    /// nothing and the bound is not leaked by the frames that stop.
    #[tokio::test]
    async fn a_stopped_frame_answers_undelivered_and_holds_nothing() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let admission = Arc::new(Admission::new());
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(TextSubscriber::new(Some(Arc::clone(&frame)))));
        let permit = admission.admit().expect("the bound has room");
        assert_eq!(admission.outstanding(), 1);
        frame.stop();
        // The loop answers the stop by returning and closing the channel, and a
        // post made before it gets there is queued ahead of the stop and still
        // applied. Wait for the refusal, which is the state this test drives.
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if frame.presence_rows(None).is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("the frame stopped");

        let mut message = GridInstantMessage {
            dialog: 0,
            ..GridInstantMessage::new(Uuid::nil(), Uuid::nil())
        };
        let triggered = dispatch.trigger(&mut message, Some(permit)).await;
        assert!(
            triggered.taken,
            "146-156 ran and dialog 0 is one of the five, so the message was taken"
        );
        assert!(
            !triggered.delivered,
            "the frame refused the post, so the delivery did not enter it"
        );
        assert_eq!(
            admission.outstanding(),
            0,
            "the refused post dropped the slot with the request it built"
        );
    }

    /// Ruling 3's seventh case: a question whose caller went away. The HTTP side
    /// dropping its future while the presence read is still in the frame's
    /// channel must not free the slot, because the frame still does the read the
    /// slot stands for — Q868's finding 6's second half, and the reason the slot
    /// travels inside the question and comes back with the answer rather than
    /// riding beside it.
    ///
    /// The frame answers the abandoned question into a closed channel, which
    /// drops the answer and the slot together; a question posted after it runs
    /// after it, so that answer is the witness the abandoned one was taken up.
    #[tokio::test]
    async fn a_question_whose_caller_went_away_holds_its_slot_until_the_frame_takes_it_up() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let admission = Arc::new(Admission::new());
        let permit = admission.admit().expect("the bound has room");
        let pending = frame
            .presence_rows(Some(permit))
            .expect("a running frame takes the question");

        // The caller goes away with the question in the channel.
        drop(pending);

        frame
            .presence_rows(None)
            .expect("a running frame answers a read")
            .wait()
            .await
            .expect("the read");
        assert_eq!(
            admission.outstanding(),
            0,
            "the frame took the abandoned question up and dropped its slot with \
             the answer it could not deliver"
        );
    }
}
