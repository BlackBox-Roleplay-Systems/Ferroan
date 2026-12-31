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
//! `RegionLoaded` 81-96. Its switch has six cases and this file ports the last
//! four. `InventoryAccepted` 5, `InventoryDeclined` 6, `TaskInventoryDeclined` 11
//! and `TaskInventoryAccepted` 10 share one body at 507-512 that reads no
//! inventory service, edits no field of `im` and posts the message it was given:
//! `user.ControllingClient.SendInstantMessage(im); break;`. The two offer cases
//! end at 506, and `default: break;` at 515-516 is the arm's refusal of every
//! dialog the switch does not name.
//!
//! The two offer cases are **not** here, and the reason is a shape the dispatch
//! point does not have. `InventoryOffered` 429-471 and `TaskInventoryOffered`
//! 472-506 each read the recipient's own copy — `scene.InventoryService.GetFolder`
//! at 445 or 483, `GetItem` at 457 or 491 — the offer returning silently when the
//! read answers null at 447-448 and 459-460, send a bulk update of only that
//! folder or item at 451 or 461, and then rewrite
//! `im.binaryBucket` in place before posting: 17 bytes of asset type and id at
//! 465-467 for the offer, one byte of asset type at 499-502 for the task. Three
//! things follow and none of them is a delivery. A read of the inventory service
//! is I/O, and the frame thread does none, so it needs a region-side worker and a
//! bounded queue of its own with a limit id of its own. A bulk update is a second
//! post ahead of the message, and `TerrainFrame::iar_bulk_update` carries no
//! guard, so the slot the handler holds has to straddle two posts. And a case
//! that returns at 431, 436, 447 or 459 took the message and delivered nothing,
//! which is neither [`Outcome::Taken`] — the fold reads that as delivered — nor
//! [`Outcome::Undelivered`], which the handler turns into a `FALSE` reply the pin
//! does not write: 402-411 already set `successful` from the presence search, so
//! the sending region is told `TRUE` whatever the arm decided. `docs/found/Q907.md`
//! names the row that owns them.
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
//! The three subscriptions take disjoint dialogs, and that is what makes their
//! order unobservable. `InstantMessageModule` 146-156 passes `[0, 41, 42, 20, 19]`
//! ([`PASSED_DIALOGS`](crate::instant_message::PASSED_DIALOGS)), this file's
//! inventory arm takes `[5, 6, 10, 11]` and its lure arm `[22, 25, 26]`, so no
//! message is posted twice and no subscription can starve another of the slot.
//! The pin's order is the module load order and is not recorded anywhere;
//! [`Dispatch::subscribe`](crate::incoming_message::Dispatch::subscribe) appends,
//! and [`crate::grid_instant_message::Handler::new`] appends the text subscriber
//! first, then the inventory arm, then the lure arm. `no_subscription_takes_a_dialog_the_text_module_passes`
//! below is the witness that the sets stay disjoint.
//!
//! Neither arm holds a bound of its own. Both post once per message with the slot
//! the handler already took, which is [`Admission`](crate::incoming_message::Admission)'s
//! `im.grid-inflight` count and no more, and neither reads a size from the
//! message: the bucket, the text and the parsed fields are bounded before the
//! raise by `check_inbound_text`, `decode_bucket` and `check_parsed` in
//! [`crate::instant_message`], and an untouched message posted to the viewer
//! carries the bytes the wire carried.

use std::sync::Arc;

use ferroan_scene::FramePermit;
use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_transfer::{
    DIALOG_INVENTORY_ACCEPTED, DIALOG_INVENTORY_DECLINED, DIALOG_TASK_INVENTORY_ACCEPTED,
    DIALOG_TASK_INVENTORY_DECLINED,
};

use crate::incoming_message::{Outcome, Subscriber, deliver_untouched};
use crate::instant_message::GridInstantMessage;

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
pub struct InventoryArm {
    frame: Option<Arc<TerrainFrame>>,
}

impl InventoryArm {
    pub fn new(frame: Option<Arc<TerrainFrame>>) -> Self {
        Self { frame }
    }
}

