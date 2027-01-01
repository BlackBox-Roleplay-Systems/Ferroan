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
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q912's three viewer inventory edits (P5.118) over the frame's own request
//! channel: the admission of `UpdateInventoryItem` (266), `CopyInventoryItem`
//! (269) and `LinkInventoryItem` (426) onto the region's inventory worker, and
//! the frame's half of the answers those packets buy. Q911's
//! `CreateInventoryItem` (305, P5.117) is admitted here too and answers with the
//! same two payloads, because its 1777 and 1781 are the same two calls on the
//! same `remoteClient`; its folder family (273, 274, 275, 285) is not, because
//! none of the pin's four folder handlers sends the creator anything.
//!
//! The module is written into `frame/` from the start, as Q795c's split asks of
//! a feature and as `scene_forced_link_counts` and `scene_item_running` above
//! are: `frame.rs` carries this `mod` line, the `Request` declarations and their
//! dispatch arms, and `send_inventory_op` — the free function every job of the
//! bound is queued through, which the three doors below reach from
//! `admit_inventory_edit` and Q854's and Q855's doors reach directly — and no
//! body.
//!
//! The jobs and their payloads are `crate::inventory_ops`' — the same module
//! Q854's move and Q855's removals travel in, under the same bound
//! (`region.inventory-op-jobs`) and on the same one queue — and the worker is
//! `crates/ferroan-region/src/inventory_ops_drive.rs`. This file holds only what
//! the frame owns: the taking of a job's place on the posting thread and the
//! admission of the circuit it rides on the frame's own, the one door a worker of
//! these jobs posts back through, and the seating of the three replies
//! `Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` makes from these
//! packets.
//!
//! Q912's two review findings are one design here, because they are one defect
//! seen twice. A reply seated by agent id at delivery time
//! ([`Scene::send`]) reaches whichever session holds that agent when it lands,
//! so a viewer that reconnected during a slow write was handed the old
//! circuit's callback id; and a completion that freed its place before the
//! frame had consumed it let the bound count jobs the viewer was still being
//! told about, so an alert-only copy or link escaped the sixteen jobs
//! `region.inventory-op-jobs` allows. The pin resolves neither: both of
//! `CreateNewInventoryItem`'s replies take `remoteClient`, the client the
//! packet arrived on, and never re-resolve it (`Scene.Inventory.cs` 1777 and
//! 1781), and the packet that client sends rides that client's own connection
//! (`LLClientView.cs` 12970, `m_udpServer.SendPacket(m_udpClient, packet, …)`).
//! So the admission — which is the only moment the arriving circuit is known —
//! runs on the frame thread, stamps its `Arc<ViewerFeed>` into the job, and the
//! worker's answers carry that same feed and the job's place as one owned value
//! ([`crate::inventory_ops::OpAnswer`]).

use super::*;

impl TerrainFrame {
    // ── Q912's three admissions ─────────────────────────────────────────────

