// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The seven inventory write steps of the first-hour walk that Q967 teaches:
//! `create-folder`, `create-notecard`, `create-script`, `rename-item`,
//! `copy-item`, `move-item` and `delete-item`, beside the two readers the
//! object-contents and land steps need.
//!
//! They are one family because they share one chain of state and one pair of
//! witnesses, and both halves belong beside the packets that feed them. The
//! chain runs in the walk's own step order, which is the brief's order and not
//! this file's: `create-folder` makes the folder the item steps write into,
//! `create-notecard` makes the item `rename-item` renames, `create-script` makes
//! the item `copy-item` copies, and `copy-item` makes the item `move-item` moves
//! and `delete-item` deletes. A step whose predecessor left nothing records
//! `super::first_hour::Knock::Unready` and not a
//! `super::first_hour::Verdict::Missing`, for the reason that variant gives: no
//! packet went out, so there is no answer to be missing.
//!
//! # The two witnesses, and which step owes which
//!
//! The pin answers **three** of the seven on the circuit and sends **nothing at
//! all** on the circuit for the other four, so the walk cannot use one witness
//! for all seven. Both halves were read at Pin10 `7dbaf74dd6`.
//!
//! **The circuit half** is `UpdateCreateInventoryItem` (267), which
//! `LLClientView.SendInventoryItemCreateUpdate` (2867-2918) builds and
//! [`create_read`] reads. `CreateNewInventoryItem` (`Scene.Inventory.cs`
//! 1745-1786) numbers the item with `ID = UUID.Random()` (1756), stores it, and
//! then -- and only when the store took it -- `remoteClient.SendInventoryItemCreateUpdate(item,
//! callbackID)` at **1775-1778**. That is the same sender the take of Q935
//! reads, and `first_hour_objects::TAKE_ANSWERS` names the same message number
//! for it; the two are told apart by the callback, which the take's call passes
//! as zero (`InventoryAccessModule.CopyBundleToInventory` at
//! `InventoryAccessModule.cs` 635, `SendInventoryItemCreateUpdate(item, 0)`) and
//! these three pass as the request's own.
//!
//! The three reach it by three roads, all ending at 1775-1778.
//! `CreateInventoryItem` (305) is raised at
//! `InventoryAccessModule.CreateNewInventoryItem` (160-302), whose
//! `switch (assetType)` at 224-287 sends a **Notecard** to 262-271 with
//! `Constants.EmptyNotecardID` and an **LSLText** to 247-260 with
//! `GetDefaultScriptAsset`, each calling `m_Scene.CreateNewInventoryItem`.
//! `CopyInventoryItem` (269) is `Scene.CopyInventoryItem` (1592-1645), which
//! reaches the same private method twice, at **1625-1629** for the owner's own
//! item and **1638-1642** for another's.
//!
//! **The fetch half** is a `FetchInventoryDescendents2` the walk posts itself,
//! through `super::fetch_folder` exactly as `attach.rs` (186-206) and
//! `perm_deny.rs` (384-401) post it, because for these four the pin sends
//! nothing on the circuit:
//!
//! * `CreateInventoryFolder` (273) is `HandleCreateInventoryFolder`
//!   (`Scene.PacketHandlers.cs` 639-650), which builds an `InventoryFolderBase`
//!   from the packet's own `FolderID`, `Name`, `Type` and `ParentID` and calls
//!   `AddFolder`, logging a warning when it refuses. No client method is called
//!   and no event is raised, so nothing reaches the circuit. The dispatcher at
//!   `LLClientView.cs` 10372-10379 carries no session guard either, unlike the
//!   item handler beside it at 10411-10427.
//! * `UpdateInventoryItem` (266) is `Scene.UpdateInventoryItem` (1016-1166),
//!   where `sendUpdate` is set at **1041** and **1050** for the two landmark
//!   rules and at **1138** for a wearable flag change, and
//!   `if (sendUpdate) SendBulkUpdateInventory(item)` runs at 1156-1157. An
//!   ordinary rename sets none of the three, so it sends nothing.
//! * `MoveInventoryItem` (268) is `Scene.MoveInventoryItem` (1685-1700), which
//!   calls `MoveItems` at 1691 and then `SendBulkUpdateInventory` once per item
//!   at **1694-1699**. **That is not a circuit packet, and the reason this
//!   row's `untried.txt` line used to carry was wrong about it**. The chain runs
//!   through three methods and ends on the HTTP event queue:
//!   `LLClientView.SendBulkUpdateInventory` (2843-2853) hands an item to
//!   `SendBulkUpdateInventoryItem` (2855-2859), which asks
//!   `Scene.RequestModuleInterface<IEventQueue>()` and calls
//!   `eq?.SendBulkUpdateInventoryItem(item, m_agentId, transationID)` (2858);
//!   the pinned tree has **one** implementation of that interface,
//!   `EventQueueGetModule`, a partial class declared over
//!   `EventQueueGetModule.cs` 50 and `EventQueueGetHandlers.cs` 38, whose
//!   `SendBulkUpdateInventoryItem` (`EventQueueGetHandlers.cs` 466-516) opens
//!   with `StartEvent("BulkUpdateInventory")` (470), fills the document with
//!   `LLSDxmlEncode2.AddElem` and finishes with
//!   `Enqueue(EndEventToBytes(sb), avatarID)` (515). `Enqueue` is the caps
//!   module's own queue and not the circuit, so a move owes the same fetch as a
//!   rename, and the fetch witness the brief rules for the four is the only
//!   witness either server can give. A first draft of this paragraph named
//!   `EventQueueGetModule.cs` as the file holding 466-516 and called the two
//!   halves of one partial class two implementations; both are corrected here
//!   rather than left, because the claim the paragraph rests on -- that the
//!   answer leaves by a channel this walk does not read -- is the claim a
//!   reviewer checks first.
//! * `RemoveInventoryItem` (270) is `Scene.RemoveInventoryItem` (1855-1863),
//!   which deletes the items and returns. It sends nothing, and a deletion has
//!   no answer packet to look for anywhere.
//!
//! A fetch witness is read by [`read_fetch`] and [`shows`], and the walk runs it
//! in its own poll loop because the inventory service is a different process
//! from the region and a write is not necessarily visible the instant the
//! handler returns.
//!
//! **The reply's shape is the pin's and not the sibling readers'.** A
//! `FetchInventoryDescendents2` reply is a `folders` array of one collection per
//! folder asked for, and a collection carries seven keys -- `folder_id`,
//! `agent_id`, `owner_id`, `descendents`, `version`, `categories` and `items`
//! (`FetchInvDescHandler.cs` 188-230 at Pin10 `7dbaf74dd6`) -- with the child
//! folders under **`categories`** keyed by **`category_id`** (200-211) and no
//! `name` or `parent_id` on the collection itself. Ferroan writes the same keys
//! in `folder_llsd` and `category_llsd`, in
//! `crates/ferroan-region/src/fetch_caps.rs`. The
//! first draft of [`read_fetch`] read the children from a `folders` array keyed
//! by `folder_id`, taking the shape from `attach.rs` and `perm_deny.rs`, and
//! both of those read **only** the collection's `items` -- a key the pin does
//! write -- so neither ever witnessed the key holding the children and neither
//! could contradict it; the draft's own fixture wrote the children under
//! `folders` as well, so reader and fixture agreed on a shape no server sends.
//!
//! **The first C# leg is what sent me to the pin, and it is not what falsified
//! the draft.** That leg recorded `create-folder` MISSING, and the reading taken
//! at the time was that the walk had asked the reply the wrong question and
//! `rename-item` one step later had proved the folder was there; both halves are
//! wrong. The folder was not there -- the packet carried folder type 0 and
//! `AddFolder` refused it, as [`FOLDER_TYPE_NONE`] records -- so no child folder
//! existed under the root for either reader to miss, and that run could not tell
//! the two readers apart. What falsifies the draft is the pin's writer and
//! Ferroan's, cited above; the *recording* of it is the third C# leg, which
//! PASSed `create-folder` on "a folder called first hour 967 folder under its
//! parent" once the type was corrected, and which can only have come out of
//! `categories`, since [`Folder::folders`] is filled from nowhere else. That
//! quote is the wording the witness had when the leg ran: [`describe`] now
//! names the id beside the name, and no leg has been re-run since, so the
//! recording is of the name-and-parent witness and not of the id one.
//!
//! The second leg carries one finding of its own, and it is about the region and
//! not the reader: `create-folder` was refused and the six steps behind it still
//! passed, because `GetFolderContent` sets `inventory.FolderID = folderID`
//! unconditionally (`XInventoryService.cs` 475) and so answers a fetch of a
//! folder the store does not have with the items stored under that id. A walk
//! whose witness is "an item under this parent" therefore cannot tell a parent
//! that exists from one it asked for and was refused; only the step that asks
//! for the *folder* can, and that is `create-folder` alone. Six PASS rows were
//! real and not one of them was evidence about the folder.
//!
//! **The folder's own witness asks for the id, and asking for the name and the
//! parent alone does not.** That same unconditional `FolderID` is what makes a
//! witness of "a folder called this under that parent" satisfiable by a reply
//! carrying a folder under **another** id, so a region that drew its own would
//! leave the chain writing into a parent that does not exist with every row
//! behind it green. [`Shown::Folder`] therefore carries the id the walk chose and
//! [`shows`] matches `category_id` beside the name and the parent, which is the
//! one question only a region that stored the packet's own `FolderID` can answer
//! yes to.
//!
//! # What this file does not do
//!
//! It does not wait, and it bounds nothing. Every wait belongs to
//! `super::first_hour`: the three circuit steps go through that module's answer
//! wait behind a `super::first_hour::Seek` these predicates answer, and the four
//! fetch steps through its own poll loop. The size of a fetch reply is already
//! bounded before it arrives -- `read_capped`, in `tools/bot/src/scenario.rs`,
//! reads every reply under the `BODY_LIMIT` that file holds and reports the bound
//! as `bot.cap-body`, and the LLSD parser holds what it builds to
//! `ferroan_llsd::MAX_PARSED_BYTES` -- so a scan bound here would be a second
//! bound on the same bytes, reporting nothing the first does not, and the walk's
//! four witnesses read `attach.rs`'s and `perm_deny.rs`'s unbounded arrays the
//! same way. What lives here is the packets, the two answer lists, the two
//! predicates and the folder reader: the things that have to agree with each
//! other, in one place, where a test can hold them together.

use ferroan_llsd::Llsd;
use ferroan_protocol::msgs::{
    CopyInventoryItem, CreateInventoryFolder, CreateInventoryItem, MoveInventoryItem,
    RemoveInventoryItem, ReplyTaskInventory, RequestTaskInventory, UpdateCreateInventoryItem,
    UpdateInventoryItem, copy_inventory_item, move_inventory_item, remove_inventory_item,
    update_inventory_item,
};
use ferroan_protocol::{IncomingPacket, Msg, MsgId};
use uuid::Uuid;

use crate::session::Agent;

