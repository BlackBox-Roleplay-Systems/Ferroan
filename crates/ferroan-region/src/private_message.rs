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
//   Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/MessageTransferModule.cs
//   Source/OpenSim.Framework/GridInstantMessage.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// `InstantMessageModule.cs` and `GridInstantMessage.cs` carry no file header. The
// repository LICENSE supplies the same BSD terms. Ferroan changes: Copyright
// (c) 2026 Ferroan contributors, SPDX-License-Identifier: MIT

//! A viewer's private instant message, and the one packet the region writes for
//! it (Q943, P6.52 of the phase 6 plan taken into Phase 5 as P5.119).
//!
//! `InstantMessageModule.OnInstantMessage` (141-190 at Pin10 `7dbaf74dd6`) is
//! the whole of a viewer's side of this: a `switch` that admits five dialogs and
//! returns for every other, `im.offline = 0` for a live client, a stamp for a
//! zero timestamp, the hand-over to `IMessageTransferModule.SendInstantMessage`,
//! and one reply when that hand-over reports a failure.
//! [`PrivateMessage::deliver`] is that method in its own order, and
//! [`PrivateMessage::accept`] is the gate in front of it.
//!
//! The hand-over is `MessageTransferModule.SendInstantMessage` (140-184), and of
//! its three arms this row builds the two the region can answer: a root avatar
//! here first, then the child agent the pin remembers at 164. The third —
//! `SendGridInstantMessageViaXMLRPC` at 183, the send to another region — is
//! **Q944** and is not here, so a recipient who is not in this region means the
//! message was not delivered and the sender gets the pin's answer for that. The
//! offline store is **Q869** (P6.29 and P6.30) and the mute list is **P6.38**;
//! with no mute service the pin's own `InstantMessageMuteCheck.IsMutedByRecipient`
//! is not reached either, and `MessageTransferModule.cs` 146-151 is the arm a
//! mute would have taken.
//!
//! Nothing here builds a second path to a viewer. The packet is
//! [`ferroan_scene::instant_message::viewer_message`], the port of
//! `LLClientView.SendInstantMessage` (1167-1256) that Q847's script door already
//! writes, and it rides [`TerrainFrame::deliver_instant_message`] with a place
//! taken from this module's per-recipient budget — the same permit Q754's group
//! chat fan-out rides, and the frame's loop gives it back in the iteration that
//! put the packet on the recipient's feed or gave the delivery up on.
//!
//! Both ends of a delivery are bound to a circuit and neither is looked up by
//! agent id when it is sent. `MessageTransferModule.cs` 160 selects the presence
//! and 168 writes through the `ControllingClient` that presence holds, in one
//! statement sequence on one thread, so the frame reads the presence and the
//! viewer in one iteration and answers `None` when either half is missing; and
//! `InstantMessageModule.cs` 181 replies to the client that raised
//! `OnInstantMessage`, so [`PrivateMessage::accept`] takes the sender's feed at
//! the post and carries it to [`PrivateMessage::answer`]. The second is Q368's
//! text-box shape (`ferroan_scene`'s `dialog_seats` 28-38): a uuid resolved again
//! at the answer names whichever viewer holds the key then, and a sender who
//! relogged while this packet sat in the queue holds a different one by then.
//!
//! Two divergences from the pin are deliberate and are recorded in
//! [docs/found/Q943.md](../../../docs/found/Q943.md). The first is the sender's
//! name: the pin sends `Util.FieldToString(MessageBlock.FromAgentName)`
//! unchanged, because `OnViewerInstantMessage`, which would replace it with the
//! client's own first and last name, is commented out at 134-140 — so a viewer
//! can put any name in front of another viewer, and Ferroan reproduces that
//! rather than fixing it, since a viewer depends on the wire and not on the
//! intent. The second is the failure reply's own ids, which is a Tranquillity
//! bug and has its own file under
//! [docs/tranquillity-bugs/](../../../docs/tranquillity-bugs/).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};
// The lookup count (Q943's review FIX 1), gated with the field that holds it, the
// reader and the one statement that raises it, so a non-test build carries none
// of the three and the workspace's `-D warnings` has nothing to call dead.
#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use uuid::Uuid;

use ferroan_client::{PrivateMessagePacket, is_answered_dialog, is_private_dialog};
use ferroan_diag::{Kind, drop_bound, refuse};
use ferroan_scene::instant_message::{OutboundMessage, viewer_message};
use ferroan_scene::terse::ViewerFeed;
use ferroan_scene::{AvatarPacket, Pending, TerrainFrame};

/// How many private-message packets one recipient may have under way in the
/// region (Q943): posted, and not yet on that recipient's feed or dropped. The
/// frame's request channel refuses nothing while its loop lives, so this is the
/// only count between a flood and the requests it names.
///
/// The slot is keyed on `MessageBlock.ToAgentID`, the recipient, and not on the
/// sender, so what this bounds is how much one viewer's feed can be given: a
/// flood aimed at one viewer spends that viewer's window and no other's. What it
/// does **not** bound is one sender's total, which is this many per recipient it
/// names, across up to [`MAX_VIEWERS_TRACKED`] recipients; the depth of the table
/// holding those budgets is `im.viewers-tracked`'s bound and not this one's.
///
/// Eight is the count `region.group-chat-posts` gives a group chat session's
/// lines in flight and `parcel.god-marks` gives a region's god-mark resolutions,
/// and a recipient handed eight at once is not a flood.
pub const MAX_UNDER_WAY_PER_RECIPIENT: usize = 8;

