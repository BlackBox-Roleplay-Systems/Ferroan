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

// Ported to Rust for Ferroan from
//   Addons/OpenSim.Addons.Groups/GroupsModule.cs
//     (`OnGridInstantMessage` 721-753 and `GetActiveRootClient` 1466-1477)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: `GetActiveRootClient` answers a bool and not the client it
//   found, because the send that follows it (526 and 748) goes through Q754's
//   `Delivery` seam and needs the agent and not a handle; the walk of
//   `m_sceneList` is a frame request here and is awaited, where the pin's is a
//   call on the caller's own thread; 735's `OnInstantMessage(null, msg)` is not a
//   call here, that method returning at 347-348 with a null client and reaching no
//   arm of its switch; 728-732's eject notice is not ported, `HandleEjectNotice`
//   (658-674) belonging to the eject row and no Ferroan path reaching either; and
//   the message the arm forwards is `ferroan_scene`'s `OutboundMessage`, which
//   carries the same thirteen fields as the pin's `GridInstantMessage`
//   (`crates/ferroan-region/src/instant_message.rs` is the port of
//   `GridInstantMessage.cs` 35-48 and the two agree field for field) and is the
//   type the delivery seam already takes, so one type crosses 748 and 526.
// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q942 (row P5.28a): the delivery half of a group notice — `GetActiveRootClient`
//! as the seam both of the pin's two delivery sites reach, and
//! `OnGridInstantMessage`'s forward to a root avatar in this region.
//!
//! The pin calls `GetActiveRootClient` (1466-1477) from two places and both are
//! about one agent holding a viewer **in this process**: the create path's
//! fan-out at 524, which decides between `local.SendInstantMessage(msg)` at 526
//! and `away.Add(msg)` at 528, and the grid arm at 745, which decides between
//! `localClient.SendInstantMessage(msg)` at 748 and nothing. The two live in
//! different modules of the pin and in different crates here — the create path is
//! `crates/ferroan-region/src/group_notice_send.rs`, in the region binary, because
//! it reuses `group_notices::notice_im` and that is a module of the binary — so
//! the seam is a trait in the library and both reach it.
//!
//! Its body is `ScenePresence`'s three tests: not null, `!IsChildAgent` and
//! `!IsDeleted`. Ferroan holds one presence per agent on the frame, so the walk of
//! `m_sceneList` is one read, `TerrainFrame::seated`, and the three tests are
//! `Some` for the first and two, and `!seat.child && seat.actor` for the second —
//! the child rule the region's own arrival walk reads
//! (`crates/ferroan-region/src/light_share_push.rs`: `is_child` is
//! `child || !actor`, so a presence that was posed but never arrived is not a root
//! either, and `crates/ferroan-region/src/region_info_write.rs` names
//! the same two facts). A presence the frame no longer holds is the deleted one.
//!
//! # The subscription, and what the arm does not reach
//!
//! The pin subscribes this arm to `scene.EventManager.OnIncomingInstantMessage`
//! (`GroupsModule.cs` 177, the XmlRpcGroups copy of the same name subscribing at
//! 203) from `RegionLoaded`, gated at 130-131 by `m_groupsEnabled` and turned off
//! at 141-144 when the connector answers null. [`GroupNoticeSubscriber`] is that
//! subscription, and
//! [`crate::grid_instant_message::group_subscriber`] builds it while the groups
//! connector is registered: a message carrying dialog 32 or 3 **from a group**
//! that arrives over `grid_instant_message` is forwarded to the root avatar it
//! names, which is cases 11a-11e of
//! [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt)
//! reached through the production handler and not by calling the arm.
//!
//! **Q942's first finding was that this arm had no production caller**, and the
//! shape of the loss is worth recording because the reply hid it. The dispatch
//! point carried the text subscription alone, and `InstantMessageModule.cs`
//! 146-156's `default: return;` refuses dialog 32 and dialog 3 — neither is one of
//! the five the viewer shows — so a group notice arriving from another region was
//! acknowledged and dropped, and the answer the sending region got was the
//! presence search's (`MessageTransferModule.cs` 409), which is the pin's own
//! answer and reads as a delivery. An earlier revision of this file put the reason
//! in [D-Q666](../../../docs/decisions/D-Q666-the-grid-arm-waits-for-an-inbound-dispatch.md),
//! which deferred `InventoryTransferModule.OnGridInstantMessage` (413-513) to "the
//! row that lands an inbound `grid_instant_message` dispatch" and said that "an arm
//! ported beside them would inherit bounds no production path exercises end to
//! end". That dispatch has landed — Q868 built it, and
//! [`super::instant_message::MessageTransfer::accept_message`]'s production caller
//! is `crate::grid_instant_message`'s handler — so the deferral's own condition is
//! met and the arm is mounted on it. The inventory offer and the remote teleport
//! invitation are still Q907's, still unbuilt, and still what the warning line at
//! `crate::grid_instant_message` names when nothing took a message.
//!
//! What the arm does **not** reach is the away queue. 738-751 has none and 747's
//! null is the end of it, so a member outside this process is not this arm's to
//! queue; the create path's 527-531 is the queue, and it is P5.28b (Q768) and
//! depends on P4.30.
//!
//! The create path's own fan-out is the other door this row owns: a viewer's
//! `ImprovedInstantMessage` carrying dialog `GroupNotice` arrives on the circuit,
//! and 524's read is the same read 745's is.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use uuid::Uuid;

