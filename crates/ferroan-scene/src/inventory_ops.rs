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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Services.InventoryService/XInventoryService.cs
//   Source/OpenSim.Framework/IClientAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//   Source/OpenSim.Region.CoreModules/Agent/AssetTransaction/AssetXferUploader.cs
//   Source/OpenSim.Framework/InventoryItemBase.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//   plus 2 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's own inventory operations (Q854, P5.101; Q855, P5.102; Q911,
//! P5.117; Q912, P5.118; and Q929): the packets a viewer sends to reorganise
//! and to edit the inventory of the agent on the circuit, as `LLClientView`
//! decoded them and the region's inventory worker answers. Q854 is the move,
//! `MoveInventoryItem` (268), which reads rows back and seats them on the
//! mover's viewer; Q855 is the removal family, `RemoveInventoryItem` (270),
//! `RemoveInventoryFolder` (276) and `RemoveInventoryObjects` (284), which
//! delete and answer nothing; Q911 is the create family — `CreateInventoryItem`
//! (305), whose answer is the `UpdateCreateInventoryItem` (267) carrying the
//! viewer's callback id — and the folder family, `CreateInventoryFolder` (273),
//! `UpdateInventoryFolder` (274), `MoveInventoryFolder` (275) and
//! `PurgeInventoryDescendents` (285); Q912 is the edit family,
//! `UpdateInventoryItem` (266), `CopyInventoryItem` (269) and
//! `LinkInventoryItem` (426), which write the item and answer with the item;
//! Q929 is the gesture pair, `ActivateGestures` (316) and `DeactivateGestures`
//! (317), which set or clear bit 1 of the items they list and answer nothing.
//! All of them are one job on the frame's one queue under one bound, [`OpJob`].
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

use crate::create_update::CreateUpdateItem;
use crate::frame::INVENTORY_OP_JOBS;
use crate::inventory_transfer::GiveCopy;
use crate::terse::ViewerFeed;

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
///
/// No circuit, and the reason is the shape of its answer: a move replies with
/// `BulkUpdateInventory` **event-queue elements** and not with a packet of the
/// client's, so [`move_item_done`](crate::TerrainFrame::move_item_done) queues
/// them through the region-installed sink and no viewer lookup is on that road
/// for a reconnect to misdirect (Q911 finding 5, which is why this job and
/// [`RemoveJob`] and [`FolderJob`] carry no circuit where [`CreateJob`],
/// [`UpdateJob`], [`CopyJob`] and [`LinkJob`] do).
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

/// The fields of one `CreateInventoryItem` (id 305) packet, as
/// `LLClientView.HandleCreateInventoryItem` (10411-10427 at Pin10
/// `7dbaf74dd6`) read them and raised the `OnCreateNewInventoryItem` event:
/// one `InventoryBlock`, and the event's argument list is the block's fields
/// in the handler's reading order plus `Util.UnixTimeSinceEpoch()` captured
/// where the handler runs (10426). `InventoryBlock` is a single block
/// (`message_template.msg` 6768), so one packet raises the event once.
///
/// The strings ride `Util.FieldToString` the way the handler reads them:
/// ferroan's `field_to_string` (`crates/ferroan-protocol/src/lib.rs`), the
/// port of `Util.cs` 1680-1740 through the one-argument overload at
/// 1659-1661. `Variable 1` reads a one-byte length, so each field is at
/// most 255 bytes and needs no bound of its own. `Type` and `InvType`
/// are the wire's signed bytes and `WearableType` the unsigned one; the pin
/// passes all three through the delegate (`IClientAPI.cs` 240-242) to
/// `InventoryAccessModule.CreateNewInventoryItem` (162-165), where
/// `WearableType` is the `subType` parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateItem {
    /// `InventoryBlock.CallbackID`: the viewer's own counter, which the
    /// `UpdateCreateInventoryItem` (267) answer must carry back — the pin's
    /// `SendInventoryItemCreateUpdate` (LLClientView.cs 2896) passes it
    /// through unmasked, and a viewer that sent none waits on an answer it
    /// can never match.
    pub callback_id: u32,
    /// `InventoryBlock.FolderID`: the folder the item is created in. The
    /// module resolves it (`GetFolder`, then the type folder when the id
    /// names no folder and `Enum.IsDefined(typeof(FolderType), invType)`
    /// holds), and a nil or another agent's folder stops the create before
    /// any asset is made.
    pub folder_id: Uuid,
    /// `InventoryBlock.TransactionID`: the pin reads it for the agent
    /// transaction branch only (185-197), and that branch needs
    /// `m_Scene.AgentTransactionsModule`, which Ferroan does not register —
    /// the pin's null. The id rides the job so a recording's argument list
    /// matches the pin's, and nothing else reads it.
    pub transaction_id: Uuid,
    /// `InventoryBlock.NextOwnerMask`: the packet's own, which the pin's
    /// delegate carries in its `everyoneMask` position (`IClientAPI.cs`
    /// 241) and the module hands to `Scene.CreateNewInventoryItem` as
    /// `nextOwnerMask`, which the private body writes to the item's
    /// `NextPermissions` (`Scene.Inventory.cs` 1765). Every branch passes it
    /// through.
    pub next_owner_mask: u32,
    /// `InventoryBlock.Type`: the `AssetType` the item's asset carries, read
    /// as the wire's signed byte. The module's branch switch (224-287) keys
    /// on it.
    pub asset_type: i8,
    /// `InventoryBlock.InvType`: the `InventoryType` the item carries, the
    /// wire's signed byte. The landmark branch (205) and the permission
    /// gate's LSL test key on it.
    pub inv_type: i8,
    /// `InventoryBlock.WearableType`: the wire's unsigned byte, the module's
    /// `subType` parameter. The Settings, LSLText, Clothing and Bodypart
    /// branches read it into the item's flags; every other branch leaves the
    /// flags at zero.
    pub sub_type: u8,
    /// `InventoryBlock.Name` through `Util.FieldToString`. The landmark
    /// branch prefixes it with `GenerateLandmark`'s prefix, which is the
    /// empty string at this pin (304-313), so the name rides unchanged.
    pub name: String,
    /// `InventoryBlock.Description` through `Util.FieldToString`. The
    /// landmark branch appends `GenerateLandmark`'s suffix, likewise empty.
    pub description: String,
    /// `Util.UnixTimeSinceEpoch()` (`Util.cs` 1143), captured where the
    /// handler runs — the circuit's decode, which is Ferroan's handler
    /// thread — as C# `int` seconds. The item's `CreationDate` and the
    /// answer's creation-date field both carry it.
    pub creation_date: i32,
}