/// How many distinct recipients a region holds a place budget for at once
/// (Q943). The map's key comes from outside — it is `MessageBlock.ToAgentID` — so
/// its own depth is a bound like any other, and a sixty-fifth distinct recipient
/// is refused the way a recipient past [`MAX_UNDER_WAY_PER_RECIPIENT`] is
/// refused: the message is dropped, no task starts, the post is still answered
/// `Applied` and the readout names the limit. Sixty-four is the shape
/// `region.agent-caps` and `region.inbound-retry` give a per-viewer table, and
/// the map empties itself as each recipient's last packet lands, so the bound is
/// on concurrency and not on how many viewers a region has served. The constant
/// keeps the limit id's word — `im.viewers-tracked` is stable and is not renamed
/// with it — and the id's own file names the recipient.
pub const MAX_VIEWERS_TRACKED: usize = 64;

/// How many accepted deliveries one region may hold for [`Lane`]'s worker before
/// a post is refused (Q943), with the `im.delivery-queue` readout.
///
/// The pin raises the handler on the sending client's own packet worker
/// (`LLClientView.cs` 555 and 8546 at Pin10 `7dbaf74dd6`, so 786 queues it),
/// runs one action at a time (`JobEngine.cs` 71, 225, 246) and bounds that
/// worker's queue at 5000 per client, dropping the job past it behind one log
/// line (`JobEngine.cs` 66, 187, 205-215). Ferroan keeps the shape — one queue,
/// one worker, concurrency one, refuse past the bound — and not the depth, for
/// the two reasons [`Lane`] gives: its one worker serves every circuit in the
/// region and not one client, and a queued delivery already holds its
/// recipient's place, so [`MAX_UNDER_WAY_PER_RECIPIENT`] caps what one recipient
/// can put in the queue. Thirty-two is therefore four recipients' whole place
/// budgets, and a region queueing past that is queueing deliveries faster than
/// its one worker can put them on feeds.
pub const DELIVERY_QUEUE: usize = 32;

const ROUTE_UNDER_WAY: &str = "private-message-under-way";
const ROUTE_VIEWERS: &str = "private-message-viewers";
const ROUTE_DELIVERY_QUEUE: &str = "private-message-delivery-queue";

/// What one message did, read off the outcome and not off a packet: the pin
/// gives the sender nothing to read either, and the only thing a viewer is ever
/// told is the reply [`PrivateMessage::answer`] puts on its feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The dialog is outside the module's five and 146-156 returned before the
    /// offline byte was cleared. The circuit does not post one of these, and the
    /// switch is repeated here so a caller that reaches the module another way
    /// is refused the same way.
    Dialog,
    /// `MessageBlock.ToAgentID` was nil. `MessageTransferModule.cs` 143-144
    /// returns before any callback runs, so nothing is delivered **and no answer
    /// follows**: the sender is given nothing at all, which is the one failure
    /// the pin does not reply to.
    NoRecipient,
    /// A presence here took the packet, root first and then the child the pin
    /// remembers at 164. `child` says which of the two arms delivered; the
    /// pin's callback does not tell them apart, since both answer `true`.
    Delivered { child: bool },
    /// Nobody here, and the grid arm is Q944: the message was not delivered.
    /// `answered` is the pin's own answer to the sender, true for
    /// `MessageFromAgent` and `BusyAutoResponse` and false for the other three.
    NotHere { answered: bool },
    /// The frame refused the request, which is a region that is stopping. The
    /// pin has no case for it, because it reads the scene it is standing in.
    Stopped,
}

/// A viewer's private messages for one region (Q943).
///
/// A clone is the same module and not a second one: the frame and the place
/// budget live behind `Arc`s, so every handle a caller holds spends from the same
/// counter, which is what [`ferroan_region::group_chat::DeliveryBudget`] says of
/// itself for the same reason.
#[derive(Clone)]
pub struct PrivateMessage {
    frame: Arc<TerrainFrame>,
    /// `RegionID` (`GridInstantMessage.cs` 98): the configured region id, the
    /// value [`ferroan_region::group_chat::Identity`] is built from. The circuit
    /// holds the viewer's packet and not the region's `RegionInfo`, so this is
    /// read here and not in the client, and it is the region's own uuid rather
    /// than a row's: `main.rs`'s `im_region_id_of` records that a stored row is
    /// looked up by that id, so `row.region_id` equals `config.id` when a row
    /// exists.
    region_id: Uuid,
    viewers: Arc<Mutex<Viewers>>,
    /// Tests only (Q943's review FIX 1): how many sender-feed lookups this module
    /// has posted onto the frame's request channel since it was built.
    ///
    /// It is the only observation the full-queue check has. The frame's request
    /// channel is unbounded — `scene_open.rs` opens it with `mpsc::channel()` and
    /// no capacity, and [`TerrainFrame::seated_feed`] posts through a
    /// `Sender::send` that refuses nothing while the loop lives — it carries no
    /// readout and no depth, and nothing outside this module can see what went
    /// onto it, so a check that a refused post put nothing there has to count
    /// what the module put there. The count is an `Arc` so a clone is the same
    /// count, which is what lets the lane's own module and any [`Accepted`] a
    /// test holds read one number; `lookups_posted` is the reader.
    #[cfg(test)]
    lookups: Arc<AtomicU64>,
}

