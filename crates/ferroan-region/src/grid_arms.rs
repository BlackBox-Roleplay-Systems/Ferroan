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
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Transfer/InventoryTransferModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Lure/LureModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// All three source files carry the file header above, unchanged and identical to
// each other. Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The two subscribers of the region's one dispatch point that are neither the
//! text module nor an offer (Q907).
//!
//! [`crate::incoming_message`] is the event: `MessageTransferModule` 402-411
//! raises `TriggerIncomingInstantMessage` for every scene whose recipient holds a
//! non-child presence, and [`Dispatch`](crate::incoming_message::Dispatch) is the
//! raise. This file is two of the subscriptions that answer it, and both are the
//! pin's own `OnGridInstantMessage` — the method D-Q666 called "the grid arm"
//! and left to the row that would land a dispatch.
//!
//! [`InventoryArm`] is `InventoryTransferModule.OnGridInstantMessage` 413-518,
//! subscribed at 78 inside `AddRegion` 68-79 and folded off at 93 by
//! `RegionLoaded` 81-96. Its switch has six cases and this file ports all six.
//! `InventoryAccepted` 5, `InventoryDeclined` 6, `TaskInventoryDeclined` 11 and
//! `TaskInventoryAccepted` 10 share one body at 507-512 that reads no inventory
//! service, edits no field of `im` and posts the message it was given:
//! `user.ControllingClient.SendInstantMessage(im); break;`. `default: break;` at
//! 515-516 is the arm's refusal of every dialog the switch does not name.
//!
//! The two offer cases are the ones that are not a delivery from here.
//! `InventoryOffered` 429-471 and `TaskInventoryOffered` 472-506 each read the
//! recipient's own copy — `scene.InventoryService.GetFolder` at 445 or 483,
//! `GetItem` at 457 or 491 — the offer returning silently when the read answers
//! null at 447-448 and 459-460, send a bulk update of only that folder or item at
//! 451 or 461, and then rewrite `im.binaryBucket` in place before posting: 17
//! bytes of asset type and id at 465-467 for the offer, one byte of asset type at
//! 499-502 for the task. Three things follow and none of them is a post this file
//! makes. A read of the inventory service is I/O, and the frame thread does none,
//! so it needs a region-side worker and a bounded queue of its own with a limit id
//! of its own — [`crate::offer_drive`], under `im.grid-offer-jobs`. A bulk update
//! is a second post *ahead* of the message, and the two posts are one write to one
//! client at the pin, so they travel as one frame request rather than two that
//! could arrive in either order. And a case that returns at 431, 436, 447 or 459
//! took the message and delivered nothing, which is neither [`Outcome::Taken`] —
//! the fold reads that as delivered — nor [`Outcome::Undelivered`], which the
//! handler turns into a `FALSE` reply the pin does not write: 402-411 already set
//! `successful` from the presence search, so the sending region is told `TRUE`
//! whatever the arm decided. That is [`Outcome::Owed`].
//!
//! So what the arm does with an offer is [`plan_grid_offer`]'s and a hand-over.
//! The reading is the pin's 424-506 and lives in
//! [`crate::offer_drive::plan_grid_offer`], which the arm, the worker and the
//! fixture replay all call, so the three cannot drift; the arm answers
//! [`Plan::Return`] — 431's short bucket, 436's link, 474's empty one — itself,
//! because the pin made no service call there and there is no work to owe, and
//! hands [`Plan::Read`] to the worker's queue with the slot the raise gave it. A
//! full or closed queue is not the pin's and answers [`Outcome::Undelivered`],
//! which is the `FALSE` the pin's own catch at 425-429 gives a request it could
//! not finish. `docs/found/Q907.md` names the row.
//!
//! [`LureArm`] is `LureModule.OnGridInstantMessage` 203-213, subscribed at 69-70
//! and folded off at 92 by `RegionLoaded` 74-95. Its body is one comparison and
//! one forward: three dialogs — `RequestTeleport` 22, `GodLikeRequestTeleport` 25
//! and `RequestLure` 26 — pass, and `m_TransferModule?.SendInstantMessage(msg,
//! delegate(bool success) { })` at 212 takes them. The forward is not the
//! delivery. `SendInstantMessage` 140-184 looks the recipient up in the module's
//! own scene list, prefers a non-deleted **root** presence over a child it
//! remembers at 163-164, and posts to that client at 168; only a recipient it
//! cannot find reaches 183's `SendGridInstantMessageViaXMLRPC`. So the two hops
//! collapse into one here: the region this handler runs in *is* the scene list the
//! pin searches, the presence search at 402-411 has already answered that a
//! non-child recipient is seated, and the post is
//! [`crate::incoming_message`]'s. What the pin would forward onward when the
//! recipient is elsewhere is the outbound send Q868's entry leaves open, and a
//! message with no recipient here never reaches a subscription at all — 402-411
//! raises on nothing and the reply is the search's `FALSE`.
//!
//! The four subscriptions of the dispatch point take disjoint dialogs, and that
//! is what makes their order unobservable. `InstantMessageModule` 146-156 passes
//! `[0, 41, 42, 20, 19]`
//! ([`PASSED_DIALOGS`](crate::instant_message::PASSED_DIALOGS)), this file's
//! inventory arm takes `[4, 5, 6, 9, 10, 11]`, its lure arm `[22, 25, 26]` and
//! [`GroupNoticeSubscriber`](crate::group_notice_delivery::GroupNoticeSubscriber)
//! `[32, 3]`, so no message is posted twice and no subscription can starve
//! another of the slot. The pin's order is the module load order and is not
//! recorded anywhere;
//! [`Dispatch::subscribe`](crate::incoming_message::Dispatch::subscribe) appends,
//! and [`crate::grid_instant_message::Handler::new`] appends the text subscriber
//! first, then the inventory arm, then the lure arm, then the group notice one.
//! `no_subscription_takes_a_dialog_the_text_module_passes` below is the witness
//! that the two arms' sets stay clear of the text module's and of each other.
//!
//! Neither arm holds a bound of its own, and the offers arm's bound is not here
//! either. Both post once per message with the slot the handler already took,
//! which is [`Admission`](crate::incoming_message::Admission)'s `im.grid-inflight`
//! count and no more, and neither reads a size from the message: the bucket, the
//! text and the parsed fields are bounded before the raise by `check_inbound_text`,
//! `decode_bucket` and `check_parsed` in [`crate::instant_message`], and an
//! untouched message posted to the viewer carries the bytes the wire carried. The
//! offers arm reads no size either — [`plan_grid_offer`] only ever looks at
//! `binary_bucket[0]` and at bytes 1 through 17, which 431's length test has
//! already admitted — and the queue it hands them to is
//! [`crate::offer_drive::OFFER_JOBS`], `im.grid-offer-jobs`, with its own file
//! under `docs/limits/`. One offer holds one `im.grid-inflight` slot from the
//! presence read to the frame's application of it, straddling the service read and
//! the bulk update, and the job carries that slot with it.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use ferroan_diag::{IM_GRID_OFFER_JOBS, Kind, refuse};
use ferroan_scene::FramePermit;
use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_transfer::{
    DIALOG_INVENTORY_ACCEPTED, DIALOG_INVENTORY_DECLINED, DIALOG_INVENTORY_OFFERED,
    DIALOG_TASK_INVENTORY_ACCEPTED, DIALOG_TASK_INVENTORY_DECLINED, DIALOG_TASK_INVENTORY_OFFERED,
};
use tokio::sync::mpsc;