/// One admitted `CreateInventoryItem` (305, Q911), queued by the frame for
/// the region's inventory worker. The worker runs the pin's
/// `InventoryAccessModule.CreateNewInventoryItem` (162-302) over the job's
/// fields: the permission gate, the folder resolution, the presence test,
/// the branch switch, the add and the `UpdateCreateInventoryItem` answer
/// carrying [`CreateItem::callback_id`].
#[derive(Debug)]
pub struct CreateJob {
    /// The creator: the circuit's authenticated agent. The pin's module
    /// reads `remoteClient.AgentId` for the gate, the folder lookup, the
    /// presence test, the item's owner and creator, and the landmark asset's
    /// key scope; no field of the packet names an agent, and
    /// `valid_packet_ids` has already compared the packet's `AgentData`
    /// with this circuit's.
    pub actor: Uuid,
    /// The packet's fields, as the handler read them.
    pub item: CreateItem,
    /// The circuit the packet arrived on, captured by the frame when it admitted
    /// the job and stamped into every [`OpAnswer`] the worker posts, as
    /// [`UpdateJob::circuit`] is (Q912 FIX 6). `None` when no viewer was
    /// attached to [`Self::actor`] at admission, which is the pin's `OutPacket`
    /// with no circuit: the frame drops the payload instead of sending it.
    ///
    /// 1777's `SendInventoryItemCreateUpdate` and 1781's `SendAlertToUser` both
    /// take `remoteClient` — the client the packet came in on — and neither
    /// re-resolves it, so a creator that reconnected while the add was
    /// outstanding is told nothing on its new circuit and the old one is not
    /// answered (Q911).
    pub circuit: Option<Arc<ViewerFeed>>,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission. A create answers the creator with the 267 when the item
    /// was stored, so the place is freed when the frame applies that
    /// delivery, and by the worker itself when no delivery comes — a refusal,
    /// a failed add or an alert instead ([`MoveSlot`]).
    pub slot: MoveSlot,
}

/// One `FolderData` block, as the pin's create and update folder handlers
/// read them (`LLClientView.cs` 10372-10396 at Pin10): `FolderID`,
/// `ParentID`, `Type` and `Name`. The wire's `Type` is a signed byte
/// (`message_template.msg` 6085, 6101) and the pin's casts — `(ushort)` at
/// the raise and `(short)` at the `InventoryFolderBase` — round-trip it
/// unchanged, so the stored type is the byte's own value. `Name` is a
/// `Variable 1` field through `Util.FieldToString` — ferroan's
/// `field_to_string`, as above — at most 255 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderBlock {
    /// `FolderData.FolderID`: the folder the packet names.
    pub folder_id: Uuid,
    /// `FolderData.ParentID`: the folder it goes under (create and update)
    /// or moves to (move).
    pub parent_id: Uuid,
    /// `FolderData.Type` as the wire's signed byte. Create and update store
    /// it; move never reads it.
    pub type_code: i8,
    /// `FolderData.Name` through `Util.FieldToString`. Create and update
    /// store it; move never reads it.
    pub name: String,
}

/// One folder the `MoveInventoryFolder` (275) packet names. The handler
/// (10398-10409) reads only the two ids of each block — `Type` and `Name`
/// are not in the packet's `InventoryData` at all (`message_template.msg`
/// 6117) — and `AgentData.Stamp` is unread by the pin: the template's own
/// comment beside it (6122) asks whether the server should re-timestamp
/// children and nothing in the raise or the scene method answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderMove {
    /// `InventoryData.FolderID`: the folder to move.
    pub folder_id: Uuid,
    /// `InventoryData.ParentID`: its new parent.
    pub parent_id: Uuid,
}

/// What one folder-family packet asked the worker to do. The four packets
/// raise four different `IClientAPI` events with four different scene
/// methods behind them (`Scene.PacketHandlers.cs` 639-735 at Pin10), and
/// each method's shape is its own: create adds one folder, update reads each
/// block's folder back before writing it, move reads each one back and moves
/// what it finds, purge empties one folder's descendants and answers nothing.
/// One job kind carries all four because none of them needs a frame read and
/// none answers the viewer; the op says which scene method runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderOp {
    /// `CreateInventoryFolder` (273): `Scene.HandleCreateInventoryFolder`
    /// (639-649) builds `new InventoryFolderBase(folderID, folderName,
    /// remoteClient.AgentId, (short)folderType, parentID, 1)` and calls
    /// `AddFolder`, warning with the user's name and id when it refuses.
    Create(FolderBlock),
    /// `UpdateInventoryFolder` (274): `Scene.HandleUpdateInventoryFolder`
    /// (660-679) runs once per block the viewer's packet raised, and per
    /// block reads the folder back with `GetFolder(remoteClient.AgentId,
    /// folderID)`; a folder that is found takes the packet's `Name`, `Type`
    /// and `ParentID` and goes to `UpdateFolder`, which logs an error when
    /// it refuses; a folder that is not found is passed over with no word.
    Update(Vec<FolderBlock>),
    /// `MoveInventoryFolder` (275): `Scene.HandleMoveInventoryFolder`
    /// (681-696) runs once per block the viewer's packet raised, reads each
    /// folder back, sets its `ParentID` and calls `MoveFolder`, warning on a
    /// refusal and logging the move on a success; a folder that is not found
    /// warns "request to move folder {0} but folder not found".
    Move(Vec<FolderMove>),
    /// `PurgeInventoryDescendents` (285): `Scene.HandlePurgeInventoryDescendents`
    /// (703-718) raises once and runs `PurgeFolderAsync` (720-735) on the
    /// thread pool: `new InventoryFolderBase(folderID, userID)` and
    /// `PurgeFolder`, logging the success or the refusal. The connector's
    /// call carries the folder's id alone (`XInventoryServicesConnector.cs`
    /// 406-411), with no principal.
    Purge(Uuid),
}

/// One admitted folder-family packet (273, 274, 275 or 285, Q911), queued by
/// the frame for the region's inventory worker. None of the four needs a
/// frame read — the worker's service calls carry the circuit's agent and
/// nothing else the frame holds — and none answers the viewer: the pin's
/// four scene methods send the creator no event, so the job's place in the
/// bound is freed by the worker, as a removal's is.
///
/// The same sentence is the reason this job carries no circuit (Q911 finding 5):
/// with no packet for the creator, there is no delivery for a reconnect to
/// misdirect, and an unread field on an admitted job is a door the next change
/// walks through.
#[derive(Debug)]
pub struct FolderJob {
    /// The actor: the circuit's authenticated agent, the principal all four
    /// scene methods pass as `remoteClient.AgentId`.
    pub actor: Uuid,
    /// What the packet asked for.
    pub op: FolderOp,
    /// The job's place in `region.inventory-op-jobs` ([`MoveSlot`]).
    pub slot: MoveSlot,
}

