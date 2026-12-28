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
//! The rows go back one at a time and not as a list the worker collects:
//! `Scene.MoveInventoryItem` 1694-1699 sends `SendBulkUpdateInventory(n)`
//! where it reads each block, so a mover is told the first row while the second
//! block is still being read, and a worker that gathered them all would hold
//! the first behind the last.
//!
//! The bounds are the wire format's. `InventoryData` is a variable block list,
//! and `Reader::block_count` (`crates/ferroan-protocol/src/lib.rs` 324-332)
//! reads its count as one byte, so one packet holds at most 255 blocks and each
//! of their `Variable 1` strings at most 255 bytes (`Reader::var1`, 304-308).
//! Neither count needs a bound of its own and neither gets a limit id: the
//! packet cannot carry more. What Ferroan bounds is how much work the region
//! holds at once, under `region.inventory-op-jobs`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ferroan_diag::{Kind, REGION_INVENTORY_OP_JOBS, refuse};
use uuid::Uuid;

use crate::frame::INVENTORY_OP_JOBS;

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
#[derive(Debug)]
pub struct MoveJob {
    /// The mover: the circuit's authenticated agent, which is the principal
    /// `Scene.MoveInventoryItem` (1687) gives to `MoveItems` and to each
    /// `GetItem` read-back. Never an id the packet carries.
    pub actor: Uuid,
    /// The blocks to move, in packet order.
    pub items: Vec<MoveItem>,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission and freed when the frame applies the job's last delivery
    /// ([`MoveSlot`]). Not `Clone`: a second holder would free the same place
    /// twice.
    pub slot: MoveSlot,
}

/// One admitted move's place in the bound `region.inventory-op-jobs` (Q854's
/// independent review, the finding "completed moves bypass the queue bound").
///
/// The frame's inbox is a channel of [`INVENTORY_OP_JOBS`] slots, and a tokio
/// channel gives a slot back when the receiver takes its job — so the worker
/// was free to take the next packet while the frame had not yet seated the
/// rows it owed, and a frame that fell behind accumulated an unbounded number
/// of viewer-originated completions. This slot is the bound's own counter and
/// is freed when the frame *applies* the job's last delivery
/// ([`TerrainFrame::move_job_done`](crate::TerrainFrame::move_job_done)), so
/// capacity comes back through delivery and a slow frame holds it. A job that
/// delivered no row posts nothing to wait for and its worker frees the slot
/// itself, which is the same bound and costs no request.
///
/// The shape the buy, take and set-home slots follow: reserved before the work
/// is built, so a refused packet allocates nothing, and dropped — by the frame,
/// by the worker, or by an abort — to free the place.
pub struct MoveSlot(Option<Arc<AtomicUsize>>);

impl MoveSlot {
    /// A place with no counter behind it: a job built outside the frame's
    /// admission, which is what the worker's own tests do, holds nothing and
    /// frees nothing.
    pub fn none() -> Self {
        Self(None)
    }

    /// Reserve one of the [`INVENTORY_OP_JOBS`] places, or refuse and report
    /// when they are all held. The report is the bound's one readout, as the
    /// buy, take and set-home slots make theirs.
    pub(crate) fn take(waiting: &Arc<AtomicUsize>) -> Option<Self> {
        let held = waiting.fetch_add(1, Ordering::AcqRel);
        if held < INVENTORY_OP_JOBS {
            return Some(Self(Some(Arc::clone(waiting))));
        }
        waiting.fetch_sub(1, Ordering::AcqRel);
        refuse(
            REGION_INVENTORY_OP_JOBS,
            Kind::Hard,
            INVENTORY_OP_JOBS as u64,
            held as u64 + 1,
            "inventory operations",
        );
        None
    }
}

impl Drop for MoveSlot {
    fn drop(&mut self) {
        if let Some(waiting) = self.0.as_ref() {
            waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

impl std::fmt::Debug for MoveSlot {
    /// Whether this is a place the bound is counting or one built outside the
    /// frame's admission. The counter itself is shared and says nothing about
    /// this slot, so it is not printed.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("MoveSlot")
            .field(&self.0.is_some())
            .finish()
    }
}