    /// A viewer's `UpdateInventoryItem` (id 266, Q912), as the circuit decoded
    /// it. `agent` is the editor — the circuit's authenticated agent — and is
    /// the principal every read and write in the job carries; nothing in
    /// `packet` names an agent.
    ///
    /// `LLClientView.HandleUpdateInventoryItem`
    /// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`
    /// 10479-10509 at Pin10 `7dbaf74dd6`) loops the packet's `InventoryData`
    /// blocks, builds one `InventoryItemBase` per block from the fourteen fields
    /// it assigns, and raises `OnUpdateInventoryItem` **once per block** with
    /// that block's own `TransactionID` and `ItemID` (10505-10506);
    /// `Scene.UpdateInventoryItem` (`Scene.Inventory.cs` 1016-1166) is what
    /// `Scene.SubscribeToClientInventoryEvents` (`Scene.cs` 3679) subscribed to
    /// that event, and it runs once per invocation. So a packet of N blocks is N
    /// updates, and this is one job carrying all N: the pin's N invocations are
    /// N calls of one method on one handler thread, in packet order, which is
    /// what [`crate::inventory_ops::UpdateJob::items`] gives the worker.
    ///
    /// The bound counts the packet and not its blocks, as it counts a move's
    /// packet and not its rows: one place is held for the whole job, and the
    /// place is freed when the frame applies the job's last delivery.
    ///
    /// The answer is not the packet's. `Scene.UpdateInventoryItem` sends the
    /// editor a `SendBulkUpdateInventory` only on the `sendUpdate` branches
    /// (1036-1053's landmark prefix and tail, and 1135-1139's wearable
    /// low-nibble rule) and only when the block's `TransactionID` is zero
    /// (1144-1158), and it writes the item at all only inside the
    /// `itemUpd.NextPermissions != 0` block (1062-1142). Which of those happened
    /// is the worker's to decide and the frame's to seat; nothing here tests a
    /// permission or a field.
    ///
    /// The post carries the packet and the place its job holds. Admission runs on
    /// the frame thread — see [`Scene::admit_inventory_edit`] — because the
    /// circuit the reply rides is the viewer attached to `agent` at that moment
    /// and `Scene::viewers` is that thread's own state (D39); the place is taken
    /// here and not there, because the frame's request channel is an unbounded
    /// send and a place reserved only on the far side would let a burst of edit
    /// packets outrun the frame holding decoded blocks that nothing counts
    /// against `INVENTORY_OP_JOBS`. The `Err` is the stopped frame's and nothing
    /// else: a bound that is full is answered on this thread by the readout
    /// [`crate::inventory_ops::MoveSlot::take`] raises, not by this return,
    /// exactly as the pin's handler thread has no queue-full condition to report.
    pub fn inventory_update_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::UpdateItems,
    ) -> Result<(), TerrainError> {
        // The place in the bound is reserved before the post, as the move's and
        // the removal's doors reserve theirs, so a refused packet posts nothing
        // and the queue in front of the frame stays counted (Q912). A post the
        // stopped frame refuses drops the request and with it the slot.
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.request(Request::InventoryEdit {
            agent,
            edit: crate::inventory_ops::EditAdmission::Update(packet),
            slot,
        })
    }

    /// A viewer's `CopyInventoryItem` (id 269, Q912), as the circuit decoded it.
    /// `agent` is the copier — the circuit's authenticated agent — and is the
    /// principal of the read at 1607, the owner the new item is stamped with at
    /// 1758 and the viewer the reply goes to at 1781; `packet`'s `old_agent_id`
    /// is carried to be compared and never to be trusted.
    ///
    /// `LLClientView.HandleCopyInventoryItem` (10511-10523) loops the
    /// `InventoryData` blocks and raises `OnCopyInventoryItem` once per block
    /// with the five arguments it reads (10519-10521), and
    /// `Scene.CopyInventoryItem` (`Scene.Inventory.cs` 1592-1645) is what
    /// `Scene.cs` 3680 subscribed to that event: one call per block, in packet
    /// order, each of which reads the source item, decides between the two arms
    /// at 1620-1644 and calls `CreateNewInventoryItem` (1745-1786) at most once.
    /// As with the update, the packet is one job and its blocks are the job's
    /// items.
    ///
    /// Everything the copy decides is the worker's and not the frame's: the
    /// library-first lookup and the `PermissionMask.Copy` test inside the null
    /// branch (1599-1615), the `PermissionMask.Transfer` test with the
    /// permissions module on the other agent's arm (1634-1636), and the two mask
    /// sets each arm builds (1628-1629 and 1641-1642). The frame tests none of
    /// them, as the pin's frame-side code tests none of them, and a copy that is
    /// refused sends the editor nothing at all — 1609-1614 and the missing
    /// `else` on 1634 both fall out of the method at 1644.
    ///
    /// The post, the reservation and its admission are
    /// [`Self::inventory_update_items`]'s, and so is the reason the circuit is
    /// read on the frame thread and not at delivery: 1777's create-update and
    /// 1781's alert both take the `remoteClient` the packet arrived on.
    pub fn inventory_copy_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::CopyItems,
    ) -> Result<(), TerrainError> {
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.request(Request::InventoryEdit {
            agent,
            edit: crate::inventory_ops::EditAdmission::Copy(packet),
            slot,
        })
    }

    /// A viewer's `LinkInventoryItem` (id 426, Q912), as the circuit decoded it.
    /// `agent` is the linker — the circuit's authenticated agent — and is the
    /// principal of the presence test at 1815, the creator id stamped on the new
    /// item at 1838 and the owner `CreateNewInventoryItem` gives it at 1753.
    ///
    /// The packet carries one block and not a list: `InventoryBlock` is a
    /// `Single` (`crates/ferroan-protocol/message_template.msg` 9133), so
    /// `LLClientView.HandleLinkInventoryItem` (10429-10442) reads it once and
    /// raises `OnLinkInventoryItem` once (10432-10441), and
    /// `Scene.HandleLinkInventoryItem` (`Scene.Inventory.cs` 1804-1848,
    /// `private`) is what `Scene.cs` 3672 subscribed to that event. A link is
    /// an item whose asset id slot holds the id of the item it links to — the
    /// pin passes `olditemID` as `CreateNewInventoryItem`'s `assetID` argument
    /// (1839) — and outfits are made of them, so clothing depends on this
    /// packet.
    ///
    /// One job per packet is the whole of the bound's work here, and the two
    /// gates the pin runs — `Permissions.CanCreateUserInventory` at 1812 and
    /// `TryGetScenePresence` at 1815 — are the worker's, because both read the
    /// region and not the frame.
    ///
    /// The post, the reservation and its admission are
    /// [`Self::inventory_update_items`]'s.
    pub fn inventory_link_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::LinkItem,
    ) -> Result<(), TerrainError> {
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.request(Request::InventoryEdit {
            agent,
            edit: crate::inventory_ops::EditAdmission::Link(packet),
            slot,
        })
    }

    // ── The one post a worker of these jobs makes back ──────────────────────

    /// One answer a viewer inventory edit's worker made, as the one owned value
    /// that carries the circuit it came from and a holder of the job's place
    /// (Q912 FIX 5 and FIX 6). The worker posts one per thing the pin sends, in
    /// the order the pin sends them, and **every one of them holds the place**;
    /// the frame seats the payload on the captured circuit and then drops the
    /// value, and the place comes back with its last holder. A job that sends
    /// nothing posts nothing here and its worker frees the place itself, as a
    /// removal's does.
    ///
    /// A stopped frame refuses the post and the payload and the place go with
    /// it, which is what the pin's `eq?.SendInventoryItemCreateUpdate` does with
    /// no event queue and what `OutPacket` does with no circuit.
    pub fn op_answer(&self, answer: crate::inventory_ops::OpAnswer) -> Result<(), TerrainError> {
        self.request(Request::OpAnswer { answer })
    }
}