/// The facts one `CreateInventoryItem` needs that only the frame thread
/// holds, read in one request so the worker awaits once per create. They
/// are the frame's answers to the pin's live scene reads inside
/// `InventoryAccessModule.CreateNewInventoryItem` (162-302): the
/// `TryGetScenePresence` that wraps every branch (199), the presence's
/// `AbsolutePosition`, `Scene.RegionInfo.RegionID` and `RegionHandle` the
/// landmark branch formats (205-223, `GenerateLandmark` 304-313), and the
/// `IEnvironmentModule` the Settings branch asks for its default asset
/// (226-232).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InventoryCreateFacts {
    /// `TryGetScenePresence` (199): whether the creator holds a presence.
    /// The pin wraps every branch in it and logs an error creating nothing
    /// when the answer is no (296-301).
    pub present: bool,
    /// `presence.AbsolutePosition` (308), the landmark's `local_pos`. Zero
    /// when there is no presence, which no branch reads.
    pub position: [f32; 3],
    /// `RegionInfo.RegionID` (310), the landmark's `region_id`.
    pub region_id: Uuid,
    /// `presence.RegionHandle` (312), the landmark's `region_handle` — the
    /// region's own handle, which `ScenePresence` reads off its scene.
    pub region_handle: u64,
    /// Whether the region registered an `IEnvironmentModule` (229-231): the
    /// pin's null module stops the Settings branch with no word.
    pub environment: bool,
    /// `envModule.GetDefaultAsset(subType)` (232): the default asset the
    /// Settings branch creates its item over. `Uuid::nil` is the pin's
    /// `UUID.Zero`, which the branch answers with an error log and no item
    /// (233-238); nil when no module is registered, which no branch reads.
    pub settings_asset: Uuid,
}

impl Default for InventoryCreateFacts {
    fn default() -> Self {
        Self {
            present: false,
            position: [0.0; 3],
            region_id: Uuid::nil(),
            region_handle: 0,
            environment: false,
            settings_asset: Uuid::nil(),
        }
    }
}

/// One `UpdateInventoryItem` block (id 266, Q912), as
/// `LLClientView.HandleUpdateInventoryItem`
/// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10479-10509
/// at Pin10 `7dbaf74dd6`) built it: one `InventoryItemBase` per block with the
/// fourteen fields the handler assigns and nothing else, raised with the
/// block's own `TransactionID` and `ItemID` beside it (10505-10506).
///
/// The seven fields the block carries that the handler does not read are not
/// carried here either: `CallbackID`, `CreatorID`, `OwnerID`, `BaseMask`,
/// `OwnerMask`, `Type` and `CRC`. `itemUpd.BasePermissions` stays at the zero
/// its constructor leaves it and `Scene.UpdateInventoryItem`
/// (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` 1016-1166)
/// never reads it — every mask in its body is the *stored* item's
/// (`item.BasePermissions` at 1071, 1105, 1109 and 1113) — and the CRC is the
/// viewer's own checksum, which neither the handler nor the scene method looks
/// at.
///
/// `folder` is the one field the handler assigns and the scene method drops:
/// 10498 puts `InventoryData.FolderID` on `itemUpd.Folder`, and
/// `Scene.UpdateInventoryItem` has the move it would act on commented out
/// (1125-1126, `// TODO: Check if folder changed and move item`), so a viewer
/// that renames an item into another folder by editing it renames it and moves
/// it nowhere. The field travels with the job for that reason and is dropped
/// at the update, as the move's name is dropped at `MoveItems`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateItem {
    /// `InventoryData.ItemID`: the item to update, and the second argument of
    /// the event the handler raises (10506).
    pub id: Uuid,
    /// `InventoryData.TransactionID`, the event's first argument (10505). The
    /// pin spends it on one branch only: a non-zero id goes to
    /// `AgentTransactionsModule.HandleItemUpdateFromTransaction` (1146), which
    /// holds the reply until the upload the viewer attached completes
    /// (`AssetXferUploader.cs` 363 and 434-439), and a zero one to the
    /// `sendUpdate` bulk reply (1156-1157). Ferroan has no `AssetUploadRequest`
    /// yet, so there is no upload here to attach and a non-zero id takes the
    /// pin's other observable — the item is stored and nothing is sent, with a
    /// debug line that names the transaction. **Q931** is the item that ports
    /// the transaction module and the reply this field cannot answer; nothing
    /// here claims that work, and [docs/found/Q912.md](../../../docs/found/Q912.md)
    /// records the gap.
    pub transaction_id: Uuid,
    /// `InventoryData.FolderID`, copied onto `itemUpd.Folder` at 10498 and
    /// read by nothing downstream (the comment above).
    pub folder: Uuid,
    /// `InventoryData.Name` through `Util.FieldToString` (`Util.cs`
    /// 1658-1662 over the two-argument form at 1680), the same read 10490
    /// makes. [`ferroan_protocol::field_to_string`] is Ferroan's copy of it.
    pub name: String,
    /// `InventoryData.Description` through the same conversion, 10491.
    pub description: String,
    /// `InventoryData.GroupID`, 10492.
    pub group_id: Uuid,
    /// `InventoryData.GroupOwned`, 10493.
    pub group_owned: bool,
    /// `InventoryData.GroupMask`, onto `itemUpd.GroupPermissions` at 10494.
    pub group_permissions: u32,
    /// `InventoryData.NextOwnerMask`, onto `itemUpd.NextPermissions` at 10495.
    pub next_permissions: u32,
    /// `InventoryData.EveryoneMask`, onto `itemUpd.EveryOnePermissions` at
    /// 10496.
    pub everyone_permissions: u32,
    /// `InventoryData.CreationDate`, 10497. Zero is the viewer's "newly
    /// created" and the scene stamps the run's own time for it (1120-1123).
    pub creation_date: i32,
    /// `InventoryData.InvType`, 10499. The wire field is a signed byte and the
    /// item's is an `int`, so the assignment sign-extends; the job carries the
    /// byte and the worker casts it.
    pub inv_type: i8,
    /// `InventoryData.SalePrice`, 10500.
    pub sale_price: i32,
    /// `InventoryData.SaleType`, 10501. The wire field is one unsigned byte
    /// and `InventoryItemBase.SaleType` is a `byte` too
    /// (`Source/OpenSim.Framework/InventoryItemBase.cs` 345).
    pub sale_type: u8,
    /// `InventoryData.Flags`, 10502. The low byte of it is the one the scene
    /// merges into the stored item's flags unconditionally (1035); the rest is
    /// read only inside the `NextPermissions != 0` block.
    pub flags: u32,
}

/// The blocks of one `UpdateInventoryItem` packet (id 266), in packet order.
/// The handler loops the blocks (10485) and raises the event once per block,
/// so the scene method runs once per block and a packet of N blocks is N
/// updates in one job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateItems {
    /// The packet's `InventoryData` blocks.
    pub items: Vec<UpdateItem>,
}