#[derive(Default)]
struct Viewers {
    slots: HashMap<Uuid, Arc<Slot>>,
}

/// One recipient's places, and how many of them are held.
///
/// `places` is an `Arc` and not the semaphore itself because
/// [`Semaphore::try_acquire_owned`] takes the permit out of an `Arc<Semaphore>`,
/// which is what lets a place outlive the table it was taken from and ride the
/// frame request as an opaque guard.
struct Slot {
    places: Arc<Semaphore>,
    held: AtomicUsize,
}

impl PrivateMessage {
    /// A module over one region's frame. `region_id` is `config.id`, the same
    /// configured region id [`ferroan_region::group_chat::Identity`] is built
    /// from.
    pub fn new(frame: Arc<TerrainFrame>, region_id: Uuid) -> Self {
        Self {
            frame,
            region_id,
            viewers: Arc::new(Mutex::new(Viewers::default())),
            #[cfg(test)]
            lookups: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Tests only (Q943's review FIX 1): how many sender-feed lookups this module
    /// has posted onto the frame's request channel, and the reader
    /// [`PrivateMessage`] gives the full-queue check for the reason its own field
    /// gives.
    #[cfg(test)]
    fn lookups_posted(&self) -> u64 {
        self.lookups.load(Ordering::Relaxed)
    }

    /// The sender's feed, asked for at the post site (Q943).
    ///
    /// [`TerrainFrame::seated_feed`] and the count beside it. The count is raised
    /// here and nowhere else, so it is exactly the number of lookups this module
    /// put on the frame's channel: the channel is unbounded, carries no readout
    /// and no depth, and a check that a refused post added nothing to it has to
    /// be able to see what a post that was not refused added.
    fn sender_feed(&self, agent: Uuid) -> Option<Pending<Option<Arc<ViewerFeed>>>> {
        #[cfg(test)]
        self.lookups.fetch_add(1, Ordering::Relaxed);
        self.frame.seated_feed(agent).ok()
    }

    /// The gate in front of [`Self::deliver`]: one of the recipient viewer's
    /// places for this message, or `None` when that recipient already holds every
    /// place it may hold or the region holds no place for one more recipient.
    ///
    /// Taking the place here and not inside [`Self::deliver`] is what keeps the
    /// gate ahead of the queue: a message that cannot get a place is refused at
    /// the post site, so a flood costs one map lookup and one readout per packet
    /// and never fills [`Lane`]'s queue. The place is keyed on the **recipient**
    /// and not on the sender, because what the bound counts is what one viewer
    /// can have under way on its own feed, and because the place is the permit
    /// the frame gives back once the packet is there.
    ///
    /// A refusal has no counterpart at the pin, which bounds nothing and so
    /// refuses nothing. The packet is dropped and none is queued, and the post is
    /// still answered `Applied`, because the pin's handler is void and a viewer is
    /// owed no answer to its own packet. The reply the pin's callback writes for a
    /// message it could not deliver is [`Self::answer`]'s, and it belongs to
    /// [`Self::deliver`] and not to this.
    ///
    /// The post is also where the sender's feed is taken, and not where the reply
    /// is written. `InstantMessageModule.cs` 181 at Pin10 writes the reply to the
    /// `LLClientView` that raised `OnInstantMessage`, and between the post and
    /// the reply this module sits in a queue and spends two frame round trips, so
    /// a sender who relogs in that window has a different client by the time the
    /// reply is built. Asking the frame here and carrying the answer is the shape
    /// Q368's text box uses for the same deferral (`ferroan_scene`'s
    /// `dialog_seats` 28-38): the feed is taken at the call, and a uuid resolved
    /// again at the answer names whichever viewer holds the agent's key then.
    pub fn accept(&self, packet: PrivateMessagePacket) -> Option<Accepted> {
        if !is_private_dialog(packet.dialog) {
            // 146-156 returns before the offline byte is cleared and before the
            // transfer module is called, so no place is taken for one.
            return None;
        }
        let place = self.take_place(packet.to_agent)?;
        // The request is posted before the packet is queued and never waited on
        // here: the frame answers it in the order it was asked, so a viewer that
        // relogs after this post is a relog the frame applies after the feed has
        // been handed back. A refused request is the region stopping, and the
        // reply is then owed to nobody.
        //
        // [`Self::sender_feed`] rather than the frame directly, so the post is
        // counted for [`Lane::post`]'s full-queue check. It is posted only once
        // that check has reserved room, which is the review FIX 1 this order
        // exists for.
        let origin = self.sender_feed(packet.from_agent);
        Some(Accepted {
            module: self.clone(),
            packet,
            place,
            origin,
        })
    }

    /// Run one accepted message: 146-190 in the pin's own order, then the
    /// hand-over's two local arms and the reply the callback owes.
    ///
    /// `origin` is the sender's feed, taken at the post by [`Self::accept`], and
    /// it is spent on the reply alone. A delivery that reaches the recipient does
    /// not read it, and the [`Pending`] is dropped unwaited: the frame has
    /// already answered, so nothing is left held.
    async fn deliver(
        &self,
        packet: PrivateMessagePacket,
        place: Place,
        origin: Option<Pending<Option<Arc<ViewerFeed>>>>,
    ) -> Outcome {
        // 143-144: `if (m_TransferModule == null) return;`. Ferroan's transfer
        // module is the frame and a region always has one, so this is never the
        // refusal; `InstantMessageModule.RegionLoaded` (77-97) logs "No message
        // transfer module, IM will not work!" once at startup in the pin's case.
        //
        // 146-156: the dialog switch. `accept` already filtered, and the switch
        // is here too so the module holds the pin's own filter and a caller that
        // reaches it another way is refused the same way.
        if !is_private_dialog(packet.dialog) {
            return Outcome::Dialog;
        }
        // 158-159: `if (client != null) im.offline = 0;`. Every packet this
        // module is reached from carries a client — the circuit posts one per
        // authenticated connection — so the byte is 0 whatever the viewer sent
        // and the `!= 0` the handler read at `LLClientView.cs` 9143 goes no
        // further. `OnGridInstantMessage` (196-204) passes a null client and so
        // keeps the byte; that is the grid path and not this row's.
        let offline = 0;
        // 162: `if (im.timestamp == 0) im.timestamp = (uint)Util.UnixTimeSinceEpoch();`.
        // The handler's `addTimestamp` at `LLClientView.cs` 9146 already stamped
        // one, so the test holds for a message built without it — the grid path,
        // and the reply this module builds at 181-187 — and not for a viewer's.
        let timestamp = unix_seconds();

        // `MessageTransferModule.cs` 143-144: a nil recipient returns before any
        // callback, so nothing is delivered and no answer follows.
        if packet.to_agent.is_nil() {
            return Outcome::NoRecipient;
        }

        // `GridInstantMessage.cs` 97, the estate parent the scene constructor
        // stamps. The pin reads it per message and not per region start, because
        // `LLClientView.cs` 9135 builds one message per line, so this asks the
        // frame per message and an estate whose parent changes is followed on the
        // next one. It is read before the presence and not after it, which is the
        // pin's order as well: 9135 stamps the message from the client's own scene
        // and 9148 then raises `OnInstantMessage`, whose transfer module runs the
        // presence loop at `MessageTransferModule.cs` 153-173. An earlier pass of
        // this row read it after the seat and before the send, which left the
        // presence and the destination two round trips apart.
        let parent_estate_id = match self.parent_estate().await {
            Some(id) => id,
            None => {
                tracing::debug!(
                    "ferroan-region: the frame did not answer the estate parent, so a private \
                     message carries the stock default"
                );
                0
            }
        };

        // `GridInstantMessage.cs` 74-103, the twelve-argument constructor's
        // fields, and `LLClientView.cs` 1167-1256's write of them.
        let message = OutboundMessage {
            from_agent_id: packet.from_agent,
            from_agent_name: packet.from_agent_name,
            to_agent_id: packet.to_agent,
            dialog: packet.dialog,
            from_group: packet.from_group,
            message: packet.message,
            im_session_id: packet.session,
            offline,
            position: packet.position,
            binary_bucket: packet.bucket,
            parent_estate_id,
            region_id: self.region_id,
            timestamp,
        };
        // 168 and 177: `sp.ControllingClient.SendInstantMessage(im)`, whose bytes
        // `LLClientView.SendInstantMessage` writes and whose 191-byte datagram a
        // C# standalone's own capture witnesses
        // (`fixtures/trailing/improved-instant-message.bin`).
        let outbound = viewer_message(&message);
        // The presence and the feed the packet goes to are read in one iteration
        // of the frame's loop, as 160 reads `GetScenePresence` and 168 writes
        // through the client that presence holds. Two requests would leave those
        // two reads a round trip apart, and a recipient whose circuit closed and
        // came back in between would be reported delivered to a presence this
        // packet never reached.
        //
        // The place rides the request as an opaque guard and the frame's loop
        // gives it back once the packet is on the recipient's feed — or once the
        // delivery has been given up on, since a packet that reached nobody is not
        // sent again — the permit Q754's fan-out rides. An `Err` here consumes the
        // request and so gives it back at once, which is the closed frame's case:
        // nothing is left held by a region that is stopping.
        let seat = match self.frame.deliver_instant_message(
            packet.to_agent,
            Box::new(outbound),
            Some(Box::new(place) as Box<dyn Send>),
        ) {
            Ok(pending) => pending,
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the private message to {} was not posted, the frame's \
                     channel is closed: {error}",
                    packet.to_agent
                );
                return Outcome::Stopped;
            }
        };
        // 153-173: a root avatar here first, `scene.GetScenePresence(toAgentID)`
        // at 160 with the `IsDeleted` skip at 161; the remembered child at 164 is
        // the same answer read for `IsChildAgent`, and 174-180 is its send.
        match seat.wait().await {
            Ok(Some(seat)) => Outcome::Delivered { child: seat.child },
            // No presence here, or a presence with no viewer to write to; either
            // way the packet reached nobody.
            //
            // 183: `SendGridInstantMessageViaXMLRPC`. Q944 is the send to another
            // region and it is not here, so with no presence-service entry and no
            // undelivered handler installed (Q869), `HandleUndeliverableMessage`
            // (186-205) falls through to `result(false)` at 204, and the callback
            // at 166-189 answers the sender when the dialog is one of the two it
            // answers.
            Ok(None) => {
                let answered = is_answered_dialog(packet.dialog);
                if answered {
                    self.answer(packet.from_agent, packet.to_agent, origin)
                        .await;
                }
                Outcome::NotHere { answered }
            }
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the frame did not answer the delivery of a private message \
                     to {}: {error}",
                    packet.to_agent
                );
                Outcome::Stopped
            }
        }
    }

    /// `InstantMessageModule.cs` 181-187: the reply to a sender whose message
    /// could not be delivered.
    ///
    /// The callback returns without an answer for `StartTyping`, `StopTyping`
    /// and `MessageFromObject` (173-176), and for a null client, which is the
    /// grid path. What it builds is the eight-argument `GridInstantMessage`
    /// constructor at `GridInstantMessage.cs` 105-112: no scene, so
    /// `ParentEstateID` stays 0 and `RegionID` stays the nil guid (95-99),
    /// `fromGroup` false, `imSessionID` the sender xored with the recipient, an
    /// empty bucket and a fresh timestamp. `LLClientView.SendInstantMessage`'s
    /// own gate at 1172 is `Scene.Permissions.CanInstantMessage`, whose only
    /// subscriber is `PermissionsModule.cs` 1520-1522's `return true; // we
    /// still did not define this`, so it refuses nothing.
    ///
    /// The reply carries no place of its own: the post that caused it already
    /// took one of the **recipient's** places at the gate, before any task
    /// started, so a failure spends nothing further. What bounds the reply is a
    /// different budget, because it runs to the sender and not to the recipient
    /// it could not reach — `region.avatar-packets` (4,096 waiting packets per
    /// viewer) on the sender's own feed — which is the bound this send reports
    /// through and not a new one.
    async fn answer(
        &self,
        from_agent: Uuid,
        to_agent: Uuid,
        origin: Option<Pending<Option<Arc<ViewerFeed>>>>,
    ) {
        let reply = OutboundMessage {
            // 182: `new UUID(im.fromAgentID)` — the sender's own id, on a packet
            // the sender's own client receives. See the file header.
            from_agent_id: from_agent,
            from_agent_name: ferroan_client::SYSTEM_NAME.to_owned(),
            // 183: `new UUID(im.toAgentID)` — the recipient who was not here.
            to_agent_id: to_agent,
            dialog: ferroan_client::DIALOG_BUSY_AUTO_RESPONSE,
            from_group: false,
            message: ferroan_client::UNDELIVERED_TEXT.to_owned(),
            // 110: `_fromAgentID ^ _toAgentID`, the eight-argument constructor's
            // session id. Nil here, so `viewer_message` writes the same xor at
            // `LLClientView.cs` 1196-1200.
            im_session_id: Uuid::nil(),
            offline: 0,
            // 186: `new Vector3()`.
            position: [0.0; 3],
            // 110: `Array.Empty<byte>()`.
            binary_bucket: Vec::new(),
            parent_estate_id: 0,
            region_id: Uuid::nil(),
            // 101-102 through the handler's `addTimestamp`, which the
            // eight-argument constructor passes as `true` at 110.
            timestamp: unix_seconds(),
        };
        // 181-187: `client.SendInstantMessage(...)`, and `client` is the circuit
        // that posted. Its feed was taken at the post and carried here
        // ([`Self::accept`]), and the agent's id is not looked up again: a sender
        // who relogged while this packet was queued holds a different client by
        // now, and 181 writes to the one that raised the event and not to
        // whichever one holds the key when the reply is built.
        let sender = reply.from_agent_id;
        let outbound = viewer_message(&reply);
        let Some(feed) = (match origin {
            Some(pending) => pending.wait().await.ok().flatten(),
            None => None,
        }) else {
            // The post could not ask, or the sender's circuit was already gone
            // when the frame answered. The pin's client is closed in that case and
            // its send writes nowhere, so the reply is dropped here rather than
            // handed to the circuit that replaced it.
            tracing::debug!(
                "ferroan-region: the not-logged-in answer for a private message from {sender} was \
                 not written: the sender's circuit is gone"
            );
            return;
        };
        // Written from here and not through the frame, which is what Q368's
        // `ViewerDoor::deliver_to` does with the feed it holds at the call: the
        // send wakes the circuit and runs under no lock the frame thread takes.
        feed.send_avatar_packet(AvatarPacket::InstantMessage(Box::new(outbound)));
    }

    /// `GridInstantMessage.cs` 97, `scene.RegionInfo.EstateSettings.ParentEstateID`.
    ///
    /// `None` is the frame's request channel closed or a frame that stopped
    /// before it answered, which is the one case and the same region stopping.
    async fn parent_estate(&self) -> Option<u32> {
        let pending = self.frame.region_info_state().ok()?;
        let (model, _) = pending.wait().await.ok()?;
        Some(model.estate.parent_estate_id)
    }

    /// One of `agent`'s places, or `None` when it holds every one or the region
    /// holds no place for one more viewer. Never waits.
    ///
    /// The count goes up under the table's lock and the permit is taken outside
    /// it, so a flood of packets serialises on one map lookup and not on a
    /// semaphore. The rollback when the permit is refused runs outside the lock,
    /// and no slot can leave the table in that window: a slot leaves only when
    /// its count reaches zero, and this thread's own count is one of the reasons
    /// it has not. A refusal whose own decrement is the one that brings the count
    /// down takes the slot out there and then, through the same [`release_slot`]
    /// a place's release uses; without it the slot would stay in the table with
    /// nothing under way, because every release that went out meanwhile had read
    /// this thread's count and returned.
    fn take_place(&self, agent: Uuid) -> Option<Place> {
        let viewers = Arc::clone(&self.viewers);
        let slot = {
            let mut table = viewers.lock().unwrap_or_else(PoisonError::into_inner);
            if table.slots.len() >= MAX_VIEWERS_TRACKED && !table.slots.contains_key(&agent) {
                drop_bound(
                    ferroan_diag::IM_VIEWERS_TRACKED,
                    Kind::Hard,
                    MAX_VIEWERS_TRACKED as u64,
                    (MAX_VIEWERS_TRACKED + 1) as u64,
                    ROUTE_VIEWERS,
                );
                return None;
            }
            let slot = table
                .slots
                .entry(agent)
                .or_insert_with(|| {
                    Arc::new(Slot {
                        places: Arc::new(Semaphore::new(MAX_UNDER_WAY_PER_RECIPIENT)),
                        held: AtomicUsize::new(0),
                    })
                })
                .clone();
            slot.held.fetch_add(1, Ordering::AcqRel);
            slot
        };
        match slot.places.clone().try_acquire_owned() {
            Ok(permit) => Some(Place {
                viewers,
                agent,
                slot,
                permit: Some(permit),
            }),
            Err(_) => {
                // The refusal hands its count back, and the question a place's
                // release asks of the count it leaves is the same question: zero
                // means this was the last holder and the slot leaves the map.
                // It is not always a place that leaves one, because this
                // decrement can be the last: the count went up under the table's
                // lock before the permit was tried, so every place that went out
                // meanwhile read another holder and returned at the release's own
                // `held > 1` test without looking at the map.
                let held = slot.held.fetch_sub(1, Ordering::AcqRel);
                if held == 1 {
                    release_slot(&viewers, agent, &slot);
                }
                drop_bound(
                    ferroan_diag::IM_VIEWER_UNDER_WAY,
                    Kind::Hard,
                    MAX_UNDER_WAY_PER_RECIPIENT as u64,
                    (MAX_UNDER_WAY_PER_RECIPIENT + 1) as u64,
                    ROUTE_UNDER_WAY,
                );
                None
            }
        }
    }
}