/// `AssetType.Notecard` and `InventoryType.Notecard`, both 7.
///
/// The two are the same number and not the same enum: the asset type is what
/// `InventoryAccessModule.CreateNewInventoryItem` switches on at 224-287 and
/// what the notecard branch at 262-271 stamps, and the inventory type is what
/// the item carries and what the folder-for-type fallback at 175-180 casts to a
/// `FolderType`. Neither enum is declared anywhere in the pin's own tree -- a
/// grep of the pinned C# finds no `enum AssetType` -- because the pin references
/// the `UtopiaSkye.OpenMetaverse.Types` assembly (`Directory.Build.props` 31)
/// and never compiles it. Ferroan records both values from
/// `crates/ferroan-scene/src/notecard.rs`, which cites libopenmetaverse
/// `OpenMetaverse.Types/Enums.cs` 73 and 210, and `docs/found/Q28g2.md`
/// measures them off the assembly instead.
pub(super) const ASSET_NOTECARD: i8 = 7;
pub(super) const INV_NOTECARD: i8 = 7;

/// `AssetType.LSLText` and `InventoryType.LSL`, both 10.
///
/// The same two enums and the same reason. The asset type is the LSLText branch
/// at 247-260, which takes `flags = subType` and the id from
/// `GetDefaultScriptAsset`; the inventory type is the one
/// `PermissionsModule.CanCreateUserInventory` (2478-2488) compares against
/// `InventoryType.LSL` before it can refuse, and the pin's own default for
/// `m_allowedScriptCreators` is `UserSet.All` (96), so it does not refuse.
/// `crates/ferroan-scene/src/inventory_ops_drive.rs` holds `INV_TYPE_LSL` and
/// `can_create_user_inventory` there returns true for every type but LSL under
/// the Administrators level.
pub(super) const ASSET_SCRIPT: i8 = 10;
pub(super) const INV_SCRIPT: i8 = 10;

/// `FolderType.None` (-1): the type of a folder a viewer makes for itself.
///
/// **Both servers read this byte, and the first draft of this family said
/// neither did.** The wire field is signed (`S8`,
/// `crates/ferroan-protocol/message_template.msg` 6095) and the pin narrows it
/// twice on the way to the store: `HandleCreateInventoryFolder`
/// (`LLClientView.cs` 10372-10379) raises `(ushort)invFolder.FolderData.Type`
/// at 10376 into a handler whose parameter is `ushort folderType`
/// (`Scene.PacketHandlers.cs` 639-640), and 642 builds the `InventoryFolderBase`
/// with `(short)folderType`, so -1 on the wire arrives as -1 and not as 255.
/// `XInventoryService.AddFolder` (508) then refuses the folder when the type is
/// anything but `None` (516), the parent is the owner's root (530) and
/// `GetSystemFolderForType` (532, defined 411-433 as a lookup of the root's own
/// children by type) already finds one (534). Zero is `FolderType.Texture` --
/// `folder_type_name` in `crates/ferroan-services/src/inventory/service.rs`
/// names it, and the comment over `get_system_folders` records the same zero as
/// the cause of AIS-COF-1 -- so a fresh account's
/// root-level Textures folder is exactly what the lookup found, and the refusal
/// is the one this family's first C# leg printed at `grid/robust.log`:
/// `System folder of type 0 already exists when tried to add first hour 967
/// folder to <root> for <agent>` (the pin writes it at 536-539 and returns
/// false at 540, `Scene.PacketHandlers.cs` 643-648 logs the failure the walk's
/// `grid/home/region.log` shows). `create-folder` therefore recorded MISSING
/// while the six steps behind it went on to store their items under a parent
/// that did not exist. -1 is the one value `AddFolder` skips the check for; the
/// port says so at `FOLDER_TYPE_NONE` in `service.rs`, and mirrors the check
/// itself and its warning in `add_folder`.
const FOLDER_TYPE_NONE: i8 = -1;

/// `PermissionMask.All` (`Util.cs` 86 at Pin10 `7dbaf74dd6`).
const PERMISSION_ALL: u32 = 0x8e000;

/// The message that answers the three circuit steps, and the only one that does.
///
/// Held beside the predicate rather than in the walk's own answer lists for the
/// reason `first_hour_objects::TAKE_ANSWERS` gives: a list naming a message the
/// predicate does not read is a step that can never answer, and a predicate
/// reading a message the list does not name is a step whose wait never runs. The
/// four fetch steps name nothing here, because the pin sends them nothing to
/// name.
pub(super) static CREATE_ANSWERS: [MsgId; 1] = [UpdateCreateInventoryItem::ID];

/// The message that answers `open-object-contents`, and the only one that does.
///
/// `ReplyTaskInventory` (290). `SceneObjectPartInventory.RequestInventoryFile`
/// (1521-1680) sends it on **every** road through the method, including the two
/// that carry no contents at all: a prim whose inventory serial is still zero
/// gets `SendTaskInventory(m_part.UUID, 0, Array.Empty<byte>())` at **1532**, an
/// empty item list gets the same at **1539**, a cached serial at **1575**, and a
/// built part at **1674** sends the serial and the file name only when
/// `m_inventoryFileData.Length > 2` and zeroes and nothing otherwise. The sender
/// is `LLClientView.SendTaskInventory` (2971-2989), which writes the part's full
/// id at offset 10 and the serial at 26, and Ferroan mirrors it in
/// `apply_request_task_inventory`, in
/// `crates/ferroan-scene/src/frame/scene_task_inventory_file.rs`.
///
/// So an empty object is not a missing answer, and a step that recorded MISSING
/// for one would be blaming a region for obeying the pin.
pub(super) static TASK_ANSWERS: [MsgId; 1] = [ReplyTaskInventory::ID];

/// What the region's answer to a create carries: the inventory item it stored and
/// the asset that item points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Created {
    /// `InventoryData.ItemID` -- the id the rename, the copy and the delete
    /// steps ask about.
    pub item: Uuid,
    /// `InventoryData.AssetID` -- **Q970's landmark step reads this one**, and it is
    /// the whole reason the field is here.
    ///
    /// The three create steps and the copy left it out for the reason
    /// `first_hour_objects::Taken::item` gives: no step of the walk asked for an
    /// asset, and a field nothing reads is a field a later reader takes for a fact.
    /// A landmark is the step that asks for one, and it asks for the asset and not
    /// for the item. `HandleTeleportLandmarkRequest` takes `Info.LandmarkID` as an
    /// **asset** id -- `LLClientView.cs` 10712-10717 at Pin10 `7dbaf74dd6`, the id
    /// handed to `m_assetService.Get` and never to the inventory -- and
    /// `CreateNewInventoryItem`'s landmark branch (`InventoryAccessModule.cs`
    /// 205-223) stores the asset first and then creates the item pointing at it, so
    /// the landmark's asset id is the block's `AssetID`. A step that teleported to
    /// the item id instead would hand the asset service an inventory item, get
    /// `Could not find the landmark asset data` back at 10730, and record a FAIL
    /// that reads like a door the server never opened.
    ///
    /// **No new check goes inside [`create_read`] for it.** The four creates that
    /// already read this answer have no asset of their own to compare a block's
    /// against, and a nil refusal added here would turn a region that numbers no
    /// asset into a FAIL for all four of them at once. The landmark step is the one
    /// that asked for an asset, so the landmark step is the one that refuses a nil
    /// one, on the [`CreateRead::Answer`] it was handed.
    pub asset: Uuid,
}

/// What one of the three create steps asked for, and the facts its answer is read
/// against.
///
/// Three fields and not a bare callback, because the reply carries the item's own
/// facts and not the request's. `SendInventoryItemCreateUpdate` writes
/// `AgentData.SimApproved` (`LLClientView.cs` 2877 at Pin10 `7dbaf74dd6`), the
/// block's `ItemID = Item.ID` (2883) and its `FolderID = Item.Folder` (2889), and
/// `Item.Folder` is where the item **ended up** and not where the request asked
/// for it -- `AddInventoryItem` may have moved it first (`Scene.Inventory.cs`
/// 614-672, the folder-for-type lookup at 629 rewriting it at 635 and the root
/// fallback at 639 rewriting it at 642, both before `AddItem` at 652). A reader that took the block's word for all three
/// would advance the chain on an item the region stored nowhere the step asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Create {
    /// The callback the step's request carried, and the number the answer's block
    /// has to carry to be this step's answer at all.
    pub callback: u32,
    /// The folder the step's request named, and the folder the answer's block has
    /// to name for the item to be where the chain looks for it.
    pub folder: Uuid,
    /// The item the step copies, for `copy-item` alone. A create that makes an
    /// item out of nothing has none, and the one shape this field refuses is a
    /// reply handing that item back as the copy.
    pub source: Option<Uuid>,
}

/// What an arriving packet is to a create step's wait.
///
/// The same three-way split `super::first_hour::Read` makes and
/// `first_hour_objects::TakeRead` restates, for the same reason.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CreateRead {
    /// The packet is the create's answer.
    Answer(Created),
    /// The packet is an `UpdateCreateInventoryItem` addressed to the walker, and
    /// its fields are not the ones this create asked for.
    Wrong(String),
    /// The packet is traffic that happened to be in flight, an answer to another
    /// question of this walk's, or a create addressed to another agent.
    Other,
}

