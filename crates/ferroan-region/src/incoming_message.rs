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
//! handler. `InventoryTransferModule.cs` 78 subscribes the inventory offer from
//! another region (413-513, `InventoryOffered` and `TaskInventoryOffered`) and
//! `LureModule.cs` 203 the remote teleport invitation (`RequestTeleport`,
//! `GodLikeRequestTeleport`, `RequestLure`); both are Q907's, neither is built,
//! and no dialog the text subscriber passes is one either of them takes, so an
//! incoming message no built subscription took leaves one warning line carrying
//! its dialog number (`crate::grid_instant_message`).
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
    /// The subscription took the message and did what it does with it.
    Taken,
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
    fn receive(&self, message: &mut GridInstantMessage) -> Outcome;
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
    pub fn trigger(&self, message: &mut GridInstantMessage) -> Triggered {
        let mut taken = false;
        for subscriber in &self.subscribers {
            if subscriber.receive(message) == Outcome::Taken {
                taken = true;
            }
        }
        Triggered {
            invoked: self.subscribers.len(),
            taken,
        }
    }
}

/// The deliveries and presence reads an inbound grid message handler holds at
/// the frame, bounded by [`GRID_INFLIGHT`] and reported under
/// `im.grid-inflight`.
///
/// A slot goes back where the work it stands for is consumed and not where the
/// work is asked for: [`Admission::admit`] hands out a
/// [`FramePermit`], the frame consumes a delivery request by dropping it, and a
/// presence read drops its permit when the frame answers. The bound therefore
/// counts the frame round trips this handler has outstanding and not the requests
/// the HTTP server has accepted, and deliveries and reads share one budget
/// because one request takes both.
///
/// No path leaves a slot held. [`TerrainFrame::stop`] drops the requests already
/// queued without an answer, which drops their permits with them; a frame that
/// has stopped refuses the post, and `frame.rs` builds the request and drops it
/// on the stopped channel, which drops that permit too.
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
pub struct TextSubscriber {
    frame: Option<Arc<TerrainFrame>>,
    admission: Arc<Admission>,
}

impl TextSubscriber {
    pub fn new(frame: Option<Arc<TerrainFrame>>, admission: Arc<Admission>) -> Self {
        Self { frame, admission }
    }
}

impl Subscriber for TextSubscriber {
    fn receive(&self, message: &mut GridInstantMessage) -> Outcome {
        // 141-190, and `default: return;` at 155 is the subscription's own
        // refusal: the message reached the event and nothing took it.
        let incoming = on_incoming(message, unix_seconds());
        if !incoming.passed {
            return Outcome::Refused;
        }
        // 165-188's `SendInstantMessage`. The client is null on this path, so
        // the callback at 168-169 answers immediately and no `BusyAutoResponse`
        // goes back to the sending region.
        let Some(frame) = self.frame.as_ref() else {
            return Outcome::Taken;
        };
        deliver(
            frame,
            &self.admission,
            message,
            incoming.offline,
            incoming.timestamp,
        )
    }
}