/// One accepted private message: the packet, its viewer's place already taken,
/// and the sender's feed already asked for.
///
/// [`Lane`] holds one of these per queued post and its worker runs them in the
/// order they were posted. The place is taken at the post site and not by the
/// worker, for the reason [`PrivateMessage::accept`] gives, and so is the feed
/// the failure reply is written to: both are bound to the circuit that posted,
/// and the worker runs later, after a queue and two frame round trips.
pub struct Accepted {
    module: PrivateMessage,
    packet: PrivateMessagePacket,
    place: Place,
    origin: Option<Pending<Option<Arc<ViewerFeed>>>>,
}

impl Accepted {
    /// Run the message. The place rides the delivery and is given back when the
    /// packet is on the recipient's feed, or at once when nothing was delivered.
    pub async fn deliver(self) -> Outcome {
        let Self {
            module,
            packet,
            place,
            origin,
        } = self;
        module.deliver(packet, place, origin).await
    }
}

/// One region's ordered lane for private-message deliveries (Q943).
///
/// One lane is one queue and one worker, and the worker runs the accepted
/// packets in the order they were posted. That order is the pin's: the handler
/// is raised on the sending client's own packet worker — `LLClientView.cs` 8546
/// at Pin10 `7dbaf74dd6` registers `ImprovedInstantMessage` async, 786 queues
/// the async handlers on `m_asyncPacketProcess`, and 555 builds that per client —
/// and that worker runs one action to completion before taking the next
/// (`JobEngine.cs` 71, 225, 246), so a viewer's second packet is not taken
/// before its first is finished. A region that spawned a task per packet instead
/// let six numbered packets from one viewer reach the recipient 0, 2, 1, 3, 4,
/// 5, and the recipient read a text before the stop-typing that preceded it.
///
/// The lane is per **region** and not per circuit, which is the one place it
/// departs from the pin's shape. The pin's worker belongs to one client, so two
/// clients' handlers do run at the same time there; here one worker serves every
/// circuit, so two senders' messages are ordered between them as well as within
/// one. The order a viewer can observe is its own circuit's, and that is kept;
/// the concurrency between circuits is not, and the departure is recorded in
/// [docs/found/Q943.md](../../../docs/found/Q943.md).
///
/// The worker is one task for the life of the region, and it ends when the
/// queue is closed *and* drained: `mpsc::Receiver::recv` answers `None` only
/// once every sender is gone and the buffer holds nothing more, so a region
/// that stops with deliveries still queued runs them first. Each of those then
/// meets a frame that is going away — [`Accepted::deliver`] answers
/// [`Outcome::Stopped`] once the frame's channel is closed — and the worker
/// drops the outcome, so a sender is owed nothing either way. Nothing is
/// detached per packet, so a flood costs the queue its bound and no more.
#[derive(Clone)]
pub struct Lane {
    module: PrivateMessage,
    jobs: mpsc::Sender<Accepted>,
}

