// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The viewer's own inventory operations (Q854, P5.101, Q855, P5.102, and
//! Q911, P5.117): the packets a viewer sends to reorganise the inventory of
//! the agent on the circuit, as `LLClientView` decoded them and the region's
//! inventory worker answers. Q854 is the move, `MoveInventoryItem` (268),
//! which reads rows back and seats them on the mover's viewer; Q855 is the
//! removal family, `RemoveInventoryItem` (270), `RemoveInventoryFolder` (276)
//! and `RemoveInventoryObjects` (284), which delete and answer nothing;
//! Q911 is the create family — `CreateInventoryItem` (305), whose answer is
//! the `UpdateCreateInventoryItem` (267) carrying the viewer's callback id —
//! and the folder family, `CreateInventoryFolder` (273),
//! `UpdateInventoryFolder` (274), `MoveInventoryFolder` (275) and
//! `PurgeInventoryDescendents` (285). All four kinds are one job on the
//! frame's one queue under one bound, [`OpJob`].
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

/// One admitted viewer inventory operation, whichever of the region's packets
/// raised it. The region holds one inventory worker and one bound
/// (`region.inventory-op-jobs`), and the frame's one queue carries all four
/// kinds, so a move, a removal, a create and a folder op compete for the same
/// places and no worker can be starved by another's queue.
#[derive(Debug)]
pub enum OpJob {
    /// A `MoveInventoryItem` (268, Q854): the service half posts a
    /// `BulkUpdateInventory` element per row it reads back.
    Move(MoveJob),
    /// A `RemoveInventoryItem` (270), `RemoveInventoryFolder` (276) or
    /// `RemoveInventoryObjects` (284) (Q855): the service half deletes and
    /// answers nothing.
    Remove(RemoveJob),
    /// A `CreateInventoryItem` (305, Q911): the service half stores the
    /// item and answers the creator's 267 with the packet's callback id.
    Create(CreateJob),
    /// A folder-family packet — `CreateInventoryFolder` (273),
    /// `UpdateInventoryFolder` (274), `MoveInventoryFolder` (275) or
    /// `PurgeInventoryDescendents` (285) (Q911): the service half writes the
    /// folder and answers nothing.
    Folder(FolderJob),
}

/// One admitted operation's place in the bound `region.inventory-op-jobs`
/// (Q854's independent review, the finding "completed moves bypass the queue
/// bound"). The name is Q854's and says "move" because a move was the only job
/// then; Q855's removals hold the same place under the same bound, and Q911's
/// create and its four folder operations join them, so what the slot counts is
/// operations and not moves.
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
/// itself, which is the same bound and costs no request; a removal and a folder
/// operation always deliver nothing, so their worker always frees the place,
/// and a create frees it that way only where the service refused, the add
/// failed or an alert answered in place of the 267.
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