use crate::incoming_message::{Outcome, Subscriber, deliver_untouched};
use crate::instant_message::GridInstantMessage;
use crate::offer_drive::{OFFER_JOBS, OfferJob, Plan, plan_grid_offer};

/// The target every line in this module carries.
pub const TARGET: &str = "ferroan::grid-arms";

/// `InstantMessageDialog.RequestTeleport`, the dialog `OnStartLure` 180 sends for
/// an ordinary lure and `OnGridInstantMessage` 207-209 passes. Measured from the
/// `UtopiaSkye.OpenMetaverse` 1.2.9 assembly `docs/REFERENCES.md` names, the way
/// [`crate::instant_message`]'s dialog bytes are; `crates/ferroan-scene/src/frame/scene_lure.rs`
/// records the probe.
pub const DIALOG_REQUEST_TELEPORT: u8 = 22;
/// `InstantMessageDialog.GodLikeRequestTeleport`, the god-like branch's dialog at
/// 172 and the one `fixtures/instant-message/digest.json` already pins as 25.
pub const DIALOG_GOD_LIKE_REQUEST_TELEPORT: u8 = 25;
/// `InstantMessageDialog.RequestLure`, which `OnStartLure` never sends and
/// `OnInstantMessage` 135-143 forwards inbound; 207-209 passes it too.
pub const DIALOG_REQUEST_LURE: u8 = 26;

/// `InventoryTransferModule.OnGridInstantMessage` 429 and 472's two cases, in the
/// order the switch writes them. The arm admits both and posts neither: 429-471
/// and 472-506 read the recipient's own copy through the inventory service, which
/// is I/O this dispatch point may not do, so the arm hands them to
/// [`crate::offer_drive`]'s queue and answers [`Outcome::Owed`].
pub const OFFERS: [u8; 2] = [DIALOG_INVENTORY_OFFERED, DIALOG_TASK_INVENTORY_OFFERED];