impl Scene {
    /// Admit one of the viewer inventory jobs the circuit posted (Q912's three
    /// edits and Q911's create), on the frame thread. This is the whole of the
    /// admission: resolve the circuit attached to `agent` **now**, stamp it into
    /// the job the carried place reserves, and queue it.
    ///
    /// The circuit is read here and the place is not. The bound is Q854's and its
    /// counter is an `Arc<AtomicUsize>` any thread may take, so the three doors
    /// take it on their own thread before they post: the frame's request channel
    /// is an unbounded send, and a place reserved only here would leave the queue
    /// in front of this function unbilled against `region.inventory-op-jobs`, the
    /// bound measuring the admitted jobs and leaving the packets waiting for them
    /// free. The circuit is the half that cannot move. `Scene::viewers` is this
    /// thread's own state (D39) and the frame keeps one source of truth for it
    /// and no thread-safe mirror, so the only moment the arriving circuit can be
    /// read is here. A job admitted off-thread would have to resolve its circuit
    /// later — at delivery — and that is the bug Q912 FIX 6 closes:
    /// [`Scene::send`] resolves by agent id when the packet leaves, so a viewer
    /// that reconnected during a slow write would be handed the old circuit's
    /// callback id. The pin has no such moment. `CreateNewInventoryItem`'s core
    /// takes `remoteClient` when it is invoked and both of its replies — 1777's
    /// `SendInventoryItemCreateUpdate` and 1781's `SendAlertToUser` — are calls
    /// on that one object, and `LLClientView.OutPacket` hands the packet to
    /// `m_udpServer.SendPacket(m_udpClient, …)` (12928 and 12970), the client's
    /// own connection. A client that has gone leaves the packet with it.
    ///
    /// `None` for the circuit is that gone client: no viewer was attached to
    /// `agent` at admission, and the frame drops the payload instead of sending
    /// it. This is what [`Scene::send`] already does for an agent it holds no
    /// viewer, and it is not a refusal the viewer is told about, because the pin
    /// tells one about neither.
    ///
    /// The bound is the existing `region.inventory-op-jobs` and its existing
    /// limit id, and this introduces no second one: holding the place until the
    /// frame has consumed the answer is what the place was always for
    /// ([`crate::inventory_ops::MoveSlot`]), and an alert counts as an answer
    /// ([`crate::inventory_ops::OpDelivery::FailedToCreate`], Q912 FIX 5). A
    /// refusal is reported by `MoveSlot::take`'s one `ferroan_diag::refuse` on
    /// the posting thread, which is the bound's only readout, and nothing is
    /// built, queued or sent.
    pub(super) fn admit_inventory_edit(
        &self,
        agent: Uuid,
        edit: crate::inventory_ops::EditAdmission,
        slot: crate::inventory_ops::MoveSlot,
    ) {
        // The circuit the packet arrived on, read off the viewer attached to
        // `agent` at this moment. One `Arc` clone and no map of our own.
        let circuit = self
            .viewers
            .get(&agent)
            .map(|viewer| Arc::clone(&viewer.link.feed));
        let job = match edit {
            crate::inventory_ops::EditAdmission::Update(items) => {
                crate::inventory_ops::OpJob::Update(crate::inventory_ops::UpdateJob {
                    actor: agent,
                    items: items.items,
                    circuit: circuit.clone(),
                    slot,
                })
            }
            crate::inventory_ops::EditAdmission::Copy(items) => {
                crate::inventory_ops::OpJob::Copy(crate::inventory_ops::CopyJob {
                    actor: agent,
                    items: items.items,
                    circuit: circuit.clone(),
                    slot,
                })
            }
            crate::inventory_ops::EditAdmission::Link(link) => {
                crate::inventory_ops::OpJob::Link(crate::inventory_ops::LinkJob {
                    actor: agent,
                    link,
                    circuit: circuit.clone(),
                    slot,
                })
            }
            crate::inventory_ops::EditAdmission::Create(item) => {
                crate::inventory_ops::OpJob::Create(crate::inventory_ops::CreateJob {
                    actor: agent,
                    item,
                    circuit,
                    slot,
                })
            }
        };
        // The same send the move's and the removal's doors make, from this
        // thread: a full queue cannot happen, because a job counted against
        // `INVENTORY_OP_JOBS` is a job in a channel of the same capacity, and a
        // closed one — no inventory worker holds the receiver — drops the job
        // with its own log line and its place.
        send_inventory_op(job, &self.inventory_op_tx);
    }