use ferroan_scene::instant_message::OutboundMessage;
use ferroan_scene::{FramePermit, TerrainFrame};

use crate::group_chat::{Delivery, DeliveryError};
use crate::incoming_message::{Outcome, Subscriber, outbound};
use crate::instant_message::GridInstantMessage;

/// `InstantMessageDialog.GroupInvitation`, 3, the other case the pin's switch at
/// 742-743 admits. Measured on the pin's own `UtopiaSkye.OpenMetaverse` 1.2.9
/// assembly and recorded twice in
/// [fixtures/group-notices/group-notices.txt](../../../fixtures/group-notices/group-notices.txt):
/// `env dialog_group_invitation=3`, which is what the enumeration answers, and
/// case 11b's `in dialog=3`, which is what the switch forwards.
///
/// A viewer never posts this one — nothing in `ferroan_client`'s dialog switch
/// reads it — and `ferroan_services::groups::hg` carries its own private copy of
/// the same measured value at 154 for the hypergrid service's own invitation, so
/// the two are not the same constant and neither is this one's to share. The
/// create path's dialog, 32, lives in `ferroan_client` beside the switch that
/// decodes it; this one lives here beside the only switch that reads it.
pub const DIALOG_GROUP_INVITATION: u8 = 3;

/// The eject notice's dialog. 728 compares against the number and not against an
/// enum member, and the fixture records the literal as `env
/// eject_notice_dialog_literal=210` for that reason.
///
/// **Not ported, and not this row's.** 730's `HandleEjectNotice` (658-674) belongs
/// to the eject row, the send half of which P5.27c (Q766) names, and no case in
/// the fixture reaches it:
/// [fixtures/group-notices/README.md](../../../fixtures/group-notices/README.md)
/// lists dialog 210 under "What this fixture does not carry". The test in
/// `on_grid_instant_message` below is kept so that a reader comparing this file
/// with the pin sees the branch and the reason it is empty, and so that a dialog
/// 210 arriving through the seam the row that mounts the dispatch installs is not
/// read as a notice by the switch under it.
const EJECT_NOTICE_DIALOG: u8 = 210;