/// `InventoryTransferModule.OnGridInstantMessage` 507-510's four cases. The
/// switch writes them as four labels over one body at 511-514 with no `break`
/// between them, so the order it writes them in — 5, 6, 11, 10 — is not an order
/// a message can observe, and this list keeps the numeric one instead.
pub const ANSWERS: [u8; 4] = [
    DIALOG_INVENTORY_ACCEPTED,
    DIALOG_INVENTORY_DECLINED,
    DIALOG_TASK_INVENTORY_ACCEPTED,
    DIALOG_TASK_INVENTORY_DECLINED,
];

/// `LureModule.OnGridInstantMessage` 207-209's three, in the order it tests them.
pub const INVITATIONS: [u8; 3] = [
    DIALOG_REQUEST_TELEPORT,
    DIALOG_GOD_LIKE_REQUEST_TELEPORT,
    DIALOG_REQUEST_LURE,
];

/// `InventoryTransferModule`'s subscription of the region's incoming event, made
/// at 78 and folded off at 93.
///
/// `frame` is `None` for a region whose scene has not loaded, and the arm then
/// has no client to send to. The handler cannot reach it that way — its presence
/// read answers an empty list, so 402-411 raises on nothing and
/// `report.raises()` is zero — so the branch is the total function's and not a
/// production path, and it answers [`Outcome::Undelivered`] for the reason
/// [`TextSubscriber`](crate::incoming_message::TextSubscriber) does.
///
/// `offers` is [`crate::offer_drive`]'s queue, and it is `None` for the same two
/// regions: one whose scene has not loaded and one whose
/// `[InventoryService] InventoryServerURI` is missing, so no worker was spawned to
/// hold the receiver. It is a second handle and not the one `frame` carries
/// because the worker holds its own `Arc<TerrainFrame>` for the whole life of the
/// queue, and the arm never posts an offer itself.
pub struct InventoryArm {
    frame: Option<Arc<TerrainFrame>>,
    offers: Option<mpsc::Sender<OfferJob>>,
}

impl InventoryArm {
    pub fn new(frame: Option<Arc<TerrainFrame>>, offers: Option<mpsc::Sender<OfferJob>>) -> Self {
        Self { frame, offers }
    }
}

impl Subscriber for InventoryArm {
    fn receive<'a>(
        &'a self,
        message: &'a mut GridInstantMessage,
        slot: &'a mut Option<FramePermit>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
        Box::pin(async move {
            // 424's switch, read in the order it writes its cases: the two offers
            // first, because they are the two that are not a post from here, and the
            // four answers below. The sets are disjoint, so the order decides nothing
            // a caller can observe.
            if OFFERS.contains(&message.dialog) {
                return offer(&self.offers, message, slot);
            }
            run(&ANSWERS, "an inventory answer", &self.frame, message, slot)
        })
    }
}