/// `LLClientView.SendInstantMessage` over the message the subscription left,
/// which is the pin's `im` after 141-190.
///
/// The post answers nothing and the caller does not wait on it, which is what
/// makes this safe from a task that is not the frame loop.
///
/// A refusal is a failed delivery and not a delivered one, so neither warning
/// calls the message posted: one when the bound is what turned it away, one when
/// the frame would not take the post. Both leave the reply alone, because
/// `EventManager.cs` 2136-2140 catches what a subscription does and continues
/// and the pin's own `successful` at `MessageTransferModule.cs` 409 comes from
/// the presence search and not from a delivery.
fn deliver(
    frame: &Arc<TerrainFrame>,
    admission: &Arc<Admission>,
    message: &GridInstantMessage,
    offline: u8,
    timestamp: u32,
) -> Outcome {
    let Some(permit) = admission.admit() else {
        tracing::warn!(
            target: TARGET,
            outstanding = admission.outstanding(),
            limit = admission.limit(),
            "A grid instant message to {} was not posted: the frame already holds the bound",
            message.to_agent_id
        );
        return Outcome::Taken;
    };
    let outbound = OutboundMessage {
        from_agent_id: message.from_agent_id,
        from_agent_name: message.from_agent_name.clone(),
        to_agent_id: message.to_agent_id,
        dialog: message.dialog,
        from_group: message.from_group,
        message: message.message.clone(),
        im_session_id: message.im_session_id,
        offline,
        position: message.position,
        binary_bucket: message.binary_bucket.clone(),
        parent_estate_id: message.parent_estate_id,
        region_id: message.region_id,
        timestamp,
    };
    if let Err(error) = frame.send_instant_message_inbound(
        message.to_agent_id,
        Box::new(viewer_message(&outbound)),
        permit,
    ) {
        // The frame refused the post and dropped it, so `permit` went with it and
        // this caller holds no slot; the warning is the only record left.
        tracing::warn!(
            target: TARGET,
            "A grid instant message to {} was not posted to the frame: {error}",
            message.to_agent_id
        );
    }
    Outcome::Taken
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
    use ferroan_scene::{ObjectGroup, TerrainFrame};
    use std::sync::{Arc, Mutex};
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
        fn receive(&self, message: &mut GridInstantMessage) -> Outcome {
            self.seen
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((message.dialog, message.timestamp));
            self.outcome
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
    #[test]
    fn an_empty_dispatch_point_raises_on_nothing() {
        let dispatch = Dispatch::new();
        assert_eq!(dispatch.subscribers(), 0);
        let mut message = message(0, 0, 0);
        let triggered: Triggered = dispatch.trigger(&mut message);
        assert_eq!(
            triggered,
            Triggered {
                invoked: 0,
                taken: false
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
    #[test]
    fn every_subscription_is_invoked_and_one_taking_takes_the_raise() {
        let first = Recorder::new(Outcome::Refused);
        let second = Recorder::new(Outcome::Taken);
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(std::sync::Arc::new(first.clone()));
        dispatch.subscribe(std::sync::Arc::new(second.clone()));
        assert_eq!(dispatch.subscribers(), 2);
        let triggered = dispatch.trigger(&mut message(0, 0, 0));
        assert_eq!(triggered.invoked, 2);
        assert!(triggered.taken, "one subscription took the message");
        assert_eq!(first.seen().len(), 1, "the refusing one still ran");
        assert_eq!(second.seen().len(), 1);
    }

    /// Every subscription refusing is the case the warning line in
    /// `crate::grid_instant_message` reports: the raise happened, a recipient was
    /// here, and nothing took it. Q907's two subscriptions are the ones missing
    /// for the dialogs only they take.
    #[test]
    fn a_raise_no_subscription_took_is_reported_untaken() {
        let only = Recorder::new(Outcome::Refused);
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(std::sync::Arc::new(only.clone()));
        let triggered = dispatch.trigger(&mut message(33, 0, 0));
        assert_eq!(
            triggered,
            Triggered {
                invoked: 1,
                taken: false
            }
        );
        assert_eq!(only.seen(), vec![(33, 0)], "the message reached it whole");
    }

    /// `InstantMessageModule.OnInstantMessage` 146-156: `GroupInvitation` 3 is
    /// not one of the five, so the subscription returns before either edit and
    /// the message keeps the timestamp and the offline byte the wire gave it.
    #[test]
    fn the_text_subscription_refuses_a_dialog_the_viewer_does_not_show() {
        let subscriber = TextSubscriber::new(None, Arc::new(Admission::new()));
        let mut message = message(3, 1_700_000_000, 1);
        assert_eq!(subscriber.receive(&mut message), Outcome::Refused);
        assert_eq!(message.timestamp, 1_700_000_000, "162 did not run");
        assert_eq!(message.offline, 1, "158-159 needs a client and has none");
    }

    /// The same subscription on one of the five: `Taken` with no frame to post
    /// to, and 162-163's fill on a zero stamp while a carried one stands. The
    /// offline byte is the wire's on both, because the inbound call passes a null
    /// client (196-204) and 158-159 is `if (client != null)`.
    #[test]
    fn the_text_subscription_takes_one_of_the_five_and_edits_only_the_stamp() {
        let subscriber = TextSubscriber::new(None, Arc::new(Admission::new()));
        let mut filled = message(0, 0, 1);
        assert_eq!(subscriber.receive(&mut filled), Outcome::Taken);
        assert!(
            filled.timestamp > 1_700_000_000,
            "162-163 filled the zero stamp, and it is {}",
            filled.timestamp
        );
        assert_eq!(filled.offline, 1);

        let mut carried = message(19, 1_700_000_000, 0);
        assert_eq!(subscriber.receive(&mut carried), Outcome::Taken);
        assert_eq!(
            carried.timestamp, 1_700_000_000,
            "`if (im.timestamp == 0)` at 162 left the carried stamp"
        );
    }

    /// The `ferroan_limit_hits_total` count for one limit id under the refuse
    /// action, read the way `grid.rs`'s and `experience.rs`'s tests read them:
    /// `ferroan_diag::metrics` renders one counter per `(limit, action)` pair and
    /// the action label for a refusal is `refuse`. Zero when the registry carries
    /// no such row, which is its state before any call has crossed that bound.
    ///
    /// A caller compares two reads rather than asserting one value. The registry
    /// is process-wide and every test in this binary shares it, and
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

    /// The other half of the same bound: a delivery's slot is held until the
    /// frame **consumes** the post and not until the caller made it, which is
    /// what makes the count a measure of outstanding frame work.
    ///
    /// Neither half is read off the count while the post is in the channel. The
    /// frame drains it on its own thread and drops the permit there, so a count
    /// taken between the trigger and the read is the frame's schedule and not
    /// this bound: on a loaded host the post can be gone before the next line
    /// runs, and the test would pass on a machine and fail on another. What is
    /// read instead is the two ends, each of which the frame's clock cannot move.
    ///
    /// The ask is witnessed with the bound full. Every slot is held here, the
    /// delivery asks for one and is turned away, and the refusal under
    /// `im.grid-inflight` is the only record that it asked — the post never
    /// reaches the frame, so nothing else can move that counter. The two reads
    /// around it are adjacent on purpose, as in the bound's own test above, and
    /// the count says a turned-away delivery holds nothing.
    ///
    /// The release is witnessed with one slot let go. The delivery takes the last
    /// and posts, and a presence read posted after it runs after it on the
    /// frame's request channel, which admits one thread's posts in order —
    /// `TerrainFrame::request` at `frame.rs` 12914-12916 sends on the
    /// `std::sync::mpsc::Sender<Request>` `TerrainFrame` holds at 6396 — so its
    /// answer says the packet was applied and the delivery's slot went back with
    /// it. The count then stands at the slot this test still holds and not at
    /// zero, which is what tells a delivery that charged and released from one
    /// that charged nothing at all: a permit whose drop gave nothing back leaves
    /// the count one high, and one taken twice leaves it two.
    #[tokio::test]
    async fn a_delivery_holds_its_slot_until_the_frame_consumes_it() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let admission = Arc::new(Admission::new());
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(TextSubscriber::new(
            Some(Arc::clone(&frame)),
            Arc::clone(&admission),
        )));
        let mut message = GridInstantMessage {
            dialog: 0,
            ..GridInstantMessage::new(Uuid::nil(), Uuid::nil())
        };
        let mut held = Vec::new();
        for index in 0..GRID_INFLIGHT {
            let permit = admission.admit();
            assert!(
                permit.is_some(),
                "slot {index} of {GRID_INFLIGHT} had room and was refused"
            );
            held.push(permit);
        }
        let before = limit_refusals(IM_GRID_INFLIGHT);
        assert!(
            dispatch.trigger(&mut message).taken,
            "dialog 0 is one of the five, so the text subscription took it"
        );
        let after = limit_refusals(IM_GRID_INFLIGHT);
        assert!(
            after > before,
            "the delivery asked for a slot the bound had none to give, and the \
             refusal stood at {before} before the trigger and {after} after it; \
             the readout was\n{}",
            ferroan_diag::metrics()
        );
        assert_eq!(
            admission.outstanding(),
            GRID_INFLIGHT,
            "a delivery the bound turned away holds nothing"
        );
        held.pop();
        assert!(dispatch.trigger(&mut message).taken);
        frame
            .presence_rows()
            .expect("a running frame answers a read")
            .wait()
            .await
            .expect("the read");
        assert_eq!(
            admission.outstanding(),
            GRID_INFLIGHT - 1,
            "the frame consumed the post and gave the delivery's slot back, so \
             the {} this test still holds are the whole count",
            held.len()
        );
        drop(held);
        assert_eq!(admission.outstanding(), 0);
    }
}