impl Lane {
    /// One lane over one module and the queue its worker will drain, the split
    /// `region_info_write::spawn_write_worker` gives: the queue is made here and
    /// the worker is started by [`Self::start`], so a test can fill the queue
    /// with nothing draining it.
    pub fn queued(module: PrivateMessage) -> (Self, mpsc::Receiver<Accepted>) {
        let (jobs, inbox) = mpsc::channel::<Accepted>(DELIVERY_QUEUE);
        (Self { module, jobs }, inbox)
    }

    /// Start one region's lane over one module. The caller must be inside a
    /// runtime, which the region's dispatch is.
    pub fn start(module: PrivateMessage) -> Self {
        let (lane, inbox) = Self::queued(module);
        tokio::spawn(run_deliveries(inbox));
        lane
    }

    /// One viewer's packet: the room, the gate, then the queue.
    ///
    /// [`PrivateMessage::accept`] runs here and not in the worker, so a packet
    /// whose recipient has no place left is refused at the post site under
    /// `im.viewer-under-way`'s or `im.viewers-tracked`'s readout and never
    /// reaches the queue — both bounds keep the meaning their own files give
    /// them, and a flood is stopped at the gate rather than by filling the
    /// queue. A packet that is accepted and then cannot be queued is refused
    /// under `im.delivery-queue`'s and dropped. Neither is answered: the pin's
    /// handler is void and a viewer is owed no answer to its own packet.
    ///
    /// The room is reserved **before** the gate runs, and the sender's feed is
    /// looked up only once room exists (Q943's review FIX 1). `accept` posts that
    /// lookup onto the frame's request channel, which is unbounded —
    /// `crates/ferroan-scene/src/frame/scene_open.rs` 297 opens it with
    /// `mpsc::channel()` and no capacity, and the send refuses nothing while the
    /// frame's loop lives — so with the gate in front, a full queue and a
    /// recipient with a place free put one request on that channel for every
    /// packet the queue then refused, and the release of the recipient's place did
    /// not take the request back. Repeated messages to such a recipient grew the
    /// frame's backlog without limit while the delivery queue was full, which is
    /// the one thing [`MAX_UNDER_WAY_PER_RECIPIENT`] exists to prevent: the
    /// channel is the only path from a viewer's packet to a request the frame
    /// answers, and it refuses nothing. Reserving first makes a refusal cost the
    /// frame nothing at all — the permit is dropped when the gate refuses and the
    /// room comes back with it.
    ///
    /// The two bounds are therefore reached in the other order from the one this
    /// lane's doc gives, and where both would fire `im.delivery-queue` now reports
    /// and `im.viewer-under-way` does not. That is the review's order and it is
    /// the order a flood meets: the queue is the bound that stops the frame
    /// backlog, and the under-way count still bounds what one recipient can have
    /// queued at once, which is what its own file says it does. The gate's two
    /// refusals run ahead of the lookup as they always did and post nothing.
    pub fn post(&self, packet: PrivateMessagePacket) {
        // The module's own switch first (146-156), so a packet outside the five
        // reserves no room and reports nothing, as it did before the reserve was
        // added. `accept` runs the same switch again for a caller that reaches the
        // module another way.
        if !is_private_dialog(packet.dialog) {
            return;
        }
        // `try_reserve` answers `Closed` for a channel whose worker is gone and
        // `Full` for one at its bound, which are the two errors `try_send` used to
        // answer here; the difference is that the permit is now held across the
        // gate, so nothing is posted for a packet that has no room.
        let room = match self.jobs.try_reserve() {
            Ok(room) => room,
            Err(mpsc::error::TrySendError::Full(())) => {
                refuse(
                    ferroan_diag::IM_DELIVERY_QUEUE,
                    Kind::Hard,
                    DELIVERY_QUEUE as u64,
                    (DELIVERY_QUEUE + 1) as u64,
                    ROUTE_DELIVERY_QUEUE,
                );
                return;
            }
            Err(mpsc::error::TrySendError::Closed(())) => {
                tracing::warn!(
                    "ferroan-region: the private-message delivery worker is gone; the packet was dropped"
                );
                return;
            }
        };
        // A refusal here gives the room back through the permit's drop, and no
        // frame request was posted for this packet: `accept` posts it only after
        // the place is taken, and the place is what failed.
        let Some(accepted) = self.module.accept(packet) else {
            return;
        };
        // The permit is infallible once held, so the queue and the gate are both
        // past and there is nothing left to refuse.
        room.send(accepted);
    }
}