/// `GetActiveRootClient` (1466-1477), as the seam both of its callers reach.
///
/// The pin answers an `IClientAPI` and its two callers call `SendInstantMessage`
/// on it (526, 748). Ferroan's send does not need the handle —
/// [`Delivery::send`] takes the agent and the message — so the seam answers only
/// the question the three tests at 1471 decide, and the send goes through Q754's
/// own seam, which is what bounds it and what the instant-message door already
/// posts through.
pub trait ActiveRoots: Send + Sync {
    /// Is there an active root client for `agent` in this region's scenes?
    ///
    /// Every way the read comes back without one answers `false`, which is what
    /// the pin's own walk answers when the agent is in no scene it holds: a frame
    /// that has stopped, an agent the frame holds no presence for, and a frame
    /// that cannot answer the request.
    fn is_root(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>>;

    /// Does `agent` hold a presence in this region's scenes at all, root or
    /// child?
    ///
    /// The same walk at 1469-1477 with its second test loosened, and the question
    /// `MessageTransferModule.SendInstantMessage` (140-181) asks of a message it
    /// is handing over rather than of a client it is addressing: 1471's
    /// `sp != null && !sp.IsDeleted` is the whole of it, and the root and the
    /// child are told apart only by *which* client the send goes to (163-172 and
    /// 174-180). [`Self::is_root`] is 1471's three tests and answers the child
    /// `false`; this answers it `true`, which is what the `ToRootOnly = false`
    /// default at `IMessageTransferModule.cs` 49 makes of a connected child — a
    /// recipient, reached before the grid is tried (`MessageTransferModule.cs`
    /// 174 and `HGMessageTransferModule.cs` 159). `GroupNoticeSender.cs` 90 calls
    /// the two-argument send and so takes that default, and
    /// [`crate::group_notice_away`]'s hand-over is where the question is asked
    /// (Q768's review, its second point).
    fn is_local(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>>;
}

/// [`ActiveRoots`] over the region's frame.
pub struct FrameRoots {
    frame: Arc<TerrainFrame>,
}

impl FrameRoots {
    /// The frame the login-scene closure is installed on, held as an `Arc` for the
    /// reason [`crate::group_chat::FrameDelivery::new`] gives: the frame holds no
    /// handle back on this module.
    pub fn new(frame: Arc<TerrainFrame>) -> Self {
        Self { frame }
    }
}

impl ActiveRoots for FrameRoots {
    fn is_root(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        Box::pin(async move {
            // 1469-1470: `scene.GetScenePresence(agentID)` over every scene the
            // module holds. Ferroan holds one frame per region and one presence
            // per agent on it, so the walk is one read.
            let seated = match self.frame.seated(agent) {
                Ok(pending) => pending.wait().await,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the group notice root read for {agent} failed: {error}"
                    );
                    return false;
                }
            };
            match seated {
                // 1471: `sp != null && !sp.IsChildAgent && !sp.IsDeleted`. The
                // deleted test is the presence's absence, and the child test is
                // `child || !actor` inverted, as the module doc names.
                Ok(Some(seat)) => !seat.child && seat.actor,
                Ok(None) => false,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the group notice root read for {agent} failed: {error}"
                    );
                    false
                }
            }
        })
    }

    fn is_local(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        Box::pin(async move {
            // 1469-1471's walk and its first test, `sp != null`: the frame holds
            // the presence, root or child, and the two are told apart only by
            // which client the send goes to. `Ok(None)` is 1471's `IsDeleted` and
            // an `Err` is a frame that cannot answer, and both are no recipient.
            match self.frame.seated(agent) {
                Ok(pending) => matches!(pending.wait().await, Ok(Some(_))),
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the group notice recipient read for {agent} failed: \
                         {error}"
                    );
                    false
                }
            }
        })
    }
}

/// The two seams a group notice's delivery needs, held together because the pin's
/// two delivery sites (524-526 and 745-748) use them as one pair: find the active
/// root, and send to it.
#[derive(Clone)]
pub struct GroupNoticeDelivery {
    roots: Arc<dyn ActiveRoots>,
    delivery: Arc<dyn Delivery>,
}

impl GroupNoticeDelivery {
    /// The root-client walk and the send.
    pub fn new(roots: Arc<dyn ActiveRoots>, delivery: Arc<dyn Delivery>) -> Self {
        Self { roots, delivery }
    }

    /// `GetActiveRootClient(member.AgentID)` (524) and
    /// `GetActiveRootClient(toAgentID)` (745).
    pub fn is_root(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.roots.is_root(agent)
    }

    /// [`ActiveRoots::is_local`], the transfer module's walk over a message it is
    /// handing over: a presence here, root or child.
    ///
    /// [`crate::group_notice_away`]'s hand-over asks this and not [`Self::is_root`].
    /// 524 asked the root question when it put the member on the away list, so
    /// what is left to ask at hand-off is whether the member arrived in the window
    /// between the two — as a child, which 524's read does not answer and
    /// `ToRootOnly = false` does, or as a root, which the window can also leave
    /// (Q768's review, its second point).
    pub fn is_local(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        self.roots.is_local(agent)
    }