/// One admitted update, queued by the frame for the region's inventory worker.
#[derive(Debug)]
pub struct UpdateJob {
    /// The updater: the circuit's authenticated agent, which is the principal
    /// `Scene.UpdateInventoryItem` (1016) gives to `GetItem` at 1029 and the
    /// agent whose ownership the item must match at 1031-1032. Never an id the
    /// packet carries: the handler reads no agent id, and `NeedValidateIDs`
    /// (`Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs`
    /// 1327-1331) dropped a mismatched packet before it ran.
    pub actor: Uuid,
    /// The blocks to update, in packet order.
    pub items: Vec<UpdateItem>,
    /// The circuit the packet arrived on, captured by the frame when it admitted
    /// the job and stamped into every [`OpAnswer`] the worker posts (Q912 FIX
    /// 6). `None` when no viewer was attached to [`Self::actor`] at admission,
    /// which is the pin's `OutPacket` with no circuit: the frame drops the
    /// payload instead of sending it.
    pub circuit: Option<Arc<ViewerFeed>>,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission and freed when the frame applies the job's last delivery
    /// ([`MoveSlot`]).
    pub slot: MoveSlot,
}

/// One `CopyInventoryItem` block (id 269, Q912), as
/// `LLClientView.HandleCopyInventoryItem`
/// (`LLClientView.cs` 10511-10523 at Pin10) raises it: the five arguments the
/// event carries and nothing else, one invocation per block.
///
/// `old_agent_id` is the one field of the three jobs here that names an agent
/// the packet chose, and it is carried to be **compared** and never to be
/// trusted: `Scene.CopyInventoryItem` (`Scene.Inventory.cs` 1592-1645) reads
/// the item with `remoteClient.AgentId` — the circuit's own agent — at 1605,
/// and the packet's id only decides which of the two mask sets the copy takes
/// (1620-1623). A viewer that names another agent therefore reads nothing it
/// does not own and gets the stricter of the two arms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyItem {
    /// `InventoryData.CallbackID`, the event's first argument (10519) and the
    /// `callbackID` `Scene.CopyInventoryItem` hands
    /// `CreateNewInventoryItem` (1627, 1640), which is what the reply's
    /// `UpdateCreateInventoryItem` block carries.
    pub callback_id: u32,
    /// `InventoryData.OldAgentID`, compared with the circuit's agent at 1619
    /// and with the library root's owner at 1621-1623.
    pub old_agent_id: Uuid,
    /// `InventoryData.OldItemID`, the item to copy: `GetItem`'s second
    /// argument at 1605 and the library walk's key at 1601.
    pub old_item_id: Uuid,
    /// `InventoryData.NewFolderID`, the folder the copy goes to
    /// (`CreateNewInventoryItem`'s `folderID`, 1626 and 1639).
    pub new_folder_id: Uuid,
    /// `InventoryData.NewName` through `Util.FieldToString`, the event's last
    /// argument (10520-10521). Empty means "the source's name": 1617-1618
    /// replaces it with `item.Name` before anything is built.
    pub new_name: String,
}

/// The blocks of one `CopyInventoryItem` packet (id 269), in packet order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyItems {
    /// The packet's `InventoryData` blocks.
    pub items: Vec<CopyItem>,
}

/// One admitted copy, queued by the frame for the region's inventory worker.
#[derive(Debug)]
pub struct CopyJob {
    /// The copier: the circuit's authenticated agent, the principal of the
    /// `GetItem` read at 1607, the owner `CreateNewInventoryItem` (1745-1779)
    /// stamps on the new item (1758) and the agent the reply goes to
    /// (1781). Never an id the packet carries.
    pub actor: Uuid,
    /// The blocks to copy, in packet order, each one a `Scene.CopyInventoryItem`
    /// call the pin's handler thread makes in that order (10518-10522).
    pub items: Vec<CopyItem>,
    /// The circuit the packet arrived on, as [`UpdateJob::circuit`] is (Q912 FIX
    /// 6). 1777 and 1781 both take `remoteClient` — the client the packet came
    /// in on — and neither re-resolves it, so the copier's reply and its
    /// create-failure alert ride this and nothing else.
    pub circuit: Option<Arc<ViewerFeed>>,
    /// The job's place in `region.inventory-op-jobs` ([`MoveSlot`]).
    pub slot: MoveSlot,
}

/// One `LinkInventoryItem` packet (id 426, Q912), as
/// `LLClientView.HandleLinkInventoryItem`
/// (`LLClientView.cs` 10429-10442 at Pin10) raises it. The packet's
/// `InventoryBlock` is a `Single` and not a variable list
/// (`message_template.msg` 9133), so the handler reads one block and makes one
/// invocation, and this is one struct and not a list.
///
/// A link is an item whose asset id slot holds the id of the item it links to:
/// `Scene.HandleLinkInventoryItem` (`Scene.Inventory.cs` 1804-1848, `private`)
/// passes `olditemID` as `CreateNewInventoryItem`'s `assetID` argument (1839)
/// and the packet's own `Type` as its `assetType`, which is the shape the
/// viewer expects — the pin's own `<remarks>` at 1790-1793 records it. Outfits
/// are made of these, so clothing depends on the packet.
///
/// `transaction_id` is carried and dropped. The handler passes it to the scene
/// method (10434) and the method never reads it: `CreateNewInventoryItem`'s
/// private core (1745-1779) takes no transaction argument, so a link spends no
/// asset transaction at the pin either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkItem {
    /// `InventoryBlock.CallbackID`, the event's third argument (10436) and the
    /// reply's callback id, as a copy's is.
    pub callback_id: u32,
    /// `InventoryBlock.FolderID`, the folder the link goes to (10435).
    pub folder_id: Uuid,
    /// `InventoryBlock.TransactionID`, dropped as the comment above says.
    pub transaction_id: Uuid,
    /// `InventoryBlock.OldItemID`: the linked item's id, which becomes the new
    /// item's asset id (1839).
    pub old_item_id: Uuid,
    /// `InventoryBlock.Type`, the new item's asset type (1839). A signed byte
    /// on the wire and an `int` on the item, so the assignment sign-extends.
    pub item_type: i8,
    /// `InventoryBlock.InvType`, the new item's inventory type (1839), and the
    /// argument `Permissions.CanCreateUserInventory` tests at 1812.
    pub inv_type: i8,
    /// `InventoryBlock.Name` through `Util.FieldToString` (10438).
    pub name: String,
    /// `InventoryBlock.Description` through the same conversion (10437).
    pub description: String,
}