/// [`Lane`]'s worker: one delivery at a time, in the order the packets were
/// posted.
///
/// The one-at-a-time is the pin's and not an accident of the loop. Its worker
/// takes a job and runs `currentJob.Action()` to completion before it takes the
/// next (`JobEngine.cs` 225, 246 at Pin10 `7dbaf74dd6`), with a concurrency of
/// one (71), so a viewer's second packet is not taken before its first is
/// finished. A lane that spawned a task per queued packet would keep the queue's
/// order and still deliver out of it, which is the shape the review found: six
/// numbered packets from one viewer reached the recipient 0, 2, 1, 3, 4, 5 and
/// the recipient read a text before the stop-typing that preceded it.
///
/// The loop ends when the queue is closed and drained, which is shutdown. A
/// delivery already queued still runs, and answers [`Outcome::Stopped`] once
/// the frame's own channel is closed; the outcome is dropped because the pin's
/// handler is void and a viewer is owed no answer to its own packet.
async fn run_deliveries(mut inbox: mpsc::Receiver<Accepted>) {
    while let Some(accepted) = inbox.recv().await {
        let _outcome = accepted.deliver().await;
    }
}

/// One recipient's place for a private message under way (Q943).
///
/// It is the permit [`PrivateMessage::accept`] takes and the guard
/// [`PrivateMessage::deliver`] rides, and it gives the recipient's slot back to
/// the map when the last one goes. The slot's key is `MessageBlock.ToAgentID`, an id
/// from outside, so a region that kept one slot per id it had ever seen would
/// hold an unbounded map, and [`MAX_VIEWERS_TRACKED`] bounds what it may hold at
/// once only if empty slots leave.
struct Place {
    viewers: Arc<Mutex<Viewers>>,
    agent: Uuid,
    slot: Arc<Slot>,
    permit: Option<OwnedSemaphorePermit>,
}