    /// `local.SendInstantMessage(msg)` (526) and `localClient.SendInstantMessage(msg)`
    /// (748), through Q754's delivery, which takes one place from the region's
    /// budget of `region.group-chat-deliveries` and rides it on the frame's request
    /// until the packet is on the recipient's feed.
    ///
    /// The pin's call returns void and cannot fail: the client it found exists.
    /// Ferroan's can, for the two reasons [`DeliveryError`] names, and a caller
    /// that has already asked 524 or 745 is entitled to read an `Err` as the
    /// region stopping or as the budget being spent — both are logged and both
    /// leave the member with the line when the next one is sent, which is what
    /// 418's counterpart does with whatever `GetActiveClient` left it.
    pub fn send(&self, to: Uuid, message: &OutboundMessage) -> Result<(), DeliveryError> {
        self.delivery.send(to, message)
    }

    /// `GroupsModule.OnGridInstantMessage` (721-753): the forward of a grid
    /// instant message that came **from a group** to the root avatar it names, if
    /// this region holds one.
    ///
    /// Three of the pin's five statements are not here and each is named in the
    /// file header. 724's debug line is the module's `m_debugEnabled` and this
    /// row's gate is the connector's registration, which the caller reads. 728-732
    /// is the eject notice, which is not ported. And 735's
    /// `OnInstantMessage(null, msg)` is a call that answers nothing: that method
    /// returns at 347-348 on `remoteClient == null`, before the dialog chain at
    /// 358 and before the `GroupNotice` arm at 427, so a grid message is never
    /// *created* here — only forwarded. Case 11a's `connector_calls=-` and
    /// `notice_stored=0` are that return, and not the switch's.
    ///
    /// The message is forwarded as it arrived. The pin hands `msg` itself to
    /// `SendInstantMessage` and case 11a records `sent_is_the_same_object=1`, so
    /// nothing is re-stamped: no new timestamp, no new session id, no rewrite of
    /// `fromAgentID`. That is what distinguishes this arm from the create path's
    /// fan-out, where 522 builds a fresh `CreateGroupNoticeIM` per member and 523
    /// then overwrites its destination.
    ///
    /// The answer is [`Forwarded`] and not nothing, because a caller that has to
    /// say what happened to the message cannot read a `()` for four different
    /// outcomes. The pin's method returns void and its `EventManager.cs`
    /// 2130-2141 reads nothing back; the four are Ferroan's, and
    /// [`GroupNoticeSubscriber`] is what turns them into the answers the raise
    /// carries.
    pub async fn on_grid_instant_message(&self, msg: &OutboundMessage) -> Forwarded {
        // 728-732. The eject notice is not ported; the return is, so that a dialog
        // 210 arriving here is not read as a notice by the switch below.
        if msg.dialog == EJECT_NOTICE_DIALOG {
            return Forwarded::Refused;
        }
        // 735: `OnInstantMessage(null, msg)`, which answers at 347-348.
        // 738: `if (msg.fromGroup == true)`.
        if !msg.from_group {
            return Forwarded::Refused;
        }
        // 740-751's switch, whose two cases are 742's `GroupInvitation` and 743's
        // `GroupNotice`. Every other dialog — case 11c's 33, which the fixture's
        // own README names as one of the two Q771 owns — falls through to no case
        // and the arm ends.
        if msg.dialog != ferroan_client::DIALOG_GROUP_NOTICE
            && msg.dialog != DIALOG_GROUP_INVITATION
        {
            return Forwarded::Refused;
        }
        // 744-745: `UUID toAgentID = new UUID(msg.toAgentID);` and the walk.
        let to = msg.to_agent_id;
        if !self.is_root(to).await {
            // 747's null: the agent holds no root here, so the pin forwards
            // nothing. A member elsewhere is P5.28b (Q768) for a notice and is not
            // reached by this arm at all — 738-751 has no away queue.
            return Forwarded::NoRoot;
        }
        // 748. A refusal is logged and the arm ends, as 526's does.
        if let Err(error) = self.send(to, msg) {
            tracing::warn!("ferroan-region: group notice forward to {to} failed: {error:?}");
            return Forwarded::NotSent;
        }
        Forwarded::Sent
    }
}

