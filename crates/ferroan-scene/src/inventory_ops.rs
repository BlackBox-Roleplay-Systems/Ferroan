// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The viewer's own inventory operations (Q854, P5.101, and Q855, P5.102):
//! the packets a viewer sends to reorganise the inventory of the agent on the
//! circuit, as `LLClientView` decoded them and the region's inventory worker
//! answers. Q854 is the move, `MoveInventoryItem` (268), which reads rows back
//! and seats them on the mover's viewer; Q855 is the removal family,
//! `RemoveInventoryItem` (270), `RemoveInventoryFolder` (276) and
//! `RemoveInventoryObjects` (284), which delete and answer nothing. Both kinds
//! are one job on the frame's one queue under one bound, [`OpJob`].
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
//! (`crates/ferroan-client/src/circuit.rs`) has already compared the
//! packet's `AgentData.AgentID` and `SessionID` against the circuit's own, the
//! way `LLUDPServer.PacketReceived` does, and every id these structs carry is read
//! off the circuit's `expect.agent_id` and never off a field the viewer
//! controls that names an agent. `MoveItem` therefore holds no owner: the pin's
//! `new InventoryItemBase(datablock.ItemID, c.m_agentId)` (10535) takes the
//! circuit's agent as the owner, and `Scene.MoveInventoryItem` (1687) passes
//! that same agent as the principal of both the move and the read-backs. The
//! removals are the same: `Scene.RemoveInventoryItem` (1862) and
//! `Scene.RemoveInventoryFolder` (1874) each pass `remoteClient.AgentId`, the
//! circuit's own agent, as the principal of `DeleteItems` and `DeleteFolders`,
//! and none of the three handlers reads an agent id off the packet. The pin
//! checks the two ids once, before any handler runs: `LLUDPServer.cs`
//! 1327–1331 sends `packet.ValidIDs(lclient.m_sessionId, lclient.m_agentId)`
//! whenever `packet.NeedValidateIDs` holds, which is every template message
//! whose `AgentData` carries both ids, and drops the packet on a mismatch.
//!
//! The rows go back one at a time and not as a list the worker collects:
//! `Scene.MoveInventoryItem` 1694-1699 sends `SendBulkUpdateInventory(n)`
//! where it reads each block, so a mover is told the first row while the second
//! block is still being read, and a worker that gathered them all would hold
//! the first behind the last.
//!
//! The bounds are the wire format's. `InventoryData`, `FolderData` and
//! `ItemData` are variable block lists, and `Reader::block_count`
//! (`crates/ferroan-protocol/src/lib.rs` 326-332) reads their count as one
//! byte, so one packet holds at most 255 blocks of each and each of their
//! `Variable 1` strings at most 255 bytes (`Reader::var1`, 305-308). Neither
//! count needs a bound of its own and neither gets a limit id: the packet
//! cannot carry more. What Ferroan bounds is how much work the region holds at
//! once, under `region.inventory-op-jobs`, and the one rule a removal adds is
//! `inventory.remove-nil-folder`, which refuses a nil folder id before the
//! delete rather than bounding a count.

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

