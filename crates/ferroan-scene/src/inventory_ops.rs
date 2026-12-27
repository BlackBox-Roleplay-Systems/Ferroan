// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The viewer's own inventory operations (Q854, P5.101): the packets a viewer
//! sends to reorganise the inventory of the agent on the circuit, as
//! `LLClientView` decoded them and the region's inventory worker answers.
//!
//! The pin's half of each of these is a handler in
//! `Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` that reads the
//! packet and raises an `IClientAPI` event, and a method in
//! `Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` that the scene
//! subscribed to that event does the service work (`Scene.cs`
//! `SubscribeToClientInventoryEvents` 3670-3690). Both halves run on the
//! packet's own handler thread. Ferroan splits them the way every other
//! inventory write is split: the circuit decodes and posts, the frame admits
//! the job onto a bounded queue, the region's worker makes the service calls
//! (D39: the frame thread does no I/O), and the answer comes back through the
//! frame's request channel to be seated on the mover's own viewer.
//!
//! The agent is always the circuit's. `valid_packet_ids`
//! (`crates/ferroan-client/src/circuit.rs` 7137) has already compared the
//! packet's `AgentData.AgentID` and `SessionID` against the circuit's own, the
//! way `LLClientView.ValidIDs` does, and every id these structs carry is read
//! off the circuit's `expect.agent_id` and never off a field the viewer
//! controls that names an agent. `MoveItem` therefore holds no owner: the pin's
//! `new InventoryItemBase(datablock.ItemID, c.m_agentId)` (10535) takes the
//! circuit's agent as the owner, and `Scene.MoveInventoryItem` (1687) passes
//! that same agent as the principal of both the move and the read-backs.
//!
//! The bounds are the wire format's. `InventoryData` is a variable block list,
//! and `Reader::block_count` (`crates/ferroan-protocol/src/lib.rs` 324-332)
//! reads its count as one byte, so one packet holds at most 255 blocks and each
//! of their `Variable 1` strings at most 255 bytes (`Reader::var1`, 304-308).
//! Neither count needs a bound of its own and neither gets a limit id: the
//! packet cannot carry more. What Ferroan bounds is how much work the region
//! holds at once, under `region.inventory-op-jobs`.

use uuid::Uuid;

use crate::inventory_transfer::GiveCopy;

/// One `MoveInventoryItem` block, as `LLClientView.HandleMoveInventoryItem`
/// (10525-10545 at Pin10 `7dbaf74dd6`) built it:
/// `new InventoryItemBase(datablock.ItemID, c.m_agentId) { Folder =
/// datablock.FolderID, Name = Util.FieldToString(datablock.NewName) }`, added
/// to the list the handler raises `OnMoveInventoryItem` with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveItem {
    /// `InventoryData.ItemID`: the item to move.
    pub id: Uuid,
    /// `InventoryData.FolderID`: the folder it goes to.
    pub folder: Uuid,
    /// `InventoryData.NewName` through `Util.FieldToString` (`Util.cs`
    /// 1680-1740). The pin's own comment at 10540 records that this comes out
    /// as an empty string for a block that carries no name, and
    /// `Scene.MoveInventoryItem` (1685-1700) hands the list to `MoveItems`
    /// without looking at it, so an empty name is a name the service stores as
    /// the empty string and the move still happens.
    pub name: String,
}

/// The blocks of one `MoveInventoryItem` packet (id 268), in packet order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveItems {
    /// The packet's `InventoryData` blocks.
    pub items: Vec<MoveItem>,
}

/// One admitted move, queued by the frame for the region's inventory worker.
#[derive(Clone, Debug)]
pub struct MoveJob {
    /// The mover: the circuit's authenticated agent, which is the principal
    /// `Scene.MoveInventoryItem` (1687) gives to `MoveItems` and to each
    /// `GetItem` read-back. Never an id the packet carries.
    pub actor: Uuid,
    /// The blocks to move, in packet order.
    pub items: Vec<MoveItem>,
}

/// The read-backs one move produced, in packet order.
///
/// `Scene.MoveInventoryItem` 1694-1699 walks the list it was given and, for
/// each block, calls `InventoryService.GetItem(agentId, it.ID)` and sends
/// `SendBulkUpdateInventory(n)` when the answer is not null — a null is skipped
/// and sends nothing. The rows are the items as the service holds them *after*
/// the move, and `SendBulkUpdateInventory` (2843-2853) routes an
/// `InventoryItemBase` to `SendBulkUpdateInventoryItem` (2855-2859), which
/// hands it, the viewer's own agent id and no transaction id to the event
/// queue's `SendBulkUpdateInventoryItem` (`EventQueueGetHandlers.cs`
/// 466-516). That is the LLSD `BulkUpdateInventory` event
/// [`crate::inventory_transfer::bulk_update_element`] writes, so the rows are
/// carried as the `GiveCopy` that writer takes; its name says where the writer
/// was first recorded, not what it may carry.
///
/// The move's own answer is not here. `MoveItems` returns a bool the pin uses
/// for one `LogWarning` (1691-1692) and nothing else: the read-backs run
/// whatever it said, so a refused move still answers with the rows the service
/// now holds. The worker logs the refusal under its own name and returns the
/// rows.
pub type MoveUpdates = Vec<GiveCopy>;
