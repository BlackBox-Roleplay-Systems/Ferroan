// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q912's three viewer inventory edits (P5.118) over the frame's own request
//! channel: the admission of `UpdateInventoryItem` (266), `CopyInventoryItem`
//! (269) and `LinkInventoryItem` (426) onto the region's inventory worker, and
//! the frame's half of the two answers those packets buy.
//!
//! The module is written into `frame/` from the start, as Q795c's split asks of
//! a feature and as `scene_forced_link_counts` and `scene_item_running` above
//! are: `frame.rs` carries this `mod` line, the two `Request` declarations and
//! their two dispatch arms, the three arms [`TerrainFrame::enqueue_inventory_op`]'s
//! job match grows, and no body.
//!
//! The jobs and their payloads are `crate::inventory_ops`' — the same module
//! Q854's move and Q855's removals travel in, under the same bound
//! (`region.inventory-op-jobs`) and on the same one queue — and the worker is
//! `crates/ferroan-region/src/inventory_ops_drive.rs`. This file holds only what
//! the frame owns: reserving the place before the job is built, the two posts a
//! worker makes back, and the seating of the two replies
//! `Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` makes from these
//! packets.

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
    pub fn inventory_update_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::UpdateItems,
    ) -> Result<(), TerrainError> {
        // The place is reserved before the job is built, as the move's and the
        // removal's reserve theirs, so a refused packet allocates nothing.
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.enqueue_inventory_op(crate::inventory_ops::OpJob::Update(
            crate::inventory_ops::UpdateJob {
                actor: agent,
                items: packet.items,
                slot,
            },
        ));
        Ok(())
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
    pub fn inventory_copy_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::CopyItems,
    ) -> Result<(), TerrainError> {
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.enqueue_inventory_op(crate::inventory_ops::OpJob::Copy(
            crate::inventory_ops::CopyJob {
                actor: agent,
                items: packet.items,
                slot,
            },
        ));
        Ok(())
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
    pub fn inventory_link_items(
        &self,
        agent: Uuid,
        packet: crate::inventory_ops::LinkItem,
    ) -> Result<(), TerrainError> {
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.enqueue_inventory_op(crate::inventory_ops::OpJob::Link(
            crate::inventory_ops::LinkJob {
                actor: agent,
                link: packet,
                slot,
            },
        ));
        Ok(())
    }

    // ── The two posts a worker of these jobs makes back ─────────────────────

    /// One answer a viewer inventory edit's worker made (Q912), posted once per
    /// reply the pin would have sent: the update's `sendUpdate` bulk element, or
    /// a copy's or a link's new item's create-update. The frame seats it on the
    /// editor's own viewer through [`Scene::deliver_op_delivery`], as
    /// [`Self::move_item_done`] seats a move's row, and the worker does not
    /// wait. A stopped frame refuses the post and the delivery is lost, which is
    /// what the pin's `eq?.SendBulkUpdateInventoryItem` does with no event queue
    /// and what `OutPacket` does with no circuit.
    pub fn op_delivery(
        &self,
        actor: Uuid,
        delivery: crate::inventory_ops::OpDelivery,
    ) -> Result<(), TerrainError> {
        self.request(Request::OpDelivery { actor, delivery })
    }

    /// One admitted inventory operation's last delivery, posted by the region's
    /// inventory worker once it has posted the job's answers (Q912). The frame
    /// applies it and frees the job's place in [`INVENTORY_OP_JOBS`], exactly as
    /// [`Self::move_job_done`] does for a move: the bound counts operations the
    /// region has admitted **and not yet answered**, so a frame that falls behind
    /// holds capacity instead of accumulating completions. A job that delivered
    /// nothing posts nothing here and its worker frees the place itself, as a
    /// removal's does. A stopped frame refuses the post and the slot frees with
    /// it.
    pub fn op_job_done(&self, slot: crate::inventory_ops::MoveSlot) -> Result<(), TerrainError> {
        self.request(Request::OpJobDone { slot })
    }
}

impl Scene {
    /// One answer a viewer inventory edit's worker made (Q912), seated on the
    /// editor's own viewer.
    ///
    /// The two arms are the two replies `Scene.Inventory.cs` makes from these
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
    /// buy (661 and 674-688) have no Ferroan path yet, as `take_drive`'s copy of
    /// the method records.
    ///
    /// The third thing `CreateNewInventoryItem` can do — the dialog module's
    /// "Failed to create item" alert at 1781 — is not a payload of the item's
    /// and does not travel here: the worker raises it through
    /// [`TerrainFrame::viewer_alert`] as `ViewerAlert::Dialog(text, false)`,
    /// which is `DialogModule.SendAlertToUser(client, message)`'s
    /// `client.SendAgentAlertMessage(message, false)` (`DialogModule.cs`
    /// 83-86) and the door every other module's alert already takes.
    pub(super) fn deliver_op_delivery(
        &self,
        actor: Uuid,
        delivery: crate::inventory_ops::OpDelivery,
    ) {
        match delivery {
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
                self.send(
                    &actor,
                    AvatarPacket::CreateUpdate(Box::new(
                        crate::create_update::create_update_packet_with(actor, &item, callback_id),
                    )),
                );
            }
        }
    }
}