impl Subscriber for InventoryArm {
    fn receive(&self, message: &mut GridInstantMessage, slot: &mut Option<FramePermit>) -> Outcome {
        run(&ANSWERS, "an inventory answer", &self.frame, message, slot)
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
    fn receive(&self, message: &mut GridInstantMessage, slot: &mut Option<FramePermit>) -> Outcome {
        run(
            &INVITATIONS,
            "a teleport invitation",
            &self.frame,
            message,
            slot,
        )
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
    fn one_arm(arm: &dyn Subscriber, dialog: u8) -> (Outcome, bool, GridInstantMessage) {
        let admission = Admission::new();
        let mut slot = Some(admission.admit().expect("the bound has room"));
        let mut built = message(dialog);
        let outcome = arm.receive(&mut built, &mut slot);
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

    /// The three subscriptions' dialog sets are disjoint, so no message is posted
    /// twice and no arm can starve another of the slot. Every dialog the text
    /// module passes is refused by both arms here, and every dialog either arm
    /// takes is refused by the other.
    ///
    /// The first loop reads the three lists and the second two drive them, so a
    /// dialog added to one list and not the other reddens twice over: once as a
    /// claimed dialog and once as an arm that took a message it does not own.
    #[test]
    fn no_subscription_takes_a_dialog_the_text_module_passes() {
        let inventory = InventoryArm::new(None);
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
            let (outcome, held, built) = one_arm(&inventory, dialog);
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
            let (outcome, held, _) = one_arm(&lure, dialog);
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
            let (outcome, held, built) = one_arm(&lure, dialog);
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
            let (outcome, held, _) = one_arm(&inventory, dialog);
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
    #[test]
    fn a_dialog_neither_arm_takes_holds_its_slot() {
        for dialog in [0u8, 3, 19, 20, 41, 42, 250] {
            let arms: [&dyn Subscriber; 2] = [&InventoryArm::new(None), &LureArm::new(None)];
            for arm in arms {
                let (outcome, held, _) = one_arm(arm, dialog);
                assert!(
                    matches!(outcome, Outcome::Refused),
                    "dialog {dialog}: {outcome:?}"
                );
                assert!(held, "dialog {dialog} took the slot on a refusal");
            }
        }
    }

    /// The two offers the pin's switch takes at 429 and 472 and this file does not
    /// port are refused here, so an offer arriving from another region is recorded
    /// as untaken rather than posted as though its copy had been read. The pin
    /// answers `TRUE` for it either way — 402-411 set `successful` from the
    /// presence search — and so does the handler, whose `!triggered.taken` branch
    /// warns and leaves the reply alone.
    #[test]
    fn an_offer_is_refused_until_the_row_that_reads_the_copy_lands() {
        for dialog in [4u8, 9] {
            let (outcome, held, _) = one_arm(&InventoryArm::new(None), dialog);
            assert!(
                matches!(outcome, Outcome::Refused),
                "dialog {dialog}: {outcome:?}"
            );
            assert!(held, "dialog {dialog} took the slot on a refusal");
        }
    }

    /// The raise the three subscriptions share, walked in the order
    /// [`crate::grid_instant_message::Handler::new`] appends them. A dialog-5
    /// answer is refused by the text module at 146-156, taken by the inventory arm
    /// at 507-512 and refused by the lure arm at 207-210, so `invoked` is three
    /// and `taken` is true once.
    ///
    /// `delivered` is false because no frame is behind any of them, which is the
    /// pair the handler turns into `FALSE`; the production path that posts is
    /// `a_stopped_frame_answers_undelivered_and_holds_nothing` below and the end
    /// to end runs in `crates/ferroan-region/tests/grid_instant_message.rs`.
    #[test]
    fn the_three_subscriptions_walk_one_message_and_only_one_takes_it() {
        let mut dispatch = Dispatch::new();
        dispatch.subscribe(Arc::new(crate::incoming_message::TextSubscriber::new(None)));
        dispatch.subscribe(Arc::new(InventoryArm::new(None)));
        dispatch.subscribe(Arc::new(LureArm::new(None)));
        assert_eq!(dispatch.subscribers(), 3);

        let mut answer = message(5);
        let triggered: Triggered = dispatch.trigger(&mut answer, None);
        assert_eq!(triggered.invoked, 3, "2130-2134 walks the whole list");
        assert!(triggered.taken, "507-512 took the answer");
        assert!(!triggered.delivered, "no frame is behind the arm");
        assert_eq!(answer.timestamp, 1_700_000_000, "nothing edited the stamp");

        let mut invitation = message(22);
        let triggered = dispatch.trigger(&mut invitation, None);
        assert_eq!(triggered.invoked, 3);
        assert!(triggered.taken, "203-213 took the invitation");

        let mut text = message(0);
        let triggered = dispatch.trigger(&mut text, None);
        assert_eq!(triggered.invoked, 3);
        assert!(triggered.taken, "146-156 passed dialog 0");

        let mut nobody = message(3);
        let triggered = dispatch.trigger(&mut nobody, None);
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
        dispatch.subscribe(Arc::new(InventoryArm::new(Some(Arc::clone(&frame)))));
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
            let triggered = dispatch.trigger(&mut built, Some(permit));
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