/// One admitted link, queued by the frame for the region's inventory worker.
#[derive(Debug)]
pub struct LinkJob {
    /// The linker: the circuit's authenticated agent, which is the principal of
    /// the presence test `Scene.HandleLinkInventoryItem` makes at 1814, the
    /// creator id it stamps on the new item (1840) and the owner
    /// `CreateNewInventoryItem` gives it (1758). Never an id the packet carries.
    pub actor: Uuid,
    /// The one block to link.
    pub link: LinkItem,
    /// The circuit the packet arrived on, as [`UpdateJob::circuit`] is (Q912 FIX
    /// 6): 1837-1842 reaches the same core as the copy's 1625-1642 and so takes
    /// the same `remoteClient` for its reply and its alert.
    pub circuit: Option<Arc<ViewerFeed>>,
    /// The job's place in `region.inventory-op-jobs` ([`MoveSlot`]).
    pub slot: MoveSlot,
}

/// One of the viewer inventory jobs the circuit posted, waiting for the frame
/// thread to admit it (Q912 FIX 6, and Q911's create).
///
/// The admission needs the frame thread and not the circuit task, and the
/// reservation does not: the circuit the reply rides is the one attached to
/// `agent` **now**, and the frame's `viewers` map is that thread's own state
/// (D39), while `region.inventory-op-jobs`'s counter is an `Arc<AtomicUsize>`
/// any thread may take. Ferroan keeps one source of truth for that map and no
/// thread-safe mirror of it, so the doors
/// ([`TerrainFrame::inventory_update_items`](crate::TerrainFrame::inventory_update_items)
/// and its three siblings, Q911's
/// [`TerrainFrame::inventory_create_item`](crate::TerrainFrame::inventory_create_item)
/// among them) take the place, post one of these carrying it, and the frame's
/// `Scene` resolves the feed, stamps it into the job and queues it. The place is
/// taken on the posting thread because the frame's request channel is an
/// unbounded send: a place reserved only on the far side would leave the packets
/// queued there unbilled against the bound.
///
/// The variants are the jobs' own packets, carried whole: the frame decides
/// nothing about a block, a mask or a field, as the doors' docs say. The job's
/// place is not a variant of the packet and rides beside it on the
/// `Request::InventoryEdit` the doors post.
pub enum EditAdmission {
    /// An `UpdateInventoryItem` (266) packet's blocks.
    Update(UpdateItems),
    /// A `CopyInventoryItem` (269) packet's blocks.
    Copy(CopyItems),
    /// A `LinkInventoryItem` (426) packet's one block.
    Link(LinkItem),
    /// A `CreateInventoryItem` (305) packet's one item (Q911), admitted here for
    /// the reason the three edits are: 1777's create-update and 1781's alert are
    /// both calls on the `remoteClient` the packet arrived on, and that circuit
    /// is known at no other moment. The folder packet (273, 274, 275, 285) is
    /// not one of these, because the pin's four folder handlers send the creator
    /// nothing (`Scene.PacketHandlers.cs` 639-735) and so have no circuit to
    /// bind.
    Create(CreateItem),
}

/// `m_dialogModule.SendAlertToUser(remoteClient, "Failed to create item")`
/// (`Scene.Inventory.cs` 1781), the text the pin's own literal carries.
/// `DialogModule.SendAlertToUser` (`DialogModule.cs` 83-86) forwards to
/// `client.SendAgentAlertMessage(message, false)`, which the frame writes as an
/// `AgentAlertModal` with `modal` false — the packet
/// [`TerrainFrame::viewer_alert`](crate::TerrainFrame::viewer_alert)'s
/// `ViewerAlert::Dialog` arm raises for every other module's alert too.
pub const CREATE_FAILED_ALERT: &str = "Failed to create item";

/// What one admitted operation hands back to the frame to seat on the viewer's
/// own client (Q912). The move's rows travel the same shape one job at a time
/// through [`TerrainFrame::move_item_done`](crate::TerrainFrame::move_item_done)
/// and stay there, because a move is the one job whose deliveries arrive while
/// the worker is still reading; the three jobs here finish their service work
/// before they answer, so each answer is one payload and the frame's one
/// [`Request`](crate::frame) arm seats it.
///
/// The three variants are the three things `Scene.Inventory.cs` sends from these
/// packets and nothing else: `SendBulkUpdateInventory` (1157, the update's
/// `sendUpdate`), `SendInventoryItemCreateUpdate` (1777, a copy's or a link's
/// new item) and the dialog module's "Failed to create item" alert (1781, the
/// arm of `CreateNewInventoryItem` where `AddInventoryItem` answered false).
///
/// The alert is a delivery of its own and not a second door (Q912 FIX 5). It
/// used to travel through [`TerrainFrame::viewer_alert`](crate::TerrainFrame::viewer_alert)
/// while the job's `delivered` flag stayed false, so an alert-only copy or link
/// freed its place in `region.inventory-op-jobs` at once and the alert sat on
/// the frame's unbounded request channel: a delayed frame accumulated failed
/// copies past the sixteen jobs the bound allows. It is one of the payloads
/// here, so it holds the place until the frame consumes it, exactly as a
/// create-update does.
#[derive(Clone, Debug)]
pub enum OpDelivery {
    /// `SendBulkUpdateInventory(item)` (`LLClientView.cs` 2843-2853): one
    /// `BulkUpdateInventory` element over the item as the service holds it
    /// after the update, the element [`GiveCopy`] carries and
    /// [`bulk_update_element`](crate::inventory_transfer::bulk_update_element)
    /// writes.
    ///
    /// [`TerrainFrame::move_item_done`]: crate::TerrainFrame::move_item_done
    Bulk(GiveCopy),
    /// `Scene.ChangePlacement`'s three messages (681, 682, 686), which
    /// `Scene.AddInventoryItem`'s fallback buys when it moves an item off a
    /// folder the packet named and a viewer is attached to hear them (677).
    ///
    /// Q941. The worker posts this **before** the `CreateUpdate` of the same
    /// add, which is the pin's order: 661 runs inside 652's success arm and
    /// 1777's reply follows it. The frame writes the three in 681, 682, 686
    /// order from this one value, so the order the viewer sees is one
    /// delivery's and not two posts' race.
    ///
    /// It carries the notice whole rather than three fields because the three
    /// messages are one method's: the item 13662-13693 reads, the folder
    /// 683 names and the parent 684-685 appends travel together or not at all —
    /// and so does the seat, the owner's own `ViewerFeed` resolved at 676-679
    /// **before** 680's read, which is why a reconnection landing during the
    /// read cannot move the session 13574 writes (Q941 FIX 3).
    Placement(crate::placement::PlacementNotice),
    /// `SendInventoryItemCreateUpdate(item, callbackID)`
    /// (`LLClientView.cs` 2861-2920): the `UpdateCreateInventoryItem` (267)
    /// packet over the item that was just added, with the block's own callback
    /// id in it. Q213's copy reply is the same writer over an item its worker
    /// added; the difference is only whose callback id the block carries, and
    /// that reply's is a fixed zero (371, 325) while these are the viewer's.
    CreateUpdate {
        /// The `callbackID` the packet carried.
        callback_id: u32,
        /// The new item as the service holds it after the add, which is the
        /// folder `Scene.AddInventoryItem` left it in when a fallback moved it.
        item: CreateUpdateItem,
    },
    /// `m_dialogModule.SendAlertToUser(remoteClient, "Failed to create item")`
    /// (`Scene.Inventory.cs` 1781), on the arm of `CreateNewInventoryItem`'s
    /// core where `AddInventoryItem` (1775) answered false. The text is
    /// [`CREATE_FAILED_ALERT`] and the frame builds the packet, so this carries
    /// nothing: the pin's alert has no field but its own constant.
    ///
    /// It rides the originating circuit for the same reason the other two do —
    /// 1781 takes `remoteClient`, the client the packet arrived on, and does not
    /// re-resolve it (Q912 FIX 6) — and it counts as a delivery for the bound,
    /// which is why it is here and not behind the frame's alert door (Q912 FIX
    /// 5).
    FailedToCreate,
}