/// Read one packet as the answer to a create asked by `who` for `want`.
///
/// The order is the order the packet can answer them, and the message number is
/// the first question rather than the last one: a zero-length body decodes to
/// zero-valued fields rather than failing, which is why `first_hour_objects::take_read`
/// opens the same way.
///
/// The agent id is read as a third thing and not two, for the reason
/// `first_hour_objects::take_read` gives: a nil id is what an empty or truncated
/// body decodes to and stays [`CreateRead::Other`], while another agent's id is
/// the region answering the walker's create with somebody else's item and is
/// [`CreateRead::Wrong`].
///
/// **The callback is the question this step asked, and a block carrying another
/// question's number is [`CreateRead::Other`] and not [`CreateRead::Wrong`].**
/// The walk asks five creates in one run and each names its own: the notecard, the
/// script, the copy, Q970's landmark, and the take whose call passes zero. So a
/// block that carries a different one is an answer to a question the walk already
/// asked and got, and reading it as a wrong answer would put this step's FAIL on a
/// packet that is not this step's. The hazard runs both ways, and the second way is
/// why the take's predicate matches the callback with it: a create step whose answer
/// arrived late would have its own 267 read by `take-object`, whose predicate
/// matched on the message number and the agent id alone before
/// `first_hour_objects::TAKE_CALLBACK` was added to it, and what that loopback run
/// did is recorded in `take_read`'s own note. What the callback does buy is
/// the absence. A region that answers a create with no block carrying *this*
/// number has not answered it, the wait runs out, and the row records a
/// `super::first_hour::Verdict::Missing` a gaps line can excuse -- the right
/// language for a door the server never opened.
///
/// **Four further facts are read against the request and not taken on trust**,
/// each of them a way for the chain to advance on an item nothing stored where the
/// next step looks for it, and listed in the order the code asks them:
///
/// - `AgentData.SimApproved` is the store's own word that it took the item, and
///   the pin writes `true` and nothing else -- `LLClientView.cs` 2877 at Pin10
///   `7dbaf74dd6`, and that one line is the whole of the field's writes in the
///   pin's `Source` tree -- so a 267 carrying false was written by a road that is
///   not the pin's sender, whatever its block says.
/// - `InventoryData.ItemID` is the id the chain runs on, and a create that stored
///   nothing numbered nothing: `CreateNewInventoryItem` never produces a nil id,
///   having drawn `UUID.Random()` at `Scene.Inventory.cs` 1756 before the block
///   was built from it at 1775-1777.
/// - `InventoryData.FolderID` is `Item.Folder` (`LLClientView.cs` 2889), which is
///   where the item **ended up** and not where the request asked for it:
///   `AddInventoryItem` may have moved it first (`Scene.Inventory.cs` 614-672, the
///   folder-for-type lookup at 629 rewriting `item.Folder` at 635 and the root
///   fallback at 639 rewriting it at 642, both before `AddItem` at 652). A copy the region stored in the root is not a copy
///   made in the folder the step named, and the move step behind it looks for the
///   copy in the root, so the walk would fetch a witness for an item that was
///   already there before `MoveInventoryItem` went out.
/// - `want.source` is the fourth and the only one no reply carries: a copy answered
///   with **its own source** is a region echoing back the id it was handed, which
///   the pin cannot do having drawn a fresh id for the new item at 1756, and the
///   move and the delete steps behind `copy-item` would then act on the original
///   script rather than on the copy.
///
/// The reply's own folder is read against `want` and **not** written back into
/// [`super::first_hour::Built`]: a step that recorded the folder the region named
/// would be writing down a fact about a region that had just answered wrong, and
/// the row is a FAIL either way.
pub(super) fn create_read(packet: &IncomingPacket, who: Uuid, want: &Create) -> CreateRead {
    if packet.id != UpdateCreateInventoryItem::ID {
        return CreateRead::Other;
    }
    let Ok(update) = packet.decode::<UpdateCreateInventoryItem>() else {
        return CreateRead::Wrong("an inventory create that would not decode".to_string());
    };
    if update.agent_data.agent_id.is_nil() {
        return CreateRead::Other;
    }
    if update.agent_data.agent_id != who {
        return CreateRead::Wrong(format!(
            "an inventory create for {} on the circuit of {}",
            update.agent_data.agent_id, who
        ));
    }
    let Create {
        callback,
        folder,
        source,
    } = *want;
    let Some(block) = update
        .inventory_data
        .iter()
        .find(|block| block.callback_id == callback)
    else {
        // Not a wrong answer: another question of this walk's, answered. See the
        // paragraph above.
        return CreateRead::Other;
    };
    if !update.agent_data.sim_approved {
        return CreateRead::Wrong(format!(
            "an inventory create the store had not approved, for callback {callback}"
        ));
    }
    if block.item_id.is_nil() {
        return CreateRead::Wrong(format!(
            "an inventory create for the walker that numbered no item for callback {callback}"
        ));
    }
    if block.folder_id != folder {
        return CreateRead::Wrong(format!(
            "an inventory create for callback {callback} that stored {} in {} and not in the {} asked for",
            block.item_id, block.folder_id, folder
        ));
    }
    if source == Some(block.item_id) {
        return CreateRead::Wrong(format!(
            "an inventory create for callback {callback} that handed back the {} it was asked to copy",
            block.item_id
        ));
    }
    CreateRead::Answer(Created {
        item: block.item_id,
        asset: block.asset_id,
    })
}

/// What an arriving packet is to `open-object-contents`' wait.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TaskRead {
    /// The packet is the reply to this prim.
    Answer,
    /// The packet is a `ReplyTaskInventory` for another task.
    Wrong(String),
    /// The packet is traffic that happened to be in flight.
    Other,
}

/// Read one packet as the answer to a task-inventory request for `task`.
///
/// `task` is the prim's **full** id and not its local id, which is the one
/// asymmetry in this family and the reason the request and the reply cannot be
/// matched by one field: `RequestTaskInventory` (289) carries
/// `InventoryData.LocalID` and `HandleRequestTaskInventory` (`LLClientView.cs`
/// 10592-10596) raises the local id alone, while `SendTaskInventory` is called
/// with `m_part.UUID` at every one of the four roads through `RequestInventoryFile`
/// (1532, 1539, 1575, 1674) and writes that into `TaskID`. Ferroan does the same
/// in `apply_request_task_inventory`, in
/// `crates/ferroan-scene/src/frame/scene_task_inventory_file.rs`, where the
/// part's uuid is what the packet carries.
///
/// A reply for another task is [`TaskRead::Wrong`] and not [`TaskRead::Other`],
/// which is the opposite of the callback's rule above and for the opposite
/// reason: a walk runs one of these steps and has no other task request in
/// flight, so a reply naming another prim is the region answering this question
/// with somebody else's contents and not traffic of its own.
pub(super) fn task_read(packet: &IncomingPacket, task: Uuid) -> TaskRead {
    if packet.id != ReplyTaskInventory::ID {
        return TaskRead::Other;
    }
    let Ok(reply) = packet.decode::<ReplyTaskInventory>() else {
        return TaskRead::Wrong("a task inventory reply that would not decode".to_string());
    };
    if reply.inventory_data.task_id.is_nil() {
        return TaskRead::Wrong("a task inventory reply that named no task".to_string());
    }
    if reply.inventory_data.task_id != task {
        return TaskRead::Wrong(format!(
            "a task inventory reply for {} and not for {}",
            reply.inventory_data.task_id, task
        ));
    }
    TaskRead::Answer
}

/// The `CreateInventoryFolder` the folder step sends: one folder, under the
/// walker's inventory root, with an id the **walk** chooses.
///
/// The client chooses it, and that is what makes the chain possible.
/// `HandleCreateInventoryFolder` (`LLClientView.cs` 10372-10379) raises
/// `FolderData.FolderID` unchanged and `Scene.PacketHandlers.cs` 639-650 builds
/// the folder from it, so the id the walk draws is the id the four item steps
/// name as their parent and the id the delete step's witness looks under. A
/// region that drew its own would leave the walk no way to learn it, because
/// nothing comes back on the circuit.
///
/// `ParentID` is the root the login reply named in `inventory_root`, and
/// `Type` is [`FOLDER_TYPE_NONE`]: the two together are the condition
/// `XInventoryService.AddFolder` refuses on, so the byte is load-bearing and
/// not decoration.
pub(super) fn create_folder(
    agent: Agent,
    parent: Uuid,
    folder: Uuid,
    name: &str,
) -> CreateInventoryFolder {
    let mut message = CreateInventoryFolder::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.folder_data.folder_id = folder;
    message.folder_data.parent_id = parent;
    message.folder_data.type_ = FOLDER_TYPE_NONE;
    message.folder_data.name = field(name);
    message
}

/// The `CreateInventoryItem` a create step sends: one item of `asset` and `inv`
/// type into `folder`, answered with `callback`.
///
/// `callback` is what [`create_read`] matches, and it is this step's own number
/// and no other. `TransactionID` stays zero, which is what keeps the create off
/// the transaction road at `InventoryAccessModule.cs` 185-197: a non-zero one
/// hands the request to `AgentTransactionsModule` and returns whatever that
/// answers instead of reaching the switch at 224-287.
///
/// `NextOwnerMask` is [`PERMISSION_ALL`], so the copy step's permission test at
/// `Scene.Inventory.cs` 1613-1614 -- `item.CurrentPermissions &
/// PermissionMask.Copy` -- passes on an item this family made: the create
/// branches hand `CreateNewInventoryItem` `PermissionMask.AllAndExport` as
/// `currentMask` (254-257 and the three beside it), `Copy` is `1 << 15`
/// (`Util.cs` 80) and is set in `All`.
///
/// `WearableType` is zero. The pin reads it only on the Clothing and Bodypart
/// branches (283-285), and neither `asset` this family sends is one.
pub(super) fn create_item(
    agent: Agent,
    folder: Uuid,
    callback: u32,
    name: &str,
    asset: i8,
    inv: i8,
) -> CreateInventoryItem {
    let mut message = CreateInventoryItem::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.inventory_block.callback_id = callback;
    message.inventory_block.folder_id = folder;
    message.inventory_block.next_owner_mask = PERMISSION_ALL;
    message.inventory_block.type_ = asset;
    message.inventory_block.inv_type = inv;
    message.inventory_block.name = field(name);
    message
}

/// The `CopyInventoryItem` the copy step sends: `old` into `folder` under
/// `name`, answered with `callback`.
///
/// `OldAgentID` is the walker's own id, which is the branch `Scene.CopyInventoryItem`
/// (1592-1645) takes at 1620: `remoteClient.AgentId.Equals(oldAgentID)` is the
/// first test of that `if` and the call at **1625-1629** is its body. The `else`
/// at 1634 is another agent's item and needs both a transfer permission and
/// `CanCopyUserInventory`, so a copy of the walker's own item never reaches it.
///
/// The library-first read at 1600-1601 runs before either and finds nothing for
/// an item the walker made: `LibraryService` is null on a grid with no asset
/// library, and `FindItem` on a root holding no such item answers null.
pub(super) fn copy_item(
    agent: Agent,
    callback: u32,
    old: Uuid,
    folder: Uuid,
    name: &str,
) -> CopyInventoryItem {
    let mut message = CopyInventoryItem::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .inventory_data
        .push(copy_inventory_item::InventoryData {
            callback_id: callback,
            old_agent_id: agent.agent_id,
            old_item_id: old,
            new_folder_id: folder,
            new_name: field(name),
        });
    message
}

/// The `UpdateInventoryItem` the rename step sends: `item` renamed, in `folder`,
/// still the inventory type it was created as.
///
/// The block fills five of the fifteen fields the pin raises, and the ten it
/// leaves at their defaults are not skipped, so what this documents is what the
/// rename costs and not what it leaves out. `HandleUpdateInventoryItem`
/// (`LLClientView.cs` 10479-10509 at Pin10 `7dbaf74dd6`) raises `ItemID`,
/// `FolderID`, `GroupID`, `GroupMask`, `EveryoneMask`, `NextOwnerMask`,
/// `GroupOwned`, `TransactionID`, `InvType`, `Flags`, `SaleType`, `SalePrice`,
/// `Name`, `Description` and `CreationDate`, and none of `CallbackID`,
/// `CreatorID`, `OwnerID`, `BaseMask`, `OwnerMask`, `Type` or `CRC`.
/// `Scene.UpdateInventoryItem` (1016-1166) writes `Name`, `Description` and the
/// low byte of `Flags` whatever the packet carries (1035, 1054-1055), writes the
/// seven group, sale and permission fields only inside
/// `itemUpd.NextPermissions != 0` (1062), which [`PERMISSION_ALL`] satisfies, and
/// calls `UpdateItem` at 1141.
///
/// Nine of the ten defaults are written to the item and the tenth, `TransactionID`,
/// is read once at 1144 to pick the branch and written nowhere. Of the nine,
/// `CreationDate` is the one the rename really changes and cannot help changing:
/// the walk sends zero, never learns the item's real creation date and 1120-1121
/// stamps the item with now, as it stamps a viewer that sends zero. `Description`
/// is the zero `create_item` sent and the region passed straight through (10420).
/// The other seven -- `Flags`' low byte, the two masks, the group pair and the sale
/// pair -- are fields neither packet carries, `HandleCreateInventoryItem`
/// (10411-10427) raising none of them, so the item holds what the region's own
/// create path left there and this step writes zeroes over it. No witness in this
/// chain reads any of the seven -- `rename-item` asks for a name, `move-item` and
/// `delete-item` for an item id, and `create-notecard`, `create-script` and
/// `copy-item` wait for the region's own answer to carry one -- so no row reports
/// the write either way.
///
/// `InvType` is filled from the item's own value, and that matters for the witness
/// and not only for politeness: 1127 writes it from the packet, so a block that left
/// it at zero would ask the region to rewrite the notecard as an inventory type it
/// is not, and the fetch would then show a second change this step never made -- the
/// witness would be witnessing the wrong write. `Type` is filled because a viewer
/// fills it, and the pin never raises it. `FolderID` is the folder the item is
/// already in and is inert, because 10498 raises it onto `itemUpd.Folder` and
/// 1125-1126 is a commented-out TODO: a rename does not move an item.
///
/// `TransactionID` is zero, as it is on every road through this packet except a
/// landmark move.
pub(super) fn rename_item(
    agent: Agent,
    item: Uuid,
    folder: Uuid,
    name: &str,
    asset: i8,
    inv: i8,
) -> UpdateInventoryItem {
    let mut message = UpdateInventoryItem::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .inventory_data
        .push(update_inventory_item::InventoryData {
            item_id: item,
            folder_id: folder,
            type_: asset,
            inv_type: inv,
            next_owner_mask: PERMISSION_ALL,
            name: field(name),
            ..Default::default()
        });
    message
}