/// The ids of one viewer removal packet, as `LLClientView`'s three handlers
/// read them and the events they raise carry them (Q855, P5.102).
///
/// `RemoveInventoryItem` (270) reads every `InventoryData.ItemID` into a
/// `List<UUID>` and raises `OnRemoveInventoryItem` once for the whole list
/// (`LLClientView.cs` 10547-10559 at Pin10); `RemoveInventoryFolder` (276)
/// does the same with `FolderData.FolderID` and `OnRemoveInventoryFolder`
/// (10561-10573); `RemoveInventoryObjects` (284) reads `FolderData.FolderID`
/// and `ItemData.ItemID` into two lists and raises `OnRemoveInventoryFolder`
/// first and then `OnRemoveInventoryItem` (10575-10590), which is the order
/// the two service calls follow.
///
/// Each list holds the ids the viewer sent, in packet order and nil among
/// them: no handler tests an id, and neither scene method does either
/// (`Scene.Inventory.cs` 1855-1863 and 1871-1875 pass the list straight to
/// `DeleteItems` and `DeleteFolders`). The nil folder ids are the region's to
/// check before the delete, and [`RemoveJob::folders`] says where.
///
/// [`RemoveItems::folder_event`] and [`RemoveItems::item_event`] are the facts
/// the packet carries that its two lists cannot say: *which* of the two events
/// it raises. The pin decides that by the packet's id and not by what the lists
/// hold — `HandleRemoveInventoryItem` (10547-10559) raises `OnRemoveInventoryItem`
/// and no folder event, `HandleRemoveInventoryFolder` (10561-10573) raises
/// `OnRemoveInventoryFolder` and no item event, and `HandleRemoveInventoryObjects`
/// (10575-10590) raises both, folders first — and each handler builds its list
/// outside its `foreach` and raises whatever it built, an empty list included.
/// So a 284 whose `FolderData` holds nothing but a nil placeholder still raises
/// the folder event, and `Scene.RemoveInventoryFolder` (1874) still calls
/// `DeleteFolders` for it: reading the two lists alone cannot tell that packet
/// from a 270, and a worker that skipped the folder call for an empty list
/// deleted the items behind a folder delete the pin attempted and that the pin's
/// connector can fail (Q855's independent review).
///
/// The same reading settles the item leg. The recording in
/// `fixtures/give/cases.json`'s `remove-no-ids` case runs both pinned scene
/// methods over two empty lists and records `calls: ["deleteFolders",
/// "deleteItems"]` with `removed: []`, so the pin spends both idless requests
/// and Ferroan's worker has to make both to match it; an emptiness check on the
/// lists would spend neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoveItems {
    /// The `FolderData.FolderID` ids, in packet order. Empty for the two
    /// packets that carry no folder block.
    pub folders: Vec<Uuid>,
    /// The `ItemData.ItemID` ids, in packet order. Empty for the two packets
    /// that carry no item block.
    pub items: Vec<Uuid>,
    /// Whether the packet raises `OnRemoveInventoryFolder`, which is the packet's
    /// id's and not the list's: `false` for `RemoveInventoryItem` (270), whose
    /// handler at 10549-10558 raises the item event alone, and `true` for
    /// `RemoveInventoryFolder` (276, 10562-10572) and `RemoveInventoryObjects`
    /// (284, 10577-10584), each of which raises it before anything else it does.
    /// An empty [`RemoveItems::folders`] does not make this `false`: the pin
    /// raises the event with the empty list and the scene calls the service for
    /// it.
    pub folder_event: bool,
    /// Whether the packet raises `OnRemoveInventoryItem`, the same fact for the
    /// other leg: `true` for `RemoveInventoryItem` (270, 10549-10558) and
    /// `RemoveInventoryObjects` (284, 10587-10589), `false` for
    /// `RemoveInventoryFolder` (276), whose handler builds no item list and never
    /// touches the event. The three packets are therefore `(false, true)`,
    /// `(true, false)` and `(true, true)`, and no packet is `(false, false)`.
    pub item_event: bool,
}