/// The two offer cases as far as this dispatch point can take them (Q907).
///
/// [`plan_grid_offer`] is 424-506's reading of the message and it is the pin's,
/// not this function's: the arm calls it, [`crate::offer_drive`]'s worker calls it
/// again on the job it is handed, and the fixture replay calls it to recompute the
/// bucket the oracle recorded. What the arm adds is the three answers the dispatch
/// point has and the worker does not.
///
/// [`Plan::Return`] — 431's bucket shorter than seventeen bytes, 436's `Link` or
/// `LinkFolder`, 474's empty bucket — is the pin's own silent return before any
/// service call, and it is answered here and not queued, because there is no work
/// to owe and queueing one would spend a place at `im.grid-offer-jobs` on nothing.
/// It answers [`Outcome::Owed`] and not [`Outcome::Refused`]: 424's switch took the
/// message, so the subscription behind this one does not get it, and the reply is
/// the presence search's `TRUE` either way (402-411 and 409).
///
/// A queue that is full or closed is neither. The pin has no such condition —
/// `EventManager.cs` 2130-2141 invokes the subscription and 425-429's catch gives
/// a request it could not finish the same `FALSE` — so both answer
/// [`Outcome::Undelivered`] and report: the full queue under
/// [`IM_GRID_OFFER_JOBS`], the closed one with a warning naming the dialog and
/// what closed it. The slot goes back where the raise left it, which frees it when
/// the raise ends, because nothing owes a delivery with it.
fn offer(
    offers: &Option<mpsc::Sender<OfferJob>>,
    message: &GridInstantMessage,
    slot: &mut Option<FramePermit>,
) -> Outcome {
    let plan = plan_grid_offer(
        message.dialog,
        &message.binary_bucket,
        message.im_session_id,
    );
    let Plan::Read { .. } = plan else {
        // 431, 436 and 474: the pin returned, read nothing and posted nothing.
        // The slot goes with it, which is what `Subscriber::receive`'s contract
        // says an owed subscription does when it owes no delivery: 424's switch
        // claimed the dialog, so no subscription behind this one can take it, and
        // a slot left here would be held by a raise that is already over.
        *slot = None;
        return Outcome::Owed;
    };
    let Some(offers) = offers else {
        // 417-422's `FindClientAndScene` answered that the recipient is seated, so
        // the raise happened and the pin would have read the service and posted.
        // With no worker there is nowhere to read it, and the message is this
        // arm's and not the subscription behind it's, so a refusal would leave the
        // slot for a subscriber that cannot take it.
        tracing::warn!(
            target: TARGET,
            dialog = message.dialog,
            "A grid inventory offer to {} reached the inventory arm and the region holds no offer worker",
            message.to_agent_id
        );
        return Outcome::Undelivered;
    };
    // The arm's own copy of the message, bucket and all: the worker reads the
    // service and posts 469's or 504's `SendInstantMessage(im)` seconds later, and
    // `im` is the wire's message apart from the one field each rewrite touches.
    // The bucket is the largest field and `im.bucket-bytes` bounded it before the
    // raise, so the copy is bounded too.
    let job = OfferJob {
        message: message.clone(),
        permit: slot.take(),
    };
    match offers.try_send(job) {
        Ok(()) => Outcome::Owed,
        Err(mpsc::error::TrySendError::Full(job)) => {
            refuse(
                IM_GRID_OFFER_JOBS,
                Kind::Hard,
                OFFER_JOBS as u64,
                (OFFER_JOBS + 1) as u64,
                "grid-im-offer",
            );
            *slot = job.permit;
            Outcome::Undelivered
        }
        Err(mpsc::error::TrySendError::Closed(job)) => {
            tracing::warn!(
                target: TARGET,
                dialog = message.dialog,
                "A grid inventory offer to {} reached the inventory arm and its queue is closed; the offer was not posted",
                message.to_agent_id
            );
            *slot = job.permit;
            Outcome::Undelivered
        }
    }
}

/// `LureModule`'s subscription of the region's incoming event, made at 69-70 and
/// folded off at 92.
///
/// [`InventoryArm`] and its `frame` are the same shape and for the same reason.
pub struct LureArm {
    frame: Option<Arc<TerrainFrame>>,
}

impl LureArm {
    pub fn new(frame: Option<Arc<TerrainFrame>>) -> Self {
        Self { frame }
    }
}

impl Subscriber for LureArm {
    fn receive<'a>(
        &'a self,
        message: &'a mut GridInstantMessage,
        slot: &'a mut Option<FramePermit>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
        Box::pin(async move {
            run(
                &INVITATIONS,
                "a teleport invitation",
                &self.frame,
                message,
                slot,
            )
        })
    }
}