/// The `MoveInventoryItem` the move step sends: `item` out of the folder it is
/// in and into `folder`, keeping `name`.
///
/// `Stamp` is false. The pin's `HandleMoveInventoryItem` (10525-10545) raises
/// `AgentData.AgentID`, `SessionID` and each block's `ItemID`, `FolderID` and
/// `NewName`, and `Scene.MoveInventoryItem` (1685-1700) passes none of `Stamp`
/// on to `MoveItems`; the field is on the wire and no reader on either side
/// consults it, so the walk sends what a viewer sends and claims nothing by it.
///
/// `NewName` is the item's own name, because a move is not a rename: the pin's
/// handler passes the packet's name through, and an empty one would rename the
/// item to nothing on a region that does not guard it.
pub(super) fn move_item(agent: Agent, item: Uuid, folder: Uuid, name: &str) -> MoveInventoryItem {
    let mut message = MoveInventoryItem::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .inventory_data
        .push(move_inventory_item::InventoryData {
            item_id: item,
            folder_id: folder,
            new_name: field(name),
        });
    message
}

/// The `RemoveInventoryItem` the delete step sends: `item` out of the inventory.
///
/// One block, and the pin reads nothing else of the packet --
/// `HandleRemoveInventoryItem` (10547-10559) raises the agent pair and each
/// block's `ItemID`, and `Scene.RemoveInventoryItem` (1855-1863) collects those
/// ids, calls `DeleteItems` and returns.
pub(super) fn remove_item(agent: Agent, item: Uuid) -> RemoveInventoryItem {
    let mut message = RemoveInventoryItem::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .inventory_data
        .push(remove_inventory_item::InventoryData { item_id: item });
    message
}

/// The `RequestTaskInventory` `open-object-contents` sends: one prim, by its
/// **local** id.
///
/// `AgentData` is the pair the pin's own handler raises --
/// `HandleRequestTaskInventory` (`LLClientView.cs` 10592-10596 at Pin10
/// `7dbaf74dd6`) reads `AgentData.AgentID` and `SessionID` and
/// `InventoryData.LocalID`, and nothing else on the packet -- and
/// `LocalID` is the local id and not the full id, which is the one asymmetry in
/// this family: the reply comes back by the full id, because `SendTaskInventory`
/// is called with `m_part.UUID` at every one of the four roads through
/// `SceneObjectPartInventory.RequestInventoryFile` (1532, 1539, 1575, 1674).
/// [`task_read`] therefore takes the full id and this builder takes the local one,
/// and the caller holds both in one [`super::first_hour::Rezzed`].
///
/// There is no file, no serial and no ask-for-contents flag on the packet. A viewer
/// asking what an object holds asks with this and nothing more, and the region
/// answers with the serial and the file name it has, or with zeroes when it has
/// neither -- which is why an empty object is still an answer and not a silence.
pub(super) fn task_inventory(agent: Agent, local_id: u32) -> RequestTaskInventory {
    let mut message = RequestTaskInventory::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.inventory_data.local_id = local_id;
    message
}

/// A variable-length field, NUL-terminated the way `Util.FieldToString` reads
/// one back.
///
/// `HandleCreateInventoryItem` (10411-10427) and its four neighbours raise names
/// and descriptions through `Util.FieldToString`, which cuts at the first NUL,
/// so a name the walk sent without one would be read to the end of the body and
/// carry whatever followed it. `world::box_at`'s name and
/// `super::first_hour::CHAT_TEXT` are the two this crate already sends and both
/// are terminated the same way.
fn field(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

/// Whether `id` is one of the steps whose witness is an inventory fetch and not
/// a circuit packet.
///
/// `super::first_hour::answers` names no message for these four, because the pin
/// sends none -- the four citations are in the module documentation -- so the
/// walk's one authority for "is this step knocked on" has to ask both halves. A
/// step named here with no arm in `super::first_hour::knock` falls to that
/// function's `_` and records the untried note the judge refuses, which is the
/// same guard every other step gets.
pub(super) fn fetched(id: &str) -> bool {
    matches!(
        id,
        "create-folder" | "rename-item" | "move-item" | "delete-item"
    )
}

/// Whether `id` is one of the steps of this family whose witness is the circuit
/// and not a fetch.
///
/// Kept beside [`fetched`] so the two lists are read together, and covering
/// `open-object-contents` because it is the eighth step of the family's state --
/// it reads a prim the walk rezzed -- while `select-land` is in neither, because
/// its witness is a `ForceObjectSelect` the walk builds and reads itself.
pub(super) fn knocked(id: &str) -> bool {
    matches!(
        id,
        "create-notecard" | "create-script" | "copy-item" | "open-object-contents"
    )
}

/// What one fetch-witness step looks for in a folder fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Shown {
    /// A folder called `name`, under `parent` and carrying the id `id`:
    /// `create-folder`.
    ///
    /// **The id is part of the witness and the name and the parent are not enough
    /// without it.** A fetch is answered for a folder the store does not hold --
    /// `GetFolderContent` sets `inventory.FolderID = folderID` unconditionally
    /// (`XInventoryService.cs` 475 at Pin10 `7dbaf74dd6`) and fills the two lists
    /// from whatever the store has under that id (449-467) -- so "a folder called
    /// this under that parent" is a sentence a reply under **another** id also
    /// satisfies. A region that drew its own folder id instead of the one
    /// `CreateInventoryFolder` carried would therefore leave the six steps behind
    /// it writing into a parent that does not exist while every one of them still
    /// passed, which is the vacuity this module's own account above records of the
    /// second live leg. The id is the one fact of the three that only a region
    /// which obeyed the packet can show: the walk chose it, the pin stores the
    /// packet's own (`Scene.PacketHandlers.cs` 642 builds an `InventoryFolderBase`
    /// from `folderID`, and `LLClientView.cs` 10372-10379 raises it unchanged), and
    /// the reply's child rows are keyed by `category_id`
    /// (`FetchInvDescHandler.cs` 205).
    Folder {
        name: &'static str,
        parent: Uuid,
        id: Uuid,
    },
    /// The item `item`, now called `name`: `rename-item`.
    ///
    /// **The id is part of the witness, for the reason [`Shown::Folder`] gives its
    /// own.** The request names the notecard in `UpdateInventoryItem` and the walk
    /// has held its id since `create-notecard`'s answer, but the witness asked only
    /// for a name -- so a listing holding the notecard under its **original** name
    /// and a sibling under the requested one satisfied it, and the row PASSed on a
    /// region that had renamed the wrong item or none at all. A name is a fact about
    /// a row and not a fact about the row, and this was the one witness of the four
    /// that was a name alone: [`Shown::Present`], [`Shown::Absent`] and
    /// [`Shown::Folder`] each carry an id, and the review found the fourth by
    /// supplying the listing that says so.
    Named { item: Uuid, name: &'static str },
    /// The item `id` is in this folder: `move-item`.
    Present(Uuid),
    /// The item `id` is not in this folder: `delete-item`.
    ///
    /// The one witness in this family that is a *negative*, and the reason
    /// [`read_fetch`] refuses a reply with no entry for the folder asked for
    /// rather than reading it: a delete the region never performed and a fetch
    /// that returned nothing at all look the same in a list, and only one of
    /// them is a pass.
    Absent(Uuid),
}

/// What `Shown` asks for, in the words a recording note carries.
pub(super) fn describe(want: &Shown) -> String {
    match want {
        Shown::Folder { name, id, .. } => {
            format!("the folder {id} called {name} under its parent")
        }
        Shown::Named { item, name } => format!("the item {item} called {name} in the folder"),
        Shown::Present(item) => format!("the item {item} in the folder"),
        Shown::Absent(item) => format!("no item {item} in the folder"),
    }
}

/// One folder fetch, read down to the two lists a witness asks of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Folder {
    /// The folders directly under the one asked for, as `(id, parent, name)`.
    ///
    /// A flat list and not a tree, because all four witnesses ask one question
    /// of it: whether some folder carries the id, the name and the parent the
    /// walk asked for, or some item carries an id. `create-folder`'s witness is a
    /// child of the root, so the root's own entry has to be walked into and not
    /// merely matched, and the id it looks for is the one it sent in
    /// `CreateInventoryFolder` and not one the reply chose.
    ///
    /// **The asked folder is not in it.** The pin's reply gives the collection
    /// no `name` and no `parent_id` of its own -- `FetchInvDescHandler.cs`
    /// 188-230 at Pin10 `7dbaf74dd6` -- so a tuple put there would carry an
    /// empty name and a nil parent, and the folder asked for is the argument
    /// this came from. Ferroan writes the same seven keys in `folder_llsd`, in
    /// `crates/ferroan-region/src/fetch_caps.rs`.
    pub folders: Vec<(Uuid, Uuid, String)>,
    /// The items of the folder the walk asked for, as `(id, name)`, sorted, or
    /// `None` where [`read_fetch`] found no array to read.
    ///
    /// **`None` is not an empty list.** The collection's `items` key was missing,
    /// held something other than an array, or held a row with no readable
    /// `item_id`, and the folder's contents are then unknown rather than empty.
    /// The distinction decides [`Shown::Absent`], which is a negative: over an
    /// unreadable folder it is satisfied by a listing that says nothing at all,
    /// and `delete-item` records a PASS on a region that never deleted anything.
    /// The pin always writes the key -- an empty array for a folder holding
    /// nothing (`FetchInvDescHandler.cs` 216-217 at Pin10 `7dbaf74dd6`) and every
    /// row through `InventoryItemBase.ToLLSDxml`, whose first line is
    /// `AddElem_item_id` (436) -- so an empty array is the pin's own shape for
    /// "nothing here" and stays evidence. What is refused is the absence of the
    /// array, and a row that cannot be named hides the items behind it.
    pub items: Option<Vec<(Uuid, String)>>,
}

/// What a fetch reply was, read as far as [`Folder`] goes.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Fetch {
    /// The reply carried an entry for the folder the walk asked for, so what it
    /// does and does not hold is evidence.
    Got(Folder),
    /// The reply carried no entry for it. Neither shown nor not shown: a
    /// witness that read this as [`Shown::Absent`] would pass a delete the
    /// region never performed, which is the vacuous pass [`Shown::Absent`]
    /// exists to refuse.
    Unasked,
}