/// One admitted removal, queued by the frame for the region's inventory
/// worker. The three removal packets are one job and not three, because
/// `RemoveInventoryObjects` (284) raises both events from one packet and the
/// pin runs its two service calls in that order on the packet's own handler
/// thread; a job per packet keeps the order in one place.
#[derive(Debug)]
pub struct RemoveJob {
    /// The remover: the circuit's authenticated agent, which is the principal
    /// `Scene.RemoveInventoryItem` (1862) and `Scene.RemoveInventoryFolder`
    /// (1874) give to `DeleteItems` and `DeleteFolders` as `remoteClient`'s
    /// agent id. Never an id the packet carries, and the three handlers read no
    /// agent id of their own — `valid_packet_ids` has already compared the
    /// packet's `AgentData` with this circuit's.
    pub actor: Uuid,
    /// The folder ids to delete, in packet order, nil among them. The worker
    /// checks these before the delete and reports the nil ones under
    /// `inventory.remove-nil-folder`; the pin has no such check and a nil id
    /// reaches `DeleteFolders`, whose trash walk finds no row for the zero
    /// UUID and skips it (`XInventoryService.cs` 608-609).
    pub folders: Vec<Uuid>,
    /// The item ids to delete, in packet order. No nil check sits on these:
    /// `DeleteItems` (`XInventoryService.cs` 724-753) has no guard on an id —
    /// its one branch is `m_AllowDelete`, which narrows what is deleted and
    /// not which id — so a nil item id reaches the service as the packet
    /// carried it and matches no row, in the pin's store and in Ferroan's
    /// alike.
    pub items: Vec<Uuid>,
    /// Whether the packet raised `OnRemoveInventoryFolder`, carried unchanged
    /// from [`RemoveItems::folder_event`] by the frame's admission. The worker
    /// makes the folder delete on this and not on [`RemoveJob::folders`] being
    /// non-empty, because the pin's scene method is called by the event and not
    /// by the list: `Scene.RemoveInventoryFolder` (1871-1875) makes its one
    /// `DeleteFolders` call whatever the list holds, and a 284 carrying a single
    /// item behind a nil folder placeholder therefore still spends the folder
    /// request — and still ends before the items when that request fails, as
    /// 10584's throw escapes before 10589 raises the item event.
    pub folder_event: bool,
    /// Whether the packet raised `OnRemoveInventoryItem`, carried unchanged from
    /// [`RemoveItems::item_event`], for the same reason on the other leg:
    /// `Scene.RemoveInventoryItem` (1855-1863) makes its one `DeleteItems` call
    /// whatever the list holds, and the recording's `remove-no-ids` case records
    /// that call made for an empty one.
    pub item_event: bool,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission. A removal answers the mover with nothing — neither scene
    /// method sends the viewer any event — so there is no delivery for the
    /// frame to apply and the worker frees this place itself
    /// ([`MoveSlot`]), as a move whose read-backs found no row does.
    pub slot: MoveSlot,
}

/// One admitted viewer inventory operation, whichever of the region's packets
/// raised it. The region holds one inventory worker and one bound
/// (`region.inventory-op-jobs`), and the frame's one queue carries both kinds,
/// so a move and a removal compete for the same places and neither worker can
/// be starved by the other's queue.
#[derive(Debug)]
pub enum OpJob {
    /// A `MoveInventoryItem` (268, Q854): the service half posts a
    /// `BulkUpdateInventory` element per row it reads back.
    Move(MoveJob),
    /// A `RemoveInventoryItem` (270), `RemoveInventoryFolder` (276) or
    /// `RemoveInventoryObjects` (284) (Q855): the service half deletes and
    /// answers nothing.
    Remove(RemoveJob),
    /// A `MoveTaskInventory` (288, Q915): the copy
    /// `Scene.CreateAgentInventoryItemFromTask` (`Scene.Inventory.cs`
    /// 1950-2023) built for the mover goes to the inventory service and the
    /// `UpdateCreateInventoryItem` reply rides whatever it answered. The prim
    /// half of the pin's `MoveTaskInventoryItem` (2056-2073) — the row leaving
    /// the part when it cannot be copied — runs on the frame after this job's
    /// completion, as 2069 runs it after 2067's add and not before.
    MoveTaskItem(MoveTaskItemJob),
}