/// The two arms' one body: the pin's dialog comparison, its silent return, and
/// the post it makes when the message is its own.
///
/// `dialogs` is the subscription's own case list, and `what` names that
/// subscription in the one warning `run` writes itself, on the no-frame branch
/// below: the dialog was the arm's own and the region holds no frame to post it
/// to. The refusal of a dialog outside the list writes nothing here, and
/// [`deliver_untouched`] writes no warning of its own either — the two `deliver`
/// writes behind it name the recipient agent and not the arm — so no line says
/// which arm posted.
///
/// The slot is taken only on the path that posts. A refusal leaves it where it
/// is, for the subscription behind this one and for the handler's bound to drop,
/// which is [`TextSubscriber`](crate::incoming_message::TextSubscriber)'s rule and
/// the reason a message no arm took still answers the presence search's reply.
fn run(
    dialogs: &[u8],
    what: &str,
    frame: &Option<Arc<TerrainFrame>>,
    message: &GridInstantMessage,
    slot: &mut Option<FramePermit>,
) -> Outcome {
    // 424's switch and 515's `default: break;` for the inventory arm, 207-210's
    // three-comparison return for the lure arm. Neither writes to `message`.
    if !dialogs.contains(&message.dialog) {
        return Outcome::Refused;
    }
    // 417-422's `FindClientAndScene` and its two null returns are the handler's
    // presence read, which ran before the raise and is why a raise happened;
    // 203-213 has no search of its own and hands the message to the transfer
    // module, whose 150-180 is the same search over the same scene list.
    let Some(frame) = frame.as_ref() else {
        tracing::warn!(
            target: TARGET,
            dialog = message.dialog,
            "A grid instant message reached {what} and the region holds no frame to post it to"
        );
        return Outcome::Undelivered;
    };
    deliver_untouched(frame, message, slot.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::incoming_message::{Admission, Dispatch, Triggered};
    use crate::instant_message::PASSED_DIALOGS;
    use ferroan_scene::{ObjectGroup, TerrainFrame};
    use std::time::Duration;
    use uuid::Uuid;

    /// One dialog, one arm, one slot: the arm's answer, whether the slot came
    /// back, and the message as the arm left it. A refusal leaves the slot where
    /// it was and a post takes it, which is the whole difference between the two
    /// paths a message can take through here.
    async fn one_arm(arm: &dyn Subscriber, dialog: u8) -> (Outcome, bool, GridInstantMessage) {
        let admission = Admission::new();
        let mut slot = Some(admission.admit().expect("the bound has room"));
        let mut built = message(dialog);
        let outcome = arm.receive(&mut built, &mut slot).await;
        (outcome, slot.is_some(), built)
    }

    /// A message carrying a timestamp and an offline byte that are **not** the
    /// ones a delivery would want, so a test can say whether the arm edited them.
    /// Neither 507-512 nor 203-213 does: the stamp fill and the `offline` clear
    /// both belong to `InstantMessageModule.OnInstantMessage` 158-163, and the
    /// arm that posts here is not the module that runs them.
    fn message(dialog: u8) -> GridInstantMessage {
        GridInstantMessage {
            dialog,
            timestamp: 1_700_000_000,
            offline: 1,
            ..GridInstantMessage::new(Uuid::nil(), Uuid::nil())
        }
    }

    /// An offer whose bucket 431 and 474 both admit, so the arm reaches the
    /// hand-over and not one of the pin's three silent returns. The asset type is
    /// a folder's and the id is one the read would ask the service for; nothing
    /// here reads the service, so the id is only ever compared with itself.
    fn offer(dialog: u8) -> GridInstantMessage {
        let id = Uuid::from_u128(0x907);
        let mut binary_bucket = vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8];
        binary_bucket.extend_from_slice(id.as_bytes());
        GridInstantMessage {
            dialog,
            binary_bucket,
            im_session_id: id,
            ..message(dialog)
        }
    }

    /// The three subscriptions' dialog sets are disjoint, so no message is posted
    /// twice and no arm can starve another of the slot. Every dialog the text
    /// module passes is refused by both arms here, and every dialog either arm
    /// takes is refused by the other.
    ///
    /// The first loop reads the three lists and the second two drive them, so a
    /// dialog added to one list and not the other reddens twice over: once as a
    /// claimed dialog and once as an arm that took a message it does not own.
    #[tokio::test]
    async fn no_subscription_takes_a_dialog_the_text_module_passes() {
        let inventory = InventoryArm::new(None, None);
        let lure = LureArm::new(None);
        for dialog in PASSED_DIALOGS {
            assert!(
                !ANSWERS.contains(&dialog) && !INVITATIONS.contains(&dialog),
                "dialog {dialog} is claimed by the text module and by an arm"
            );
        }
        for dialog in ANSWERS {
            assert!(
                !INVITATIONS.contains(&dialog),
                "dialog {dialog} is claimed twice"
            );
            let (outcome, held, built) = one_arm(&inventory, dialog).await;
            assert!(
                matches!(outcome, Outcome::Undelivered),
                "the inventory arm refused its own dialog {dialog}: {outcome:?}"
            );
            assert!(
                held,
                "no frame is behind it, so nothing was posted and the slot is where \
                 the raise left it"
            );
            assert_eq!(built.timestamp, 1_700_000_000, "507-512 edits nothing");
            assert_eq!(built.offline, 1, "507-512 edits nothing");
            let (outcome, held, _) = one_arm(&lure, dialog).await;
            assert!(
                matches!(outcome, Outcome::Refused),
                "the lure arm took the inventory dialog {dialog}: {outcome:?}"
            );
            assert!(
                held,
                "a refusal leaves the slot for the subscription behind"
            );
        }
        for dialog in INVITATIONS {
            assert!(
                !ANSWERS.contains(&dialog),
                "dialog {dialog} is claimed twice"
            );
            let (outcome, held, built) = one_arm(&lure, dialog).await;
            assert!(
                matches!(outcome, Outcome::Undelivered),
                "the lure arm refused its own dialog {dialog}: {outcome:?}"
            );
            assert!(
                held,
                "no frame is behind it, so nothing was posted and the slot is where \
                 the raise left it"
            );
            assert_eq!(built.timestamp, 1_700_000_000, "203-213 edits nothing");
            assert_eq!(built.offline, 1, "203-213 edits nothing");
            let (outcome, held, _) = one_arm(&inventory, dialog).await;
            assert!(
                matches!(outcome, Outcome::Refused),
                "the inventory arm took the invitation {dialog}: {outcome:?}"
            );
            assert!(
                held,
                "a refusal leaves the slot for the subscription behind"
            );
        }
    }

    /// A dialog neither arm takes is refused and holds the slot for the
    /// subscription behind it, which is 515's `default: break;` and 210's return.
    /// Two of the seven below are recorded at the pin as a raise the switch
    /// refused and not as a dialog it never saw: `del-invitation` in
    /// `fixtures/instant-message/cases.json` sets its `fields.dialog` to `Aw==`,
    /// which is 3, and the line the oracle records for it in
    /// `fixtures/instant-message/literals.json` answers `raise=1` with
    /// `filter=none`; `del-god-trusted` is dialog 250 in the same shape, and
    /// `Program.cs` 366-368 names those two as the cases that tell a refused
    /// raise apart from a passed one. The oracle's second control drives dialog 3
    /// too and is no case here, `Program.cs` 146-148 keeping the four controls
    /// out of `cases.json`.
    #[tokio::test]
    async fn a_dialog_neither_arm_takes_holds_its_slot() {
        for dialog in [0u8, 3, 19, 20, 41, 42, 250] {
            let arms: [&dyn Subscriber; 2] = [&InventoryArm::new(None, None), &LureArm::new(None)];
            for arm in arms {
                let (outcome, held, _) = one_arm(arm, dialog).await;
                assert!(
                    matches!(outcome, Outcome::Refused),
                    "dialog {dialog}: {outcome:?}"
                );
                assert!(held, "dialog {dialog} took the slot on a refusal");
            }
        }
    }

    /// 431, 436 and 474's three silent returns, answered here and not queued. An
    /// offer whose bucket the pin would not read is the arm's own — 424's switch
    /// took it — so it is [`Outcome::Owed`] and not [`Outcome::Refused`], the slot
    /// is freed rather than left for a subscription that cannot take it, and no
    /// worker is needed to say so: a region with no offer worker answers the same.
    #[tokio::test]
    async fn an_offer_the_pin_would_return_answers_owed_and_holds_nothing() {
        let arm = InventoryArm::new(None, None);
        for dialog in OFFERS {
            // An empty bucket: 431's `< 17` and 474's `< 1` both return.
            let (outcome, held, _) = one_arm(&arm, dialog).await;
            assert_eq!(outcome, Outcome::Owed, "dialog {dialog}");
            assert!(
                !held,
                "dialog {dialog}: the raise frees a slot nothing owes"
            );
            // A bucket of any length below seventeen is refused by 431 for dialog 4
            // and read by 474 for dialog 9, so the same seventeen-byte-short bucket
            // is owed by one and handed to a worker by the other. Only dialog 4 has
            // a length guard above one byte.
            for length in 0..ferroan_scene::inventory_transfer::BUCKET_MIN {
                let mut built = message(dialog);
                built.binary_bucket =
                    vec![ferroan_scene::inventory_transfer::ASSET_TYPE_FOLDER as u8; length];
                let mut slot = Some(Admission::new().admit().expect("the bound has room"));
                let outcome = arm.receive(&mut built, &mut slot).await;
                let owed = length == 0 || dialog == DIALOG_INVENTORY_OFFERED;
                assert_eq!(
                    outcome,
                    if owed {
                        Outcome::Owed
                    } else {
                        Outcome::Undelivered
                    },
                    "dialog {dialog}, {length} bytes"
                );
                assert_eq!(
                    slot.is_none(),
                    owed,
                    "dialog {dialog}, {length} bytes: a return owes nothing and a \
                     hand-over takes the slot"
                );
            }
        }
    }

    /// 436's two link types, which the offer case refuses and the task case does
    /// not: 478-497 has no such test, so a link reaches dialog 9's read as an item
    /// and is handed to the worker like any other.
    #[tokio::test]
    async fn a_link_is_refused_by_the_offer_case_and_read_by_the_task_case() {
        let arm = InventoryArm::new(None, None);
        for asset_type in [
            ferroan_scene::inventory_transfer::ASSET_TYPE_LINK,
            ferroan_scene::inventory_transfer::ASSET_TYPE_LINK_FOLDER,
        ] {
            let mut binary_bucket = vec![asset_type as u8];
            binary_bucket.extend_from_slice(Uuid::from_u128(0x907).as_bytes());

            let mut built = message(DIALOG_INVENTORY_OFFERED);
            built.binary_bucket = binary_bucket.clone();
            let mut slot = Some(Admission::new().admit().expect("the bound has room"));
            assert_eq!(arm.receive(&mut built, &mut slot).await, Outcome::Owed);
            assert!(slot.is_none(), "436 returns before any read");

            let mut built = message(DIALOG_TASK_INVENTORY_OFFERED);
            built.binary_bucket = binary_bucket;
            let mut slot = Some(Admission::new().admit().expect("the bound has room"));
            // No worker behind it, so the read the pin would make answers the
            // handler's `FALSE` and not the pin's silent `TRUE`. The slot is *not*
            // taken on that path: 417-422's search answered, the raise happened,
            // and there is no job to hand it to, so it stays where the raise left
            // it and the raise frees it — the same answer `run`'s no-frame branch
            // gives a dialog it cannot post.
            assert_eq!(
                arm.receive(&mut built, &mut slot).await,
                Outcome::Undelivered
            );
            assert!(
                slot.is_some(),
                "nothing took the slot, so the raise frees it"
            );
        }
    }

    /// The hand-over itself: a read the pin would make leaves the raise with
    /// [`Outcome::Owed`], takes the slot out of the raise's hands and puts it in
    /// the job, and the job carries the message the worker will post 469's or
    /// 504's `SendInstantMessage(im)` from. No frame is behind any of this, which
    /// is the point — the arm never posts an offer.
    #[tokio::test]
    async fn an_offer_the_worker_owes_leaves_the_raise_with_its_slot() {
        for dialog in OFFERS {
            let (sender, mut inbox) = mpsc::channel(OFFER_JOBS);
            let arm = InventoryArm::new(None, Some(sender));
            let admission = Admission::new();
            let mut slot = Some(admission.admit().expect("the bound has room"));
            let mut built = offer(dialog);
            let outcome = arm.receive(&mut built, &mut slot).await;
            assert_eq!(outcome, Outcome::Owed, "dialog {dialog}");
            assert!(
                slot.is_none(),
                "dialog {dialog}: the slot travelled into the job"
            );
            let job = inbox.recv().await.expect("the arm queued the offer");
            assert_eq!(job.message.dialog, dialog);
            assert_eq!(
                job.message.binary_bucket, built.binary_bucket,
                "dialog {dialog}: the worker posts the wire's bucket until its own \
                 read answers"
            );
            assert_eq!(job.message.im_session_id, built.im_session_id);
            assert!(
                job.permit.is_some(),
                "dialog {dialog}: the job carries the slot"
            );
            // The raise is over and the worker has not answered, which is exactly
            // what `Triggered::owed` is for.
            drop(job);
        }
    }

    /// A queue at `im.grid-offer-jobs` refuses before any service call is made,
    /// which is the answer `im.grid-inflight` gives a request its own bound turned
    /// away: [`Outcome::Undelivered`, and so `FALSE` at the handler, with the slot
    /// back where the raise left it so the raise frees it. The pin has no such
    /// condition; 425-429's catch gives a request it could not finish the same
    /// `FALSE`.
    #[tokio::test]
    async fn a_full_offer_queue_answers_undelivered_and_frees_its_slot() {
        let (sender, mut inbox) = mpsc::channel(OFFER_JOBS);
        let arm = InventoryArm::new(None, Some(sender));
        let admission = Admission::new();
        for index in 0..OFFER_JOBS {
            let mut built = offer(DIALOG_INVENTORY_OFFERED);
            built.from_agent_name = format!("sender {index}");
            let mut slot = Some(admission.admit().expect("the bound has room"));
            assert_eq!(
                arm.receive(&mut built, &mut slot).await,
                Outcome::Owed,
                "offer {index} of {OFFER_JOBS}"
            );
            assert!(slot.is_none());
        }
        // The queue is full: the next offer is refused and its slot comes back.
        let mut built = offer(DIALOG_INVENTORY_OFFERED);
        let mut slot = Some(admission.admit().expect("the bound has room"));
        assert_eq!(
            arm.receive(&mut built, &mut slot).await,
            Outcome::Undelivered,
            "the offer past the bound"
        );
        assert!(slot.is_some(), "a refused offer frees no slot");
        // And the queue still holds exactly the offers the arm admitted, and not
        // the one past the bound. `try_recv` and not a drain that waited for the
        // channel to close: the arm holds the sender for as long as the test does,
        // so a drain would wait for a close that needs the arm dropped first. The
        // jobs are already in the queue — `try_send` puts them there before it
        // answers — so an empty read is the end of them and not a race.
        let mut queued = 0;
        while inbox.try_recv().is_ok() {
            queued += 1;
        }
        assert_eq!(queued, OFFER_JOBS, "the bound is the depth, not a hint");
        // A closed queue — no worker holds the receiver — answers the same, and
        // frees its slot the same way.
        let (sender, inbox) = mpsc::channel::<OfferJob>(OFFER_JOBS);
        drop(inbox);
        let arm = InventoryArm::new(None, Some(sender));
        let mut slot = Some(Admission::new().admit().expect("the bound has room"));
        let mut built = offer(DIALOG_TASK_INVENTORY_OFFERED);
        assert_eq!(
            arm.receive(&mut built, &mut slot).await,
            Outcome::Undelivered
        );
        assert!(slot.is_some(), "a closed queue frees its slot too");
    }

    /// The arm's two dialog sets and the text module's are disjoint, and the
    /// offers are the pair the worker owns: no dialog is claimed twice and no
    /// offer is answered by the arm that posts.
    #[tokio::test]
    async fn the_offers_are_claimed_once_and_by_the_arm_that_owes_them() {
        let inventory = InventoryArm::new(None, None);
        for dialog in PASSED_DIALOGS {
            assert!(
                !OFFERS.contains(&dialog) && !ANSWERS.contains(&dialog),
                "dialog {dialog} is claimed by the text module and by an arm"
            );
        }
        for dialog in OFFERS {
            assert!(
                !ANSWERS.contains(&dialog),
                "dialog {dialog} is claimed twice"
            );
            // With no worker behind it the arm still takes its own dialog and owes
            // the delivery, which is the shape a region with no inventory URI
            // answers and not a refusal.
            let (outcome, held, _) = one_arm(&inventory, dialog).await;
            assert_eq!(
                outcome,
                Outcome::Owed,
                "dialog {dialog}: 431's and 474's guards return before the worker"
            );
            assert!(!held, "dialog {dialog}");
        }
    }

    /// The raise the three `[Messaging]` subscriptions share, walked in the order
    /// [`crate::grid_instant_message::Handler::new`] appends them; the group notice
    /// one goes behind the three and is witnessed in that module's tests. A
    /// dialog-5 answer is refused by the text module at 146-156, taken by the
    /// inventory arm at 507-512 and refused by the lure arm at 207-210, so
    /// `invoked` is three and `taken` is true once.
    ///
    /// `delivered` is false because no frame is behind any of them, which is the
    /// pair the handler turns into `FALSE`; the production path that posts is
    /// `a_stopped_frame_answers_undelivered_and_holds_nothing` below and the end
    /// to end runs in `crates/ferroan-region/tests/grid_instant_message.rs`.
    #[tokio::test]
    async fn the_three_subscriptions_walk_one_message_and_only_one_takes_it() {
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(crate::incoming_message::TextSubscriber::new(None)));
        dispatch.subscribe(Arc::new(InventoryArm::new(None, None)));
        dispatch.subscribe(Arc::new(LureArm::new(None)));
        assert_eq!(dispatch.subscribers(), 3);

        let mut answer = message(5);
        let triggered: Triggered = dispatch.trigger(&mut answer, None).await;
        assert_eq!(triggered.invoked, 3, "2130-2134 walks the whole list");
        assert!(triggered.taken, "507-512 took the answer");
        assert!(!triggered.delivered, "no frame is behind the arm");
        assert_eq!(answer.timestamp, 1_700_000_000, "nothing edited the stamp");

        let mut invitation = message(22);
        let triggered = dispatch.trigger(&mut invitation, None).await;
        assert_eq!(triggered.invoked, 3);
        assert!(triggered.taken, "203-213 took the invitation");

        let mut text = message(0);
        let triggered = dispatch.trigger(&mut text, None).await;
        assert_eq!(triggered.invoked, 3);
        assert!(triggered.taken, "146-156 passed dialog 0");

        let mut nobody = message(3);
        let triggered = dispatch.trigger(&mut nobody, None).await;
        assert_eq!(triggered.invoked, 3);
        assert!(!triggered.taken, "dialog 3 is no subscription's");
    }

    /// A frame that has stopped refuses the post, and the delivery that did not
    /// enter it answers [`Outcome::Undelivered`] and holds nothing. This is the
    /// same witness [`crate::incoming_message`]'s stopped-frame test gives the
    /// text subscription, driven through an arm instead: it is what says the arm
    /// reached [`deliver_untouched`] and not merely that it recognised its dialog.
    #[tokio::test]
    async fn a_stopped_frame_answers_undelivered_and_holds_nothing() {
        let frame = Arc::new(
            TerrainFrame::with_objects(None, Arc::new(Vec::<ObjectGroup>::new()), None)
                .expect("a frame with no stored objects"),
        );
        let admission = Arc::new(Admission::new());
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(InventoryArm::new(Some(Arc::clone(&frame)), None)));
        dispatch.subscribe(Arc::new(LureArm::new(Some(Arc::clone(&frame)))));
        let mut permit = admission.admit().expect("the bound has room");
        frame.stop();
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

        for dialog in [5u8, 22] {
            let mut built = message(dialog);
            let triggered = dispatch.trigger(&mut built, Some(permit)).await;
            assert!(triggered.taken, "dialog {dialog} is one the arm takes");
            assert!(
                !triggered.delivered,
                "dialog {dialog}: the frame refused the post"
            );
            assert_eq!(
                admission.outstanding(),
                0,
                "dialog {dialog}: the refused post dropped the slot with it"
            );
            permit = admission.admit().expect("the bound has room");
        }
    }
}