impl Drop for Place {
    fn drop(&mut self) {
        // The permit goes before the count and the count goes before the slot is
        // looked at, so a post that arrives while this one is leaving finds a
        // place free rather than a slot on its way out. Dropping the permit here
        // and not leaving it to the field is the whole of the order: a field
        // drop runs after this body, and a slot that left the map with its
        // semaphore still held would cost the next packet a place that was free.
        drop(self.permit.take());
        let held = self.slot.held.fetch_sub(1, Ordering::AcqRel);
        if held > 1 {
            return;
        }
        release_slot(&self.viewers, self.agent, &self.slot);
    }
}

/// Give a recipient's slot back to the map when nothing holds a place under it.
///
/// Both ways a holder count reaches zero come here: a place going out of
/// [`Place`]'s release, and an admission the permit refused in
/// [`PrivateMessage::take_place`]. The refusal needs it as much as the release
/// does. [`PrivateMessage::take_place`] raises the count under the table's lock
/// before it tries the permit, so while a refusal's own count is up every place
/// that goes out reads another holder and returns at the release's own `held > 1`
/// test without looking at the map — and when the refusal's decrement is the one
/// that brings the count down, nothing else is left to take the slot out. It
/// would then sit in the map holding no place at all, and the depth test in
/// [`PrivateMessage::take_place`] counts entries rather than holders, so it would
/// be spent against the next recipient until that recipient sent something and
/// took it out again.
///
/// The two tests are the release's and not new ones: the slot is taken out only
/// when the map still holds this very slot and its count reads zero, so a post
/// that arrived while this one was leaving finds its own slot and leaves it
/// standing.
fn release_slot(viewers: &Arc<Mutex<Viewers>>, agent: Uuid, slot: &Arc<Slot>) {
    let mut table = viewers.lock().unwrap_or_else(PoisonError::into_inner);
    let still_ours = table
        .slots
        .get(&agent)
        .is_some_and(|held| Arc::ptr_eq(held, slot))
        && slot.held.load(Ordering::Acquire) == 0;
    if still_ours {
        table.slots.remove(&agent);
    }
}

/// `(uint)Util.UnixTimeSinceEpoch()` (`GridInstantMessage.cs` 101-102 at Pin10),
/// the seconds since the epoch truncated the way the C# `int` is and then cast
/// to the wire's `uint`. The pin stamps this in the scene constructor through
/// the handler's `addTimestamp` at `LLClientView.cs` 9146, so it is the moment
/// the message is built and not the moment the viewer sent it.
fn unix_seconds() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as u32
}

#[cfg(test)]
mod tests;