/// Read a `FetchInventoryDescendents2` reply, keeping the folder the walk asked
/// for and the folders directly under it.
///
/// The reply is a `folders` array holding one collection per folder asked for,
/// and a collection carries seven keys at Pin10 `7dbaf74dd6`: `folder_id`,
/// `agent_id`, `owner_id`, `descendents`, `version`, `categories` and `items`
/// (`FetchInvDescHandler.cs` 188-230 in
/// `OpenSim.Capabilities.Handlers/FetchInventory/`). **The child folders are
/// under `categories` and keyed by `category_id`** (200-211), each row of
/// `category_id`, `parent_id`, `name`, `type_default` and `version`, and the
/// collection itself carries no `name` and no `parent_id`. Ferroan writes the
/// same seven and the same five at `crates/ferroan-region/src/fetch_caps.rs`
/// 2458-2476 and 2478-2486.
///
/// The first draft of this function read the children from a `folders` array
/// keyed by `folder_id`, copied from the shape `attach.rs` and `perm_deny.rs`
/// read -- and both of those read **only** the collection's
/// `items`, a key the pin does write, so neither ever witnessed the name of the
/// key holding the children and neither could contradict the draft. The pin's
/// writer and Ferroan's port contradict it, and the recording of it is the
/// **third** C# leg: the first recorded MISSING because the packet's folder type
/// was refused and no child folder existed for either reader to miss, and the
/// third PASSed `create-folder` on the folder itself once the type was
/// corrected -- a verdict [`Folder::folders`] can only produce out of
/// `categories`. A reader copied from a sibling that reads one key of a shape
/// inherits the half it saw and invents the rest.
///
/// Names come back quoted from some services and unquoted from others, so
/// `trim_matches('"')` runs over every one of them, as it does in `attach.rs`'s
/// `objects_folder` (174-183); `perm_deny.rs` leaves its names quoted and
/// compares them quoted throughout, which is consistent and not what a name
/// chosen by a walk can rely on.
///
/// **A reply with no entry for `folder` is [`Fetch::Unasked`] and never an empty
/// [`Folder`].** That is the whole reason this function exists beside
/// `attach.rs`'s: `items` there returns an empty vector for a folder the reply
/// did not carry, and every caller reads the emptiness as a list of what the
/// folder holds -- right for a trace, wrong for a witness.
///
/// **An entry for the folder is not a readable entry.** Its `items` is read into
/// [`Folder::items`] as an `Option`, and a collection whose key is missing, of
/// another type, or holding a row with no `item_id` reads as `None` and not as an
/// empty list, because [`Shown::Absent`] over an unreadable folder is satisfied by
/// a listing that says nothing about the item. The pin writes the key
/// unconditionally (`FetchInvDescHandler.cs` 216 at Pin10 `7dbaf74dd6`), so those
/// three are replies no pin wrote and each is a way for a listing to carry no
/// evidence while looking like a listing of an empty folder.
pub(super) fn read_fetch(reply: &Llsd, folder: Uuid) -> Fetch {
    let mut asked = None;
    for entry in reply.get("folders").as_array() {
        if entry.get("folder_id").as_uuid() == folder {
            asked = Some(entry);
            break;
        }
    }
    let Some(entry) = asked else {
        return Fetch::Unasked;
    };
    let mut folders = Vec::new();
    for child in entry.get("categories").as_array() {
        let id = child.get("category_id").as_uuid();
        if id.is_nil() {
            continue;
        }
        folders.push((
            id,
            child.get("parent_id").as_uuid(),
            unquoted(child.get("name").as_str()),
        ));
    }
    folders.sort();
    Fetch::Got(Folder {
        folders,
        items: items_of(entry),
    })
}

/// The `(id, name)` rows of a collection's `items` key, sorted, or `None` where
/// the key carries no readable listing.
///
/// `Llsd::get` returns `Undef` for a key that is missing and `as_array` returns an
/// empty slice for a key that is not an array, so the two together cannot tell
/// "nothing in this folder" from "no listing here", and a row whose `item_id` is
/// nil names nothing either. The pin writes the key unconditionally and writes
/// every row's id first (`FetchInvDescHandler.cs` 216-217 and
/// `InventoryItemBase.ToLLSDxml` 436 at Pin10 `7dbaf74dd6`), so all three are
/// replies no pin wrote -- and each is a way for a listing to carry no evidence
/// about its contents while reading as an empty folder.
fn items_of(entry: &Llsd) -> Option<Vec<(Uuid, String)>> {
    let rows = entry.get("items");
    if !rows.is_array() {
        return None;
    }
    let mut items = Vec::new();
    for item in rows.as_array() {
        let id = item.get("item_id").as_uuid();
        if id.is_nil() {
            return None;
        }
        items.push((id, unquoted(item.get("name").as_str())));
    }
    items.sort();
    Some(items)
}

/// A name with the quotes a service put round it taken off.
fn unquoted(name: &str) -> String {
    name.trim_matches('"').to_string()
}