/// What [`GroupNoticeDelivery::on_grid_instant_message`] did with the message it
/// was handed.
///
/// Four and not three, because the pin's one void return covers two different
/// silences and a caller has to tell them apart: 728-732, 738 and 740-751's
/// switch are the arm's **filter** declining a message, while 747's null is the
/// arm's **walk** finding nobody to hand it to. Both forward nothing and both
/// leave the message unedited, and the difference is only visible to a caller
/// that wants to know whether the region would have forwarded it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forwarded {
    /// 728-732's eject notice, 738's `msg.fromGroup == false`, or 740-751's
    /// switch finding no case — 11c's dialog 33. The arm's filter declined the
    /// message and edited nothing.
    Refused,
    /// 745's walk found no active root here, so 747 answered null and nothing was
    /// forwarded. The message is the event's and unedited, and the pin's reply is
    /// the presence search's either way.
    NoRoot,
    /// 748 forwarded it to the root avatar the message names.
    Sent,
    /// 748 could not, which the pin has no case for: its `SendInstantMessage`
    /// returns void on a client the walk found, and Ferroan's can refuse —
    /// [`DeliveryError`] names the two ways.
    NotSent,
}

/// `GroupsModule.cs` 177's
/// `scene.EventManager.OnIncomingInstantMessage += OnGridInstantMessage;`, as one
/// subscription of [`crate::incoming_message::Dispatch`].
///
/// The gate is the pin's `RegionLoaded` 130-131, `m_groupsEnabled`, which
/// 141-144 turns off when the connector answers null:
/// [`crate::groups::GroupsClient::registered`]. It is **not** 429-430's
/// `m_groupNoticesEnabled`, which gates the create path and not this — a region
/// with `[Groups] NoticesEnabled = false` still forwards a grid group notice,
/// because 177 subscribes regardless and 738-751 reads no notice switch.
///
/// The subscription holds no bound of its own and takes no slot. Its delivery
/// rides Q754's `Delivery` seam and the region's one delivery budget, because
/// 745's root read and 524's are the same read and neither carries the message's
/// place at the frame; `im.grid-inflight` therefore counts the handler's presence
/// question and not this arm's read, which
/// [`crate::incoming_message::Dispatch::trigger`] records.
pub struct GroupNoticeSubscriber {
    delivery: GroupNoticeDelivery,
}

impl GroupNoticeSubscriber {
    /// The two seams 745-748 reach as one pair.
    pub fn new(delivery: GroupNoticeDelivery) -> Self {
        Self { delivery }
    }
}

impl Subscriber for GroupNoticeSubscriber {
    fn receive<'a>(
        &'a self,
        message: &'a mut GridInstantMessage,
        _slot: &'a mut Option<FramePermit>,
    ) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
        Box::pin(async move {
            // 177's `msg` is the event's message and 748 hands it on unedited, so
            // the outbound is the message as the event holds it — whatever
            // subscriptions ahead of this one in the list have already written.
            // The text subscription's two edits (158-163) cannot have run on a
            // dialog this arm admits, since neither 32 nor 3 is one of the five
            // `PASSED_DIALOGS` holds, and the arm reads no other.
            let forwarded = self
                .delivery
                .on_grid_instant_message(&outbound(message))
                .await;
            match forwarded {
                // The pin's raise reads nothing back and its reply is the presence
                // search's, so a filter's refusal and a walk that found nobody
                // both leave the answer where it was.
                Forwarded::Refused | Forwarded::NoRoot => Outcome::Refused,
                Forwarded::Sent => Outcome::Taken,
                // The pin cannot fail at 748, so this is Ferroan's: the message
                // was taken and no delivery entered the frame, which is the one
                // case the handler answers `FALSE` for rather than with the
                // presence answer.
                Forwarded::NotSent => Outcome::Undelivered,
            }
        })
    }
}

#[cfg(test)]
mod tests;