/// One answer a viewer inventory edit's worker made, and the circuit it came
/// from (Q912 FIX 5 and FIX 6, P5.118).
///
/// The reply and the alert go out as **one** owned value carrying the circuit
/// they came from and the job's place, because the two findings are one defect
/// seen twice: a completion that is seated by agent id at delivery time reaches
/// whichever session holds that agent when it lands, and a completion that frees
/// its place before the frame has consumed it lets the bound count jobs the
/// viewer is still being told about. One value fixes both — the circuit is
/// captured at admission, and **every** value the job posts holds the job's
/// place, so the place is free only when the frame has consumed or dropped the
/// last of them (Q912 FIX 5's second half: a worker aborted between two blocks
/// then cannot free a place whose answer the frame still holds).
///
/// The pin does the same twice over. `CreateNewInventoryItem`'s core
/// (`Scene.Inventory.cs` 1745-1786) takes `remoteClient` — the client the
/// packet arrived on, captured when the method was invoked — and both of its
/// replies, `SendInventoryItemCreateUpdate` at 1777 and
/// `SendAlertToUser` at 1781, are calls on that one object; neither re-resolves
/// it. And the packet that object sends rides that client's own connection:
/// `LLClientView.OutPacket` ends in `m_udpServer.SendPacket(m_udpClient,
/// packet, ...)` (`LLClientView.cs` 12928 and 12970 at Pin10 `7dbaf74dd6`),
/// where `m_udpClient` is the connection this client arrived on. A circuit that
/// has gone leaves the packet with it and does not find a replacement, which is
/// what [`Self::circuit`]'s `None` says here.
#[derive(Debug)]
pub struct OpAnswer {
    /// The editor, copier or linker the answer is for: the circuit's
    /// authenticated agent, as on the job. The frame needs it even where the
    /// circuit carries the packet, because the bulk element is queued on the
    /// agent's event queue through the region-installed sink and not on a feed.
    pub actor: Uuid,
    /// The circuit the packet arrived on, captured by the frame at admission
    /// (Q912 FIX 6). `None` when no viewer was attached to [`Self::actor`] then:
    /// the frame drops the payload instead of sending it, which is what the
    /// pin's `OutPacket` does with no circuit and what `Scene::send` already
    /// does for an agent it holds no viewer.
    pub circuit: Option<Arc<ViewerFeed>>,
    /// What the worker sends, or `None` for the job's last post, which carries
    /// nothing to seat.
    pub payload: Option<OpDelivery>,
    /// The job's place in `region.inventory-op-jobs`, held by **every** value the
    /// job posts and by the job itself until it ends (Q912 FIX 5). The frame
    /// drops a value after seating its payload and the place comes back with its
    /// last holder, so a frame that falls behind holds capacity instead of
    /// accumulating completions and alerts past the bound — and so a worker the
    /// region's shutdown aborts between two blocks cannot free a place whose
    /// answer the frame is still holding. A job that sends nothing posts nothing
    /// and its worker drops the place itself, exactly as a removal's does.
    pub slot: MoveSlot,
}

impl OpAnswer {
    /// One thing the pin sends: a payload, the circuit it rides, and a holder of
    /// the job's place. The circuit is an `Arc` reference so each post the job
    /// makes clones the one feed the frame captured at admission and none of them
    /// takes it; the place is cloned in from the job, so every post holds it and
    /// the count moves once with the last (Q912 FIX 5).
    pub fn sent(
        actor: Uuid,
        circuit: Option<&Arc<ViewerFeed>>,
        payload: OpDelivery,
        place: MoveSlot,
    ) -> Self {
        Self {
            actor,
            circuit: circuit.cloned(),
            payload: Some(payload),
            slot: place,
        }
    }

    /// The job's last post: a holder of the place and no payload. The worker
    /// posts this only when the job sent something, because a job that sent
    /// nothing has nothing on the frame's channel to wait for and frees its own
    /// place, as [`OpJob`]'s removal does.
    pub fn ended(actor: Uuid, circuit: Option<&Arc<ViewerFeed>>, place: MoveSlot) -> Self {
        Self {
            actor,
            circuit: circuit.cloned(),
            payload: None,
            slot: place,
        }
    }
}

/// One admitted gesture toggle, queued by the frame for the region's inventory
/// worker. One job per packet and not one per block, because the pin raises
/// `OnActivateGesture` per block and runs that block's two service calls on the
/// packet's own handler thread (`LLClientView.cs` 11512-11517 over
/// `GesturesModule.cs` 82-95); a job per packet keeps the whole walk in one
/// place and in packet order, the way [`RemoveJob`] keeps a 284's two deletes in
/// one.
#[derive(Debug)]
pub struct GestureJob {
    /// The toggler: the circuit's authenticated agent, which is the principal
    /// `GesturesModule.ActivateGesture` (86) and `DeactivateGesture` (101) give
    /// to `GetItem` as `client.AgentId`. Never an id the packet carries: both
    /// handlers read no agent id of their own, and `valid_packet_ids` has
    /// already compared the packet's `AgentData` with this circuit's.
    pub actor: Uuid,
    /// The `Data.ItemID` ids, in packet order. An `ActivateGestures` (316)
    /// block also carries `AssetID` and `GestureFlags` and a
    /// `DeactivateGestures` (317) block carries `GestureFlags`, and none of the
    /// three is read: the delegate at `IClientAPI.cs` 406 names its two ids the
    /// wrong way round against the call at `LLClientView.cs` 11514-11516, and
    /// the one subscriber (`GesturesModule.cs` 82, subscribed at 78) reads only
    /// its `gestureId`, which is the packet's `ItemID`; `GestureFlags` is read by
    /// neither handler. `docs/found/Q929.md` records the pair.
    pub items: Vec<Uuid>,
    /// `true` for `ActivateGestures` (316), whose module sets bit 1 (89), and
    /// `false` for `DeactivateGestures` (317), whose clears it (104).
    pub active: bool,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission. A gesture answers the viewer with nothing — neither handler
    /// sends the packet's own client any packet — so there is no delivery for the
    /// frame to apply and the worker frees this place itself ([`MoveSlot`]), as
    /// a removal does.
    pub slot: MoveSlot,
}