/// Whether `folder` shows what `want` asks for.
///
/// The three item witnesses read [`Folder::items`], and all three refuse an
/// unreadable one: `Absent` is the one that matters, since a negative over a list
/// nothing could be found in is free, but `Named` and `Present` are the same
/// question asked the other way and answer it with "not shown" rather than with
/// "unknown" if they do not.
pub(super) fn shows(folder: &Folder, want: &Shown) -> bool {
    match want {
        Shown::Folder { name, parent, id } => folder
            .folders
            .iter()
            .any(|(found, under, called)| found == id && called == name && under == parent),
        Shown::Named { item, name } => folder.items.as_deref().is_some_and(|items| {
            items
                .iter()
                .any(|(id, called)| id == item && called == name)
        }),
        Shown::Present(item) => folder
            .items
            .as_deref()
            .is_some_and(|items| items.iter().any(|(id, _)| id == item)),
        Shown::Absent(item) => folder
            .items
            .as_deref()
            .is_some_and(|items| !items.iter().any(|(id, _)| id == item)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_protocol::Writer;
    use ferroan_protocol::msgs::{
        ObjectUpdate, UpdateCreateInventoryItem, update_create_inventory_item,
    };

    const AGENT: Agent = Agent {
        agent_id: Uuid::from_u128(1),
        session_id: Uuid::from_u128(2),
        circuit_code: 7,
    };
    const OTHER: Uuid = Uuid::from_u128(3);
    const ITEM: Uuid = Uuid::from_u128(4);
    const ROOT: Uuid = Uuid::from_u128(5);
    const FOLDER: Uuid = Uuid::from_u128(6);
    const TASK: Uuid = Uuid::from_u128(7);
    /// The asset the block's `AssetID` carries. **Q970's landmark step reads it**
    /// and nothing else here does, so it is a constant of the builders and not a
    /// field of any of them: [`create_full`] writes it on every 267 because the pin
    /// writes `Item.AssetID` at `LLClientView.cs` 2884 at Pin10 `7dbaf74dd6` on
    /// every create it sends, and a builder that left it nil would leave one field of
    /// the pin's own reply unfilled for the four steps that never read it.
    const ASSET: Uuid = Uuid::from_u128(8);
    const CALLBACK: u32 = 901;
    const NAME: &str = "Q967 notecard";
    /// The name `rename-item` asks for, as `the_four_witnesses_read_the_folder`
    /// already spells it.
    const RENAMED: &str = "Q967 renamed";

    /// One packet, encoded the way the region encodes one.
    fn packet_of<M: Msg>(id: MsgId, message: &M) -> IncomingPacket {
        let mut writer = Writer::new();
        message.encode_body(&mut writer);
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body: writer.buf,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// A packet carrying this body under `id`.
    fn body_packet(id: MsgId, body: Vec<u8>) -> IncomingPacket {
        IncomingPacket {
            flags: 0,
            sequence: 1,
            id,
            body,
            acks: Vec::new(),
            extra: Vec::new(),
            expanded_len: 0,
        }
    }

    /// What the create steps ask for: a callback, [`FOLDER`] as the folder they
    /// name, and no source, which only the copy step has.
    fn want(callback: u32) -> Create {
        Create {
            callback,
            folder: FOLDER,
            source: None,
        }
    }

    /// The 267 the pin builds for a create: the item it numbers, the folder it says
    /// the item went into, the asset the item points at and the approval the pin
    /// writes on every create, with the callback the request carried.
    ///
    /// All four fields are [`create_full`]'s and not extra ones. A block list
    /// whose `FolderID` stayed nil and whose `SimApproved` stayed false is a reply
    /// no road in the pin can write (`LLClientView.cs` 2877 and 2889 at Pin10
    /// `7dbaf74dd6`), so a helper that planted one would let a predicate that read
    /// neither field pass every test beside the two that vary them on purpose.
    fn create(who: Uuid, item: Uuid, callback: u32) -> IncomingPacket {
        create_full(who, item, callback, FOLDER, true)
    }

    /// The same 267 with the two fields [`create`] fills in taken as arguments
    /// instead, because the pin writes both on **every** create it sends:
    /// `AgentData.SimApproved` at `LLClientView.cs` 2877 at Pin10 `7dbaf74dd6`, and
    /// the block's `FolderID = Item.Folder` at 2889.
    ///
    /// Both are the item's own facts rather than the request's, which is why a
    /// create step has to read them: 2889 carries the folder the item **ended in**,
    /// because `AddInventoryItem` may have moved it before the packet was built
    /// (`Scene.Inventory.cs` 614-672), and 2877 is the one byte that says the store
    /// took the item at all.
    fn create_full(
        who: Uuid,
        item: Uuid,
        callback: u32,
        folder: Uuid,
        approved: bool,
    ) -> IncomingPacket {
        let mut message = UpdateCreateInventoryItem::default();
        message.agent_data.agent_id = who;
        message.agent_data.sim_approved = approved;
        message
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                callback_id: callback,
                folder_id: folder,
                asset_id: ASSET,
                ..Default::default()
            });
        packet_of(UpdateCreateInventoryItem::ID, &message)
    }

    /// A 267 carrying two blocks, the first another question's.
    ///
    /// Both blocks carry [`FOLDER`] and both sit under one approval, so the
    /// callback is the only field telling the two apart: a mutation of the `find`
    /// in [`create_read`] cannot hide behind one block answering a different
    /// question of the other three.
    fn two_blocks(who: Uuid, mine: u32, theirs: u32, item: Uuid) -> IncomingPacket {
        let mut message = UpdateCreateInventoryItem::default();
        message.agent_data.agent_id = who;
        message.agent_data.sim_approved = true;
        message
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: Uuid::from_u128(0xee),
                callback_id: theirs,
                folder_id: FOLDER,
                asset_id: ASSET,
                ..Default::default()
            });
        message
            .inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: item,
                callback_id: mine,
                folder_id: FOLDER,
                asset_id: ASSET,
                ..Default::default()
            });
        packet_of(UpdateCreateInventoryItem::ID, &message)
    }

    /// A 290 for `task`.
    fn reply(task: Uuid) -> IncomingPacket {
        let mut message = ReplyTaskInventory::default();
        message.inventory_data.task_id = task;
        packet_of(ReplyTaskInventory::ID, &message)
    }

    /// One collection of a fetch reply: `(folder, items, children)`.
    ///
    /// **Three fields and not five.** The first draft of this helper carried the
    /// asked folder's own `parent_id` and `name` and wrote both, because
    /// `attach.rs`'s reader and this one both walk a `folders` array and it is
    /// natural to assume an entry describes itself. The pin's reply does not:
    /// `FetchInvDescHandler.cs` 188-230 at Pin10 `7dbaf74dd6` writes exactly
    /// seven keys per collection -- `folder_id` (190), `agent_id` and `owner_id`
    /// (191-192), `descendents` (193), `version` (194), `categories` (197-213)
    /// and `items` (215-226) -- and **no `name` and no `parent_id`**. A fixture
    /// that carries a key the server never writes is a fixture that cannot tell
    /// a reader which reads it apart from one that reads a key the server does
    /// write, and that is the mistake this helper made: it wrote the child
    /// folders under `folders` keyed by `folder_id`, the pin writes them under
    /// `categories` keyed by `category_id` (200-211), and the reader copied from
    /// `attach.rs` inherited the one key `attach.rs` does read and invented the
    /// other.
    type Entry = (
        Uuid,
        &'static [(Uuid, &'static str)],
        &'static [(Uuid, Uuid, &'static str)],
    );

    /// A fetch reply carrying `entries`, in the pin's shape and its key names.
    fn fetch(entries: &[Entry]) -> Llsd {
        let mut folders = Llsd::new_array();
        for (id, items, children) in entries {
            let mut one = Llsd::new_map();
            one.insert("folder_id", *id);
            one.insert("agent_id", AGENT.agent_id);
            one.insert("owner_id", AGENT.agent_id);
            one.insert(
                "descendents",
                Llsd::Integer((items.len() + children.len()) as i32),
            );
            one.insert("version", Llsd::Integer(0));
            let mut item_list = Llsd::new_array();
            for (item, item_name) in items.iter() {
                let mut row = Llsd::new_map();
                row.insert("item_id", *item);
                row.insert("name", Llsd::String(item_name.to_string()));
                item_list.push(row);
            }
            one.insert("items", item_list);
            let mut child_list = Llsd::new_array();
            for (child, child_parent, child_name) in children.iter() {
                let mut row = Llsd::new_map();
                row.insert("category_id", *child);
                row.insert("parent_id", *child_parent);
                row.insert("name", Llsd::String(child_name.to_string()));
                row.insert("type_default", Llsd::Integer(0));
                row.insert("version", Llsd::Integer(0));
                child_list.push(row);
            }
            one.insert("categories", child_list);
            folders.push(one);
        }
        let mut reply = Llsd::new_map();
        reply.insert("folders", folders);
        reply
    }

    /// One collection of a fetch reply, as [`fetch`] writes it, with the `items` key
    /// left out when `items` is `None` and written as whatever it is given when it is
    /// `Some`.
    ///
    /// [`fetch`] cannot build these three, because it writes the key from a list of
    /// rows and every row it writes carries an `item_id`: a missing key, a key that
    /// holds something else and a row with no readable id are all replies no pin
    /// wrote, and each is a way for a listing to carry **no evidence** while looking
    /// like a listing of an empty folder. The pin always writes the key -- an empty
    /// array for a folder with nothing in it (`FetchInvDescHandler.cs` 216-217 at
    /// Pin10 `7dbaf74dd6`) -- and writes every row through
    /// `InventoryItemBase.ToLLSDxml`, whose first line is `AddElem_item_id` (436).
    fn collection(folder: Uuid, items: Option<Llsd>) -> Llsd {
        let mut one = Llsd::new_map();
        one.insert("folder_id", folder);
        one.insert("agent_id", AGENT.agent_id);
        one.insert("owner_id", AGENT.agent_id);
        one.insert("descendents", Llsd::Integer(0));
        one.insert("version", Llsd::Integer(0));
        one.insert("categories", Llsd::new_array());
        if let Some(items) = items {
            one.insert("items", items);
        }
        one
    }

    /// A fetch reply holding [`collection`] and nothing else.
    fn reply_with(collection: Llsd) -> Llsd {
        let mut folders = Llsd::new_array();
        folders.push(collection);
        let mut reply = Llsd::new_map();
        reply.insert("folders", folders);
        reply
    }

    /// The folder step asks for a folder under the root, with an id it chose, a
    /// type the pin's store accepts and a name that survives `FieldToString`.
    ///
    /// Mutating `folder_data.folder_id` to a nil id reddens this: the pin builds
    /// the folder from the packet's own id (`Scene.PacketHandlers.cs` 642), so a
    /// nil id makes a folder no later step can name as its parent and the whole
    /// chain of seven collapses into one unready step. Mutating `parent_id` to
    /// nil reddens it for the other reason: the folder would be a second root,
    /// and the root's own fetch would not show it under the root it was asked
    /// for.
    ///
    /// The type is asserted as **`-1` and not as the constant**, because the
    /// constant is the thing under test here. [`FOLDER_TYPE_NONE`] started at
    /// `0` under a doc claiming no server read it; `XInventoryService.AddFolder`
    /// reads it and refused the folder outright, so the first C# leg recorded
    /// `create-folder` MISSING and printed `System folder of type 0 already
    /// exists when tried to add first hour 967 folder`. An assertion written
    /// `== FOLDER_TYPE_NONE` passes whatever the constant is set to, which is
    /// the shape a mutation of this field walks straight through.
    #[test]
    fn the_folder_step_asks_for_a_folder_under_the_root() {
        let message = create_folder(AGENT, ROOT, FOLDER, "Q967 folder");
        assert_eq!(message.agent_data.agent_id, AGENT.agent_id);
        assert_eq!(message.agent_data.session_id, AGENT.session_id);
        assert_eq!(message.folder_data.folder_id, FOLDER);
        assert_eq!(message.folder_data.parent_id, ROOT);
        assert_eq!(message.folder_data.name, b"Q967 folder\0");
        assert_eq!(
            message.folder_data.type_, -1,
            "the packet must carry FolderType.None, the one type AddFolder \
             skips its system-folder check for"
        );
    }

    /// The create steps ask for the type the pin switches on and the callback
    /// the predicate matches, and nothing else of the block.
    ///
    /// Mutating the script's `asset` to `ASSET_NOTECARD` reddens this, and with
    /// it the step: `InventoryAccessModule.CreateNewInventoryItem`'s switch at
    /// 224-287 picks its branch off that byte alone, so a script sent as a
    /// notecard is stored as a notecard and the row would be teaching a create
    /// the brief does not name. Mutating `callback_id` reddens it because
    /// [`create_read`] then refuses the answer the region sends.
    #[test]
    fn the_create_steps_ask_for_their_types_and_their_callback() {
        let note = create_item(AGENT, FOLDER, CALLBACK, NAME, ASSET_NOTECARD, INV_NOTECARD);
        assert_eq!(note.inventory_block.type_, 7);
        assert_eq!(note.inventory_block.inv_type, 7);
        assert_eq!(note.inventory_block.callback_id, CALLBACK);
        assert_eq!(note.inventory_block.folder_id, FOLDER);
        assert_eq!(note.inventory_block.name, b"Q967 notecard\0");
        assert_eq!(note.inventory_block.next_owner_mask, 0x8e000);
        assert!(note.inventory_block.description.is_empty());

        let script = create_item(
            AGENT,
            FOLDER,
            CALLBACK,
            "Q967 script",
            ASSET_SCRIPT,
            INV_SCRIPT,
        );
        assert_eq!(script.inventory_block.type_, 10);
        assert_eq!(script.inventory_block.inv_type, 10);
        assert!(
            script.inventory_block.transaction_id.is_nil(),
            "a non-zero transaction id hands the create to AgentTransactionsModule \
             (InventoryAccessModule.cs 185-197) and never reaches the switch at 224-287"
        );
    }

    /// The copy step names the walker as the old agent, which is the branch
    /// `Scene.CopyInventoryItem` takes at 1620 and the one whose call at
    /// 1625-1629 answers with the callback.
    #[test]
    fn the_copy_step_copies_the_walker_s_own_item() {
        let message = copy_item(AGENT, CALLBACK, ITEM, FOLDER, "Q967 copy");
        assert_eq!(message.inventory_data.len(), 1);
        assert_eq!(message.inventory_data[0].callback_id, CALLBACK);
        assert_eq!(message.inventory_data[0].old_agent_id, AGENT.agent_id);
        assert_eq!(message.inventory_data[0].old_item_id, ITEM);
        assert_eq!(message.inventory_data[0].new_folder_id, FOLDER);
        assert_eq!(message.inventory_data[0].new_name, b"Q967 copy\0");
    }

    /// The rename echoes the item's own type back, and the move keeps the
    /// item's own name.
    ///
    /// Mutating the rename's `type_` to zero reddens this: a block that left the
    /// type at zero asks the region to rewrite the item as something it is not,
    /// and the fetch would then show a second change this step never made -- the
    /// witness would be witnessing the wrong write. Mutating the move's
    /// `new_name` to empty reddens it for the reason [`move_item`] gives.
    #[test]
    fn the_rename_echoes_the_type_and_the_move_keeps_the_name() {
        let rename = rename_item(
            AGENT,
            ITEM,
            FOLDER,
            "Q967 renamed",
            ASSET_NOTECARD,
            INV_NOTECARD,
        );
        assert_eq!(rename.agent_data.transaction_id, Uuid::nil());
        assert_eq!(rename.inventory_data.len(), 1);
        assert_eq!(rename.inventory_data[0].item_id, ITEM);
        assert_eq!(rename.inventory_data[0].folder_id, FOLDER);
        assert_eq!(rename.inventory_data[0].type_, 7);
        assert_eq!(rename.inventory_data[0].inv_type, 7);
        assert_eq!(rename.inventory_data[0].name, b"Q967 renamed\0");

        let moved = move_item(AGENT, ITEM, ROOT, NAME);
        assert!(!moved.agent_data.stamp);
        assert_eq!(moved.inventory_data.len(), 1);
        assert_eq!(moved.inventory_data[0].item_id, ITEM);
        assert_eq!(moved.inventory_data[0].folder_id, ROOT);
        assert_eq!(moved.inventory_data[0].new_name, b"Q967 notecard\0");
    }

    /// The delete step carries the one id and no other field.
    #[test]
    fn the_delete_step_carries_the_item_id() {
        let message = remove_item(AGENT, ITEM);
        assert_eq!(message.agent_data.agent_id, AGENT.agent_id);
        assert_eq!(message.inventory_data.len(), 1);
        assert_eq!(message.inventory_data[0].item_id, ITEM);
    }

    /// The task step asks by the prim's **local** id, and the pair is the whole
    /// packet: `HandleRequestTaskInventory` (`LLClientView.cs` 10592-10596 at Pin10
    /// `7dbaf74dd6`) reads `AgentData.AgentID`, `SessionID` and
    /// `InventoryData.LocalID` and nothing else on it.
    ///
    /// The local id is asserted rather than assumed because it is the one field in
    /// this family where the request and the answer do not agree: the reply comes
    /// back by the prim's full id, `SendTaskInventory` being called with
    /// `m_part.UUID` at every road through
    /// `SceneObjectPartInventory.RequestInventoryFile` (1532, 1539, 1575, 1674). A
    /// builder that sent the full id would ask about a prim the region has never
    /// heard of, be answered with nothing, and the walk would report a MISSING
    /// against the server for its own mistake.
    ///
    /// The wire form is not asserted here. The body's layout belongs to the message
    /// template and to `crates/ferroan-protocol`'s own tests of it; what this builder
    /// can get wrong is which field the template's `LocalID` is filled from.
    #[test]
    fn the_task_step_asks_by_the_local_id_and_nothing_else() {
        let message = task_inventory(AGENT, 41);
        assert_eq!(message.agent_data.agent_id, AGENT.agent_id);
        assert_eq!(message.agent_data.session_id, AGENT.session_id);
        assert_eq!(
            message.inventory_data.local_id, 41,
            "the request names a prim by its local id and not by its full id"
        );
    }

    /// A create for the walker that carries this step's callback and numbers an
    /// item is the answer, and it carries the id the chain runs on.
    #[test]
    fn a_create_with_this_callback_answers() {
        assert_eq!(
            create_read(
                &create(AGENT.agent_id, ITEM, CALLBACK),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Answer(Created {
                item: ITEM,
                asset: ASSET,
            })
        );
    }

    /// A block carrying another question's number is traffic, and the block
    /// after it that carries this one's is still the answer.
    ///
    /// Mutating the `find` in [`create_read`] to `first()` reddens this: a
    /// two-block reply whose first block is the take's zero callback would then
    /// be read as a create that numbered `0xee` under this step's name, and the
    /// chain would carry an item no create made.
    #[test]
    fn a_block_for_another_question_is_traffic_not_an_answer() {
        assert_eq!(
            create_read(
                &create(AGENT.agent_id, ITEM, 0),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Other
        );
        assert_eq!(
            create_read(
                &two_blocks(AGENT.agent_id, CALLBACK, 0, ITEM),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Answer(Created {
                item: ITEM,
                asset: ASSET,
            })
        );
    }

    /// **Q970's addition, and the only test in this module that reads the asset.**
    /// A 267 whose block numbers an asset carries it over into [`Created`], and a
    /// block whose asset is nil carries the nil.
    ///
    /// The three steps that were already reading this answer take `item` alone and
    /// stay green either way, which is why the field needed a witness of its own:
    /// dropping `asset: block.asset_id` from [`create_read`]'s answer would leave
    /// every other test in this module passing and would leave Q970's landmark step
    /// asking the asset service for [`Uuid::nil`], getting `Could not find the
    /// landmark asset data` back at `LLClientView.cs` 10730 and recording a FAIL
    /// that reads like a door the server never opened.
    ///
    /// The nil half is asserted too, and it is the half that says where the refusal
    /// lives. A block that numbers no asset is still the answer -- the four creates
    /// have no asset to compare it against, and a nil refusal inside [`create_read`]
    /// would turn one such reply into a FAIL for all of them -- so the nil is carried
    /// out and Q970's landmark step, the only step that asked for an asset, is the
    /// one that refuses it.
    #[test]
    fn a_create_answer_carries_the_asset_it_stored() {
        assert_eq!(
            create_read(
                &create(AGENT.agent_id, ITEM, CALLBACK),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Answer(Created {
                item: ITEM,
                asset: ASSET,
            })
        );
        let mut bare = UpdateCreateInventoryItem::default();
        bare.agent_data.agent_id = AGENT.agent_id;
        bare.agent_data.sim_approved = true;
        bare.inventory_data
            .push(update_create_inventory_item::InventoryData {
                item_id: ITEM,
                callback_id: CALLBACK,
                folder_id: FOLDER,
                ..Default::default()
            });
        assert_eq!(
            create_read(
                &packet_of(UpdateCreateInventoryItem::ID, &bare),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Answer(Created {
                item: ITEM,
                asset: Uuid::nil(),
            }),
            "a block that numbers no asset is carried as the nil it is and not \
             refused here: the landmark step is the one that asked for an asset"
        );
    }

    /// The message number is not the whole question: a body of none decodes to
    /// zero-valued fields rather than failing, and must not answer.
    #[test]
    fn an_empty_body_is_not_an_answer() {
        assert_eq!(
            create_read(
                &body_packet(UpdateCreateInventoryItem::ID, Vec::new()),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Other
        );
    }

    /// A create addressed to another agent is the region answering the walker's
    /// create with somebody else's item.
    #[test]
    fn a_create_for_another_agent_is_wrong() {
        assert!(matches!(
            create_read(
                &create(OTHER, ITEM, CALLBACK),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Wrong(_)
        ));
    }

    /// A create for the walker that numbers nothing under this callback cannot
    /// answer either, and the note says which callback it was for.
    #[test]
    fn a_create_that_numbers_no_item_is_wrong() {
        let packet = create(AGENT.agent_id, Uuid::nil(), CALLBACK);
        match create_read(&packet, AGENT.agent_id, &want(CALLBACK)) {
            CreateRead::Wrong(note) => {
                assert!(
                    note.contains(&CALLBACK.to_string()),
                    "the note carries the callback: {note}"
                );
            }
            other => panic!("expected a wrong answer, got {other:?}"),
        }
    }

    /// Another message is traffic, however the create step is being read.
    #[test]
    fn another_message_is_other() {
        let update = ObjectUpdate::default();
        assert_eq!(
            create_read(
                &packet_of(ObjectUpdate::ID, &update),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Other
        );
    }

    /// A create the region did not **approve** is not an item the store holds.
    ///
    /// `SendInventoryItemCreateUpdate` writes `AgentData.SimApproved = true` on
    /// every create it sends, whatever road reached it -- `LLClientView.cs` 2877 at
    /// Pin10 `7dbaf74dd6`, which is the one sender all four of them go through
    /// (`Scene.Inventory.cs` 1777 for a create and a copy, `InventoryAccessModule.cs`
    /// 635 and 640 for a take). So the flag is not a fact about the request but
    /// about the store: a 267 with it false was written by something that is not the
    /// pin's sender, and the three steps of this family run a whole chain on the id
    /// it carries -- the notecard is renamed, the script is copied, the copy is
    /// moved and deleted.
    ///
    /// The reproduction of the review's second finding, run against the code before
    /// the flag went in: this packet answered `CreateRead::Answer` -- `Created`
    /// carried the item alone until Q970 gave it an asset -- because the predicate
    /// read the message number, the agent id, the callback and the item id and
    /// nothing else.
    #[test]
    fn a_create_the_region_did_not_approve_is_wrong() {
        assert!(matches!(
            create_read(
                &create_full(AGENT.agent_id, ITEM, CALLBACK, FOLDER, false),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Wrong(_)
        ));
        // And the same packet approved is the answer, so the refusal above is the
        // flag and not the folder or the extra field.
        assert_eq!(
            create_read(
                &create_full(AGENT.agent_id, ITEM, CALLBACK, FOLDER, true),
                AGENT.agent_id,
                &want(CALLBACK)
            ),
            CreateRead::Answer(Created {
                item: ITEM,
                asset: ASSET,
            })
        );
    }

    /// The answer list and the predicate are one fact.
    #[test]
    fn the_create_answer_list_names_what_the_predicate_reads() {
        assert_eq!(CREATE_ANSWERS, [UpdateCreateInventoryItem::ID]);
        assert!(CREATE_ANSWERS.contains(&create(AGENT.agent_id, ITEM, CALLBACK).id));
    }

    /// A reply for the prim asked for is the answer, and an empty object is not
    /// a reason to refuse one.
    ///
    /// `serial` and `filename` stay at their defaults here and the packet still
    /// answers, which is the case `SceneObjectPartInventory.RequestInventoryFile`
    /// sends for an object with nothing in it (1532, 1539 and the else of 1674):
    /// a step that required a file name would record MISSING for an empty object
    /// and blame a region that was obeying the pin.
    #[test]
    fn a_reply_for_the_asked_task_answers_an_empty_object_too() {
        assert_eq!(task_read(&reply(TASK), TASK), TaskRead::Answer);
    }

    /// A reply for another task is the region answering this question with
    /// somebody else's contents.
    #[test]
    fn a_reply_for_another_task_is_wrong() {
        assert!(matches!(task_read(&reply(ITEM), TASK), TaskRead::Wrong(_)));
    }

    /// A reply that names no task cannot be matched to one.
    #[test]
    fn a_reply_that_names_no_task_is_wrong() {
        assert!(matches!(
            task_read(&reply(Uuid::nil()), TASK),
            TaskRead::Wrong(_)
        ));
    }

    /// A reply that would not decode is not a match, however its bytes read.
    #[test]
    fn a_reply_that_would_not_decode_is_wrong() {
        assert!(matches!(
            task_read(&body_packet(ReplyTaskInventory::ID, vec![0]), TASK),
            TaskRead::Wrong(_)
        ));
    }

    /// Another message is traffic, however the contents step is being read.
    #[test]
    fn a_task_read_ignores_another_message() {
        let update = ObjectUpdate::default();
        assert_eq!(
            task_read(&packet_of(ObjectUpdate::ID, &update), TASK),
            TaskRead::Other
        );
    }

    /// The answer list and the predicate are one fact.
    #[test]
    fn the_task_answer_list_names_what_the_predicate_reads() {
        assert_eq!(TASK_ANSWERS, [ReplyTaskInventory::ID]);
        assert!(TASK_ANSWERS.contains(&reply(TASK).id));
    }

    /// A fetch that returned the folder asked for is evidence, and a fetch that
    /// did not is none -- in either direction.
    ///
    /// Mutating the `asked` test in [`read_fetch`] to always succeed reddens the
    /// second assertion, and with it every `Absent` witness in the family: a
    /// reply that never carried the folder would then read as "the item is not
    /// in it" and pass a delete the region never performed.
    #[test]
    fn a_fetch_without_the_folder_is_no_evidence() {
        let here = fetch(&[(FOLDER, &[(ITEM, "Q967 renamed")], &[])]);
        assert_eq!(
            read_fetch(&here, FOLDER),
            Fetch::Got(Folder {
                // Empty, and that is the pin's shape and not a loss: the
                // collection the walk asked for carries no `name` and no
                // `parent_id`, so there is no row for it to become.
                folders: vec![],
                items: Some(vec![(ITEM, "Q967 renamed".to_string())]),
            })
        );
        assert_eq!(read_fetch(&here, OTHER), Fetch::Unasked);
    }

    /// An empty reply is no evidence either, and not an empty folder.
    ///
    /// Mutating [`read_fetch`] to build an empty [`Folder`] when it finds nothing
    /// reddens this, and it is the same mutation as above seen from the other
    /// side: `Shown::Absent` over an empty folder is true, so a delete that
    /// reached no folder at all would PASS.
    #[test]
    fn an_empty_reply_is_no_evidence() {
        assert_eq!(read_fetch(&fetch(&[]), ROOT), Fetch::Unasked);
        assert_eq!(read_fetch(&Llsd::new_map(), ROOT), Fetch::Unasked);
    }

    /// A child folder is found beneath the folder asked for, which is what
    /// `create-folder`'s witness is: the new folder under the root.
    ///
    /// Mutating [`read_fetch`] to stop at the asked entry without walking into
    /// its children reddens this, and with it the one step whose subject is a
    /// folder rather than an item.
    #[test]
    fn a_child_folder_is_read_from_under_the_root() {
        let reply = fetch(&[(ROOT, &[], &[(FOLDER, ROOT, "Q967 folder")])]);
        let Fetch::Got(folder) = read_fetch(&reply, ROOT) else {
            panic!("the root was asked for and returned");
        };
        assert!(shows(
            &folder,
            &Shown::Folder {
                name: "Q967 folder",
                parent: ROOT,
                id: FOLDER,
            }
        ));
        assert!(
            !shows(
                &folder,
                &Shown::Folder {
                    name: "Q967 folder",
                    parent: OTHER,
                    id: FOLDER,
                }
            ),
            "a folder under another parent is not the one asked for"
        );
    }

    /// A child folder under the name and the parent the walk asked for and under
    /// an id it did not is **not** the folder `create-folder` made.
    ///
    /// This is the vacuity the first-pass review found in the witness, and it was
    /// run on the code before the fix: with the id left out of [`Shown::Folder`],
    /// the second assertion below read true and the row `create-folder` owed
    /// passed on a region that had drawn its own folder id. Three facts of a
    /// reply's child row are in play -- `category_id`, `parent_id` and `name`
    /// (`FetchInvDescHandler.cs` 205-207 at Pin10 `7dbaf74dd6`) -- and a fetch is
    /// answered for a folder the store does not hold (`XInventoryService.cs` 475),
    /// so the name and the parent alone are a sentence two different folders can
    /// satisfy. The id is the one the walk put in `CreateInventoryFolder` and the
    /// one the pin stores (`Scene.PacketHandlers.cs` 642), so it is the only one
    /// of the three a region that obeyed the packet and one that ignored it cannot
    /// both show.
    ///
    /// Mutating [`shows`] back to the name-and-parent test reddens this, and with
    /// it the only step in the family whose subject is a folder rather than an
    /// item.
    #[test]
    fn a_folder_under_another_id_is_not_the_folder_the_walk_made() {
        let reply = fetch(&[(ROOT, &[], &[(OTHER, ROOT, "Q967 folder")])]);
        let Fetch::Got(folder) = read_fetch(&reply, ROOT) else {
            panic!("the root was asked for and returned");
        };
        assert_eq!(
            folder.folders,
            vec![(OTHER, ROOT, "Q967 folder".to_string())],
            "the reply's child is under the region's own id, and the reader dropped it"
        );
        assert!(
            !shows(
                &folder,
                &Shown::Folder {
                    name: "Q967 folder",
                    parent: ROOT,
                    id: FOLDER,
                }
            ),
            "a folder the store holds under another id passed as the one the walk made"
        );
        // And the same row under the id the walk chose is the folder it made, so
        // the refusal above is about the id and not about the name or the parent.
        let chosen = fetch(&[(ROOT, &[], &[(FOLDER, ROOT, "Q967 folder")])]);
        let Fetch::Got(chosen) = read_fetch(&chosen, ROOT) else {
            panic!("the root was asked for and returned");
        };
        assert!(shows(
            &chosen,
            &Shown::Folder {
                name: "Q967 folder",
                parent: ROOT,
                id: FOLDER,
            }
        ));
    }

    /// The children are read from `categories`, and a `folders` key on the
    /// collection is not children.
    ///
    /// Two replies carrying the same one child folder: one written the way the
    /// pin writes it and one the way the first draft of [`read_fetch`] read it.
    /// The second must show no folder at all. That assertion is the record of
    /// how the bug stayed hidden: the draft's own fixture wrote the children
    /// under `folders` too, so the reader and the fixture agreed on a shape no
    /// server sends and every test in the module passed. The first C# leg did
    /// **not** break that agreement -- its `create-folder` was MISSING because
    /// the packet's folder type was refused and no child folder existed to be
    /// read either way -- and the third did: with the type corrected that leg
    /// PASSed `create-folder` on the folder, which [`Folder::folders`] cannot
    /// produce out of anything but `categories`. Mutating [`read_fetch`] back to
    /// `folders` and `folder_id` reddens the first assertion here and the C#
    /// leg's `create-folder` row together.
    #[test]
    fn the_children_are_read_from_categories_and_not_from_a_folders_key() {
        let Fetch::Got(shown) = read_fetch(
            &fetch(&[(ROOT, &[], &[(FOLDER, ROOT, "Q967 folder")])]),
            ROOT,
        ) else {
            panic!("the pin's shape was not read");
        };
        assert_eq!(
            shown.folders,
            vec![(FOLDER, ROOT, "Q967 folder".to_string())],
            "the child folder the pin puts under `categories` was not read"
        );

        let mut one = Llsd::new_map();
        one.insert("folder_id", ROOT);
        let mut row = Llsd::new_map();
        row.insert("folder_id", FOLDER);
        row.insert("parent_id", ROOT);
        row.insert("name", Llsd::String("Q967 folder".to_string()));
        let mut wrong = Llsd::new_array();
        wrong.push(row);
        one.insert("folders", wrong);
        one.insert("items", Llsd::new_array());
        let mut collections = Llsd::new_array();
        collections.push(one);
        let mut draft = Llsd::new_map();
        draft.insert("folders", collections);

        let Fetch::Got(drafted) = read_fetch(&draft, ROOT) else {
            panic!("a collection with no categories was not read as a collection");
        };
        assert!(
            drafted.folders.is_empty(),
            "a collection carrying its children under `folders` read as though \
             the pin had put them there, which is the shape no server writes"
        );
    }

    /// A name a service quoted comes back unquoted, and each of the four
    /// witnesses reads the list it is for.
    #[test]
    fn the_four_witnesses_read_the_folder() {
        let reply = fetch(&[(FOLDER, &[(ITEM, "\"Q967 renamed\"")], &[])]);
        let Fetch::Got(folder) = read_fetch(&reply, FOLDER) else {
            panic!("the folder was asked for and returned");
        };
        assert_eq!(folder.items, Some(vec![(ITEM, "Q967 renamed".to_string())]));
        assert!(shows(
            &folder,
            &Shown::Named {
                item: ITEM,
                name: "Q967 renamed"
            }
        ));
        assert!(!shows(
            &folder,
            &Shown::Named {
                item: ITEM,
                name: "Q967 notecard"
            }
        ));
        assert!(shows(&folder, &Shown::Present(ITEM)));
        assert!(!shows(&folder, &Shown::Present(OTHER)));
        assert!(shows(&folder, &Shown::Absent(OTHER)));
        assert!(!shows(&folder, &Shown::Absent(ITEM)));
    }

    /// A sibling carrying the requested name is not the notecard renamed.
    ///
    /// The reply holds the notecard under its **original** name and the script -- the
    /// item the walk did not rename -- under the name it asked for. `rename-item`
    /// names the notecard in `UpdateInventoryItem` (`first_hour.rs`, the arm's own
    /// request) but its witness looked only for a name, so a listing with the
    /// notecard still called `Q967 notecard` and the sibling called `Q967 renamed`
    /// satisfied it and the row PASSed on a region that had renamed the wrong item,
    /// or none.
    ///
    /// The reproduction of the review's third finding, run against the code before
    /// the id went into [`Shown::Named`]: the first assertion below read `true`.
    #[test]
    fn a_sibling_under_the_renamed_name_is_not_the_notecard_renamed() {
        let reply = fetch(&[(FOLDER, &[(ITEM, NAME), (OTHER, RENAMED)], &[])]);
        let Fetch::Got(folder) = read_fetch(&reply, FOLDER) else {
            panic!("the folder was asked for and returned");
        };
        assert!(
            !shows(
                &folder,
                &Shown::Named {
                    item: ITEM,
                    name: RENAMED
                }
            ),
            "a listing with the notecard under its original name and the sibling \
             under the requested one passed as the notecard renamed"
        );
        // The notecard's own row does carry its original name, which is what makes
        // the refusal above about the pairing and not about either field alone.
        assert!(shows(
            &folder,
            &Shown::Named {
                item: ITEM,
                name: NAME
            }
        ));
    }

    /// A collection with no readable `items` array shows nothing, and in particular
    /// proves no deletion.
    ///
    /// [`read_fetch`] read the key through `as_array`, which returns an empty slice
    /// for a key that is missing **or** of another type, so all three replies below
    /// -- no key at all, an integer where an array belongs, and an array of one row
    /// with no `item_id` -- read as a folder holding nothing. [`Shown::Absent`] is a
    /// negative, so a folder that reads as empty satisfies it: `delete-item`
    /// recorded a PASS on a listing that said nothing about the item.
    ///
    /// The pin never writes any of the three. It writes `items` unconditionally, an
    /// empty array for an empty folder (`FetchInvDescHandler.cs` 216-217 at Pin10
    /// `7dbaf74dd6`), and every row through `InventoryItemBase.ToLLSDxml`, whose
    /// first line is `AddElem_item_id` (436). An empty array is therefore evidence
    /// and stays readable; what is refused is the absence of the array itself.
    ///
    /// The reproduction of the review's fourth finding, run against the code before
    /// the readability went in: all three assertions below read `true`.
    #[test]
    fn an_unreadable_items_array_proves_no_deletion() {
        let mut row = Llsd::new_map();
        row.insert("name", Llsd::String(RENAMED.to_string()));
        let mut blind = Llsd::new_array();
        blind.push(row);
        for (what, items) in [
            ("no items key", None),
            ("an integer where the array belongs", Some(Llsd::Integer(0))),
            ("one row with no item id", Some(blind)),
        ] {
            let reply = reply_with(collection(ROOT, items));
            let Fetch::Got(folder) = read_fetch(&reply, ROOT) else {
                panic!("the root was asked for and returned for {what}");
            };
            assert!(
                !shows(&folder, &Shown::Absent(ITEM)),
                "a collection with {what} read as a folder holding nothing, and the \
                 delete's absence witness was satisfied by it"
            );
            // The same three, asked the other way: an item is not shown by a listing
            // that cannot be read either, which is the `move-item` step's witness.
            assert!(
                !shows(&folder, &Shown::Present(ITEM)),
                "a collection with {what} showed the item it cannot name"
            );
        }
        // And the pin's own shape -- the key present and empty -- is still evidence
        // of an empty folder, which is what a region that deleted the item leaves.
        let empty = reply_with(collection(ROOT, Some(Llsd::new_array())));
        let Fetch::Got(folder) = read_fetch(&empty, ROOT) else {
            panic!("the root was asked for and returned");
        };
        assert!(shows(&folder, &Shown::Absent(ITEM)));
    }

    /// Each of the four names itself differently, so a recording note says which
    /// witness ran and not only that one did.
    #[test]
    fn the_four_witnesses_describe_themselves_differently() {
        let notes = [
            describe(&Shown::Folder {
                name: "Q967 folder",
                parent: ROOT,
                id: FOLDER,
            }),
            describe(&Shown::Named {
                item: ITEM,
                name: "Q967 renamed",
            }),
            describe(&Shown::Present(ITEM)),
            describe(&Shown::Absent(ITEM)),
        ];
        let mut sorted = notes.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), notes.len(), "two witnesses share a note");
    }

    /// The four fetch steps are the four, and the four the circuit answers are
    /// the others of the eight this family touches.
    #[test]
    fn the_two_lists_split_the_family() {
        for id in ["create-folder", "rename-item", "move-item", "delete-item"] {
            assert!(fetched(id), "{id} owes a fetch");
            assert!(!knocked(id), "{id} is not answered on the circuit");
        }
        for id in [
            "create-notecard",
            "create-script",
            "copy-item",
            "open-object-contents",
        ] {
            assert!(knocked(id), "{id} is answered on the circuit");
            assert!(!fetched(id), "{id} owes no fetch");
        }
        for id in ["take-object", "rez-object", "select-land", "build-object"] {
            assert!(!fetched(id) && !knocked(id), "{id} is not this family's");
        }
    }
}