/// One item a viewer dragged out of an object's contents into their own
/// inventory (Q915, P5.117). The pin raises this from
/// `LLClientView.HandleMoveTaskInventory` (`LLClientView.cs` 10643-10650),
/// which reads `AgentData.FolderID`, `InventoryData.LocalID` and
/// `InventoryData.ItemID` and invokes `OnMoveTaskItem`;
/// `Scene.ClientMoveTaskInventoryItem` (`Scene.Inventory.cs` 2082-2114) gates it
/// and calls `MoveTaskInventoryItem` (2056-2073).
///
/// The frame has already run every step that reads the scene: the zero-item
/// refusal, the two lookups, `CanCopyObjectInventory` (2273-2309) and
/// `CreateAgentInventoryItemFromTask`, whose answer is the [`AgentTaskItem`]
/// here. What is left is the one service call and the reply, and the frame
/// thread does no I/O (D39), so the add rides the region's inventory worker
/// beside Q854's moves and Q855's removals and under the same bound.
#[derive(Debug)]
pub struct MoveTaskItemJob {
    /// The mover: the circuit's authenticated agent, which is the
    /// `remoteClient.AgentId` the pin gives to `CreateAgentInventoryItemFromTask`
    /// at 2062 as `destAgent` and to `AddInventoryItem` at 2067 as the
    /// recipient of the reply. Never an id the packet carries.
    pub actor: Uuid,
    /// The part the item is leaving, by local id. The frame needs it after the
    /// add to run `RemoveNonCopyTaskItemFromPrim` (2028-2047) on the part the
    /// packet named, which is a linkset member in its own right and not
    /// necessarily the group's root.
    pub local_id: u32,
    /// The task item leaving the part, `InventoryData.ItemID`.
    pub item_id: Uuid,
    /// The copy the frame built, as `MoveTaskInventoryItem` (2062) holds it
    /// after `CreateAgentInventoryItemFromTask` and before `agentItem.Folder`
    /// is set at 2066: the folder is the packet's and travels beside it.
    pub item: crate::buy::AgentTaskItem,
    /// `AgentData.FolderID` (10647), the folder the item is copied into. A nil
    /// folder is the service's to refuse and `Scene.AddInventoryItem`'s fallback
    /// (628-650) to answer, as it is for Q212's take and Q683's buy.
    pub folder: Uuid,
    /// Whether the part loses the item once the add is answered, decided on
    /// the frame thread from the row the gate ran on:
    /// `Scene.MoveTaskInventoryItem` 2069 calls
    /// `RemoveNonCopyTaskItemFromPrim` (2028-2047), whose own guard at
    /// 2034-2036 is `!Permissions.BypassPermissions()` and
    /// `(taskItem.CurrentPermissions & (uint)PermissionMask.Copy) == 0` — the
    /// same `PERM_COPY` bit `buy::removes_from_prim` reads, over the same row,
    /// and the same bypass flag `CanCopyObjectInventory`'s 2276 spends. A
    /// copyable item stays in the part and the flag is false.
    pub drop_from_prim: bool,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission and freed when the frame applies the completion
    /// ([`MoveSlot`]). Not `Clone`.
    pub slot: MoveSlot,
}

/// One admitted operation's place in the bound `region.inventory-op-jobs`
/// (Q854's independent review, the finding "completed moves bypass the queue
/// bound"). The name is Q854's and says "move" because a move was the only job
/// then; Q855's removals hold the same place under the same bound, so what the
/// slot counts is operations and not moves.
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
/// itself, which is the same bound and costs no request; a removal always
/// delivers nothing, so its worker always frees the place.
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

/// Hand one admitted operation to the region's inventory worker.
///
/// The full arm is the transport's and not the bound's:
/// [`MoveSlot::take`] has already counted this job against [`INVENTORY_OP_JOBS`],
/// and a job counted is a job in the channel, so a channel of the same capacity
/// cannot be full here. The arm stays as the shape the other workers' sends
/// carry, and reports nothing, because the bound's one readout is the slot's.
///
/// A closed queue, with no worker, drops the job with a log line; either way
/// nothing moves, is copied or is deleted and nobody is told, and the job's
/// place in the bound goes with it. The pin has no queue to fill or close, and
/// a move the inventory service refuses still answers with its read-backs
/// (1691-1692).
///
/// Two callers, because the admission runs on two sides of the frame: Q854's
/// moves and Q855's removals are admitted by `TerrainFrame` itself, which holds
/// the sender and the counter, while Q915's task moves are admitted by the
/// scene once its gate has run — the gate reads the viewer's own rights and the
/// parcel's administrator rule, and both live on the scene — so the scene holds
/// a sender and a counter of its own, as it does for the take, buy, set-home and
/// notecard queues.
pub(crate) fn dispatch(job: OpJob, tx: &tokio::sync::mpsc::Sender<OpJob>) {
    // Read off before the send moves the job. A removal is counted in the
    // ids it carries and not in the one job it is, which is what the two
    // lines have always counted for a move. A task move carries one item and
    // is counted as one.
    let (actor, verb, ids) = match &job {
        OpJob::Move(move_job) => (move_job.actor, "moves", move_job.items.len()),
        OpJob::Remove(remove_job) => (
            remove_job.actor,
            "removals",
            remove_job.folders.len() + remove_job.items.len(),
        ),
        OpJob::MoveTaskItem(move_job) => (move_job.actor, "task moves", 1),
    };
    match tx.try_send(job) {
        Ok(()) => {}
        Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
            tracing::warn!(
                "ferroan-scene: the inventory queue is full past its bound; the {ids} inventory {verb} of {actor} were not made"
            );
        }
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-scene: no inventory worker; the {ids} inventory {verb} of {actor} were not made"
            );
        }
    }
}