/// One admitted viewer inventory operation, whichever of the region's packets
/// raised it. The region holds one inventory worker and one bound
/// (`region.inventory-op-jobs`), and the frame's one queue carries all eight
/// kinds, so a move, a removal, a create, a folder op, the three edits and a
/// gesture toggle compete for the same places and no worker can be starved
/// by another's queue.
///
/// **Four of the eight carry the circuit their packet arrived on and four do
/// not, and the difference is what each one sends back** (Q911 finding 5). A job
/// whose answer is a packet of its own — [`CreateJob`], [`UpdateJob`],
/// [`CopyJob`] and [`LinkJob`] — holds [`OpAnswer::circuit`], stamped by the
/// frame's admission at the one moment it can be read (`Scene::viewers` is the
/// frame thread's own state, D39) and cloned into every post the worker makes.
/// The pin sends all four to the `remoteClient` the packet arrived on and
/// re-resolves nothing, so a job that resolved its feed by agent id at delivery
/// would hand a creator who reconnected during the write the old circuit's
/// callback id — which is what Q912 FIX 6 closed for the three edits and what
/// the create now shares.
///
/// A job that sends no packet of the client's holds no circuit, because there is
/// no delivery for a reconnect to misdirect:
///
/// - [`MoveJob`] (Q854) answers with `BulkUpdateInventory` elements, which the
///   pin hands to the agent's event queue module and not to a packet of the
///   client's (`SendBulkUpdateInventoryItem`, `LLClientView.cs` 2855-2859), and
///   Ferroan queues them through the region-installed sink at
///   [`move_item_done`](crate::TerrainFrame::move_item_done) — a resolution path
///   of its own with no viewer lookup in it, so there is no moment for a
///   reconnect to slip between. Its completions do not ride [`OpAnswer`] at all.
/// - [`RemoveJob`] (Q855) and [`FolderJob`] (Q911) answer nothing: the pin's three
///   removal handlers and its four folder scene methods send the creator no event,
///   and a refusal is a log line and not a packet
///   (`Scene.PacketHandlers.cs` 639-735).
///
/// A circuit field on either of those last two would be unread, and an unread
/// field on an admitted job is a door the next change walks through without
/// noticing that nothing seats it.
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
    /// A `CreateInventoryItem` (305, Q911): the service half stores the
    /// item and answers the creator's 267 with the packet's callback id.
    Create(CreateJob),
    /// A folder-family packet — `CreateInventoryFolder` (273),
    /// `UpdateInventoryFolder` (274), `MoveInventoryFolder` (275) or
    /// `PurgeInventoryDescendents` (285) (Q911): the service half writes the
    /// folder and answers nothing.
    Folder(FolderJob),
    /// A `RemoveTaskInventory` (287, Q938): the service half
    /// reads the agent's Trash folder, adds the copy `MoveTaskInventoryItem`
    /// (2056-2073) built for the remover and answers its
    /// `UpdateCreateInventoryItem`. The prim half of 1931-1943 — the row leaving
    /// the part and the properties reply — runs on the frame after this job's
    /// completion, as 1939 runs it after 1922's add and not before.
    RemoveTaskItem(RemoveTaskItemJob),
    /// An `UpdateInventoryItem` (266, Q912): the service half writes the item
    /// back and answers with one bulk element per block that asked for one.
    Update(UpdateJob),
    /// A `CopyInventoryItem` (269, Q912): the service half adds a copy per
    /// block and answers each with the item's create-update.
    Copy(CopyJob),
    /// A `LinkInventoryItem` (426, Q912): the service half adds the link and
    /// answers with its create-update.
    Link(LinkJob),
    /// An `ActivateGestures` (316) or `DeactivateGestures` (317) (Q929): the
    /// service half sets or clears bit 1 of every listed item and answers
    /// nothing.
    Gesture(GestureJob),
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
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission and freed when the frame applies the completion
    /// ([`MoveSlot`]). Not `Clone`.
    pub slot: MoveSlot,
    /// The admission generation of the circuit that admitted this move: the `Uuid`
    /// the region made for that circuit at admission (`simulation.rs` 1279-1345),
    /// stamped into the 288 by the receiving circuit and carried here by the frame
    /// (Q915's design, point 1). The completion the worker posts carries it back and
    /// the frame re-runs the deferred drags of that circuit's queue only, so a
    /// completion from a circuit that has closed — or that a re-arrival has replaced
    /// — leaves the seated circuit's queue alone, as the pin disposes the closed
    /// circuit's queue with the circuit (`JobEngine.cs` 107, 123, 221).
    pub generation: Uuid,
}