    /// One answer a viewer inventory edit's worker made (Q912), seated on the
    /// circuit it came from and then dropped, the drop freeing the job's place
    /// in `region.inventory-op-jobs`.
    ///
    /// The three arms are the three things `Scene.Inventory.cs` sends from these
    /// packets and nothing else.
    ///
    /// `Bulk` is `remoteClient.SendBulkUpdateInventory(item)` at 1157, reached
    /// only from the `sendUpdate` branches and only when the block's
    /// `TransactionID` is zero (1144-1158). `SendBulkUpdateInventory`
    /// (`LLClientView.cs` 2843-2853) routes an `InventoryItemBase` to
    /// `SendBulkUpdateInventoryItem` (2855-2859), which hands the event queue
    /// the item, the client's own agent id and **no** transaction id, so the
    /// queue draws one per element (`EventQueueGetHandlers.cs` 474,
    /// `transationID ?? UUID.Random()`) — the same rule a move's read-back
    /// follows at [`Self::deliver_move_item`], and the same writer
    /// (`bulk_update_element`, recorded from `EventQueueGetHandlers.cs`
    /// 466-516). One element per post and not the job's in a loop: the pin
    /// sends each where it decides to send it, so an editor renaming two
    /// landmark blocks is told about the first while the second is still being
    /// written.
    ///
    /// This arm is the one that does **not** ride `OpAnswer::circuit`, and the
    /// reason is that FIX 6 does not reach it. The element is queued through
    /// [`Self::emit_event` and the region-installed sink it calls, which the
    /// region points at the agent's own event queue
    /// (`crates/ferroan-region/src/startup.rs` 2257, `caps.enqueue_raw_for`) — a
    /// resolution path of its own and not `Scene::viewers`, so there is no
    /// viewer lookup here for a reconnect to slip between. The pin's
    /// `SendBulkUpdateInventoryItem` is the same: it hands the element to the
    /// event queue module and not to a packet of the client's. The circuit is
    /// carried on the value for all three arms so that one owned value is the
    /// whole of an answer, and this arm reads none of it but the actor.
    ///
    /// `CreateUpdate` is `remoteClient.SendInventoryItemCreateUpdate(item,
    /// callbackID)` at 1777, on the arm of `CreateNewInventoryItem` where
    /// `AddInventoryItem` answered true (1775). Unlike a move's element this is
    /// a packet of its own and not an event-queue element: 2867-2918 builds an
    /// `UpdateCreateInventoryItem` (267) and `OutPacket`s it at 2917, with the
    /// block's own `CallbackID` — which is the viewer's, and the one difference
    /// from Q213's copy reply (371, 325), whose callback id is a fixed zero. The
    /// item is the one the service holds **after** the add, so its folder is
    /// the folder `Scene.AddInventoryItem` (614-672) left it in when a
    /// fallback moved it, and the `ChangePlacement` packets that move would
    /// buy (661 and 674-688) reach the viewer ahead of this reply: 661 runs
    /// inside the add and 1777 is after the call, so the pin's order is the
    /// placement trio first and this create-update second (Q941).
    ///
    /// `FailedToCreate` is `m_dialogModule.SendAlertToUser(remoteClient,
    /// "Failed to create item")` at 1781, on the arm where `AddInventoryItem`
    /// answered false, and the pin logs a warning after it. `SendAlertToUser`
    /// (`DialogModule.cs` 83-86) forwards to
    /// `client.SendAgentAlertMessage(message, false)`, which is the
    /// `AgentAlertModal(text, false)` this arm writes — the same packet
    /// [`TerrainFrame::viewer_alert`]'s `ViewerAlert::Dialog` arm raises for
    /// every other module's alert, and the same one, on the same circuit, that
    /// this alert used to leave through that door before Q912 FIX 5 made it a
    /// delivery of the job's own.
    ///
    /// The two packet arms send on `OpAnswer::circuit` and not through
    /// [`Self::send`], which is FIX 6: a callback id resolved by agent id at
    /// delivery time reaches the session attached then, and a viewer that
    /// reconnected during a slow write would be told about an item the old
    /// circuit made. The captured feed is the pin's `remoteClient`, and a job
    /// whose circuit is `None` sends nothing, as `OutPacket` does with no
    /// circuit.
    pub(super) fn deliver_op_answer(&self, answer: crate::inventory_ops::OpAnswer) {
        let crate::inventory_ops::OpAnswer {
            actor,
            circuit,
            payload,
            slot: _slot,
        } = answer;
        // `_slot` is this answer's holder of the job's place and drops at the end
        // of this function. The place comes back with its **last** holder, so it
        // frees here when this was the last value the job posted — and it frees
        // here rather than with the worker when the region's shutdown aborts that
        // worker between two blocks (Q912 FIX 5). A value with no payload is the
        // job's last post and seats nothing.
        let Some(payload) = payload else {
            return;
        };
        match payload {
            crate::inventory_ops::OpDelivery::Placement(notice) => {
                // Q941: 681, 682 and 686, ahead of the same add's create reply
                // because the worker posts them ahead of it and this channel is
                // ordered. The captured `circuit` is deliberately **not** used
                // here, which is the one place in this function where FIX 6 does
                // not apply: `ChangePlacement` is not one of 1777's two replies
                // and does not take `remoteClient`, it reads
                // `GetScenePresence(item.Owner)` and saves `sp.ControllingClient`
                // (676–679) before 680's read. The worker resolved that seat
                // through `TerrainFrame::placement_seat` before making the read
                // and the notice carries it, so this arm writes on the seat 679
                // saved and takes the `SessionId` 13574 writes off its feed —
                // not on whichever seat the owner holds when the element lands.
                self.deliver_placement(notice);
            }
            crate::inventory_ops::OpDelivery::Bulk(update) => {
                let element =
                    inventory_transfer::bulk_update_element(actor, Uuid::new_v4(), &update);
                self.emit_event(
                    actor,
                    element.as_bytes(),
                    "the editor is not told the item changed",
                );
            }
            crate::inventory_ops::OpDelivery::CreateUpdate { callback_id, item } => {
                if let Some(circuit) = circuit.as_ref() {
                    circuit.send_avatar_packet(AvatarPacket::CreateUpdate(Box::new(
                        crate::create_update::create_update_packet_with(actor, &item, callback_id),
                    )));
                }
            }
            crate::inventory_ops::OpDelivery::FailedToCreate => {
                if let Some(circuit) = circuit.as_ref() {
                    circuit.send_avatar_packet(AvatarPacket::AgentAlertModal(
                        crate::inventory_ops::CREATE_FAILED_ALERT.to_owned(),
                        false,
                    ));
                }
            }
        }
    }
}