/// One item a viewer took out of an object's contents (Q938): the Trash read, the
/// service add and the reply it owes. The pin raises this from
/// `LLClientView.HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641),
/// which reads `InventoryData.ItemID` and `InventoryData.LocalID` and invokes
/// `OnRemoveTaskItem`; `Scene.cs` 3687 wires that to `Scene.RemoveTaskInventory`
/// (`Scene.Inventory.cs` 1899-1944), which gates it, finds the row, reads the
/// agent's Trash folder at 1916 and calls `MoveTaskInventoryItem` (2056-2073) at
/// 1922 — the same method 288's `ClientMoveTaskInventoryItem` calls at 2110, and
/// so the same add, the same 714 reply and the same 2069 prim-side removal.
///
/// What 287 adds to 288 is the destination. 288's folder comes off the packet and
/// travels in [`MoveTaskItemJob::folder`]; 287's is read from the service, and the
/// pin reads it *before* the move (1916 before 1922), so this job reads it too and
/// the row it carries is built without a folder. The pin has no null check
/// between the two: `destFolder.ID` at 1922 throws a `NullReferenceException` for
/// an agent the service answers no Trash folder for, which ends the handler with
/// nothing stored and nothing replied. Ferroan's worker reads the same `Err`/none
/// as that throw and posts the frame's threw completion, which frees
/// the job's place and releases the circuit's queue and runs no removal — the
/// closest honest equivalent, recorded in `docs/found/Q938.md`.
///
/// Everything the frame can decide it has decided: the seat, the prim, the group,
/// `CanEditObjectInventory` (`PermissionsModule.cs` 1390-1403), the row, and the
/// copy [`AgentTaskItem`] that `CreateAgentInventoryItemFromTask` (1950-2023)
/// would build — a refused build answers the viewer's alert at 1927-1928 and
/// posts no job at all, so the Trash read the pin would have made at 1916 is
/// never made here, and the folder is spent only by the add. Unobservable for
/// every agent but one, and the one is named rather than assumed: the pin
/// evaluates `destFolder.ID` where 1922 calls `MoveTaskInventoryItem` and so
/// throws before 1964's transfer test ever runs, while Ferroan answers the gate
/// and the row first and the alert with them — so an agent the service answers no
/// Trash folder for *and* a row that cannot be transferred hears the alert here
/// and nothing on the pin. It takes both absences at once, and a real inventory
/// service answers a Trash folder for every avatar:
/// [TB477](../../../docs/tranquillity-bugs/tb477-a-delete-with-no-trash-folder-throws-out-of-the-scene-method.md)
/// files the dereference the pin raises and Ferroan does not, and its "Ferroan
/// does" cell names this corner as the second of the two divergences, says which
/// of the fixture's cases almost reaches it, and says why no recorded case
/// holds both absences.
#[derive(Debug)]
pub struct RemoveTaskItemJob {
    /// The remover: the circuit's authenticated agent, which is the
    /// `remoteClient.AgentId` the pin gives to `GetFolderForType` at 1916, to
    /// `CreateAgentInventoryItemFromTask` at 2062 and to `AddInventoryItem` at
    /// 2067. Never an id the packet carries.
    pub actor: Uuid,
    /// The part the item is leaving, by local id. The frame needs it after the
    /// add to run 1931's re-check and the removal at 1939, and the part is a
    /// linkset member in its own right and not necessarily the group's root.
    pub local_id: u32,
    /// The task item leaving the part, `InventoryData.ItemID`.
    pub item_id: Uuid,
    /// The copy the frame built, as `MoveTaskInventoryItem` (2062) holds it after
    /// `CreateAgentInventoryItemFromTask` and before `agentItem.Folder` is set at
    /// 2066. The folder is *not* here: this job reads the Trash folder and sets
    /// it, as 2066 sets the packet's.
    pub item: crate::buy::AgentTaskItem,
    /// The job's place in `region.inventory-op-jobs`, reserved by the frame's
    /// admission and freed when the frame applies the completion
    /// ([`MoveSlot`]). Not `Clone`.
    pub slot: MoveSlot,
    /// The admission generation of the circuit that admitted this delete, for the
    /// reason [`MoveTaskItemJob::generation`] gives: 287 is registered on the same
    /// per-view `JobEngine` as 288 (`LLClientView.cs` 8612 beside 8613), so the
    /// two share one circuit's queue and one circuit's identity.
    pub generation: Uuid,
}

/// One admitted operation's place in the bound `region.inventory-op-jobs`
/// (Q854's independent review, the finding "completed moves bypass the queue
/// bound"). The name is Q854's and says "move" because a move was the only job
/// then; Q855's removals hold the same place under the same bound, Q911's
/// create and its four folder operations join them, and Q929's gesture toggles
/// hold the same place for the same reason, so what the slot counts is
/// operations and not moves.
///
/// The frame's inbox is a channel of [`INVENTORY_OP_JOBS`] slots, and a tokio
/// channel gives a slot back when the receiver takes its job — so the worker
/// was free to take the next packet while the frame had not yet seated the
/// rows it owed, and a frame that fell behind accumulated an unbounded number
/// of viewer-originated completions. This slot is the bound's own counter and
/// is freed when the frame has *applied* everything the job owed, so capacity
/// comes back through delivery and a slow frame holds it. Which door does the
/// freeing differs by job, and the reason is always the same — there has to be
/// something on the frame's channel for the free to follow:
///
/// - a **move** (Q854) posts its rows through
///   [`TerrainFrame::move_item_done`](crate::TerrainFrame::move_item_done) and
///   then [`TerrainFrame::move_job_done`](crate::TerrainFrame::move_job_done),
///   whose arm drops the slot;
/// - a **removal** (Q855) and a **gesture toggle** (Q929) each always deliver
///   nothing, so their workers always free the place themselves when the job
///   drops;
/// - a **create** (Q911) posts its `UpdateCreateInventoryItem` (267), or the
///   pin's "Failed to create item" alert in its place, as one [`OpAnswer`]
///   each and every one of those values holds a place, exactly as an edit's
///   does; a create the service refused, whose add failed or whose folder
///   could not be resolved, sends nothing and its worker frees the place
///   itself;
/// - a **folder operation** (Q911) delivers nothing — the pin's four scene
///   methods send the creator no event — so its worker always frees the place
///   itself when the job drops;
/// - an **edit, a copy or a link** (Q912) posts one [`OpAnswer`] per thing it
///   sends and **every one of those values holds a place**
///   ([`TerrainFrame::op_answer`](crate::TerrainFrame::op_answer)), so the
///   frame's arm frees the last of them when it has consumed it. The
///   create-failure alert counts as one of those things (Q912 FIX 5): an
///   alert-only job holds its place until the frame has consumed the alert,
///   which is what stops a delayed frame from accumulating failed copies past
///   the bound. A job that sends nothing at all posts nothing to wait for and
///   its worker frees the slot itself, which is the same bound and costs no
///   request.
///
/// A place is **shared, and its last holder frees it** (Q912 FIX 5), because an
/// edit's worker posts its answers one at a time and then runs the blocks behind
/// each one. The region's shutdown aborts that worker wherever it has got to
/// (`crates/ferroan-region/src/startup.rs` 3771), and a place only the worker
/// held would be freed by the abort while the frame still held the answers the
/// worker had posted — so the bound would count neither the job nor the alert
/// the viewer has not been told about. Cloning takes no second count: the
/// counter is taken once by [`MoveSlot::take`] and comes back once, with the
/// last holder, so the bound counts jobs and not answers.
///
/// The shape the buy, take and set-home slots follow: reserved before the work
/// is built, so a refused packet allocates nothing, and dropped — by the frame,
/// by the worker, or by an abort — to free the place.
pub struct MoveSlot(Option<Arc<Place>>);

/// One job's place, behind the [`Arc`] every holder of it shares. The counter
/// moves when the last of those holders drops it and not when each one does,
/// which is what lets a job's posted answers and its worker hold the same place.
struct Place {
    waiting: Arc<AtomicUsize>,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
    }
}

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
            return Some(Self(Some(Arc::new(Place {
                waiting: Arc::clone(waiting),
            }))));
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

impl Clone for MoveSlot {
    /// Another holder of the same place. The count was taken by
    /// [`MoveSlot::take`] and is not taken again here; it comes back with the
    /// last holder of the place, whoever that turns out to be — the worker, the
    /// frame's channel, or the frame itself once it has consumed the value
    /// carrying it (Q912 FIX 5).
    fn clone(&self) -> Self {
        Self(self.0.as_ref().map(Arc::clone))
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
