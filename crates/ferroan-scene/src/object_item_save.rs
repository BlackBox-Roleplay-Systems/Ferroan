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
// Copyright (c) 2006-2016, openmetaverse.co
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (CapsUpdateItemAsset 743-860, its object branch and the defaultless
//      InventoryType switch, and CapsUpdateTaskInventoryScriptAsset 885-960,
//      whose steps the frame half in frame/scene_object_item_save.rs follows)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (RemoveScriptInstance 782-800, the stop a task-inventory script save runs,
//      and CreateScriptInstanceEr 687-723, the start whose errors are the
//      answer's)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/UpdateItemAsset.cs
//     (UpdateInventoryItemAsset 51-139, ItemAssetType 145-155,
//      UpdateScriptTaskInventory 230-324, TaskScriptUpdated 332-340 and
//      349-373, ItemUpdater 387-466 and TaskInventoryScriptUpdater 472-603)
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//     (RegisterInventoryServiceHandlers 240-300 and the delegate wirings at
//      106-159)
//   Source/OpenSim.Capabilities/LLSDTaskScriptUploadComplete.cs (33-51, the
//      four fields the script arm answers)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanEditObjectInventory 1390-1403, CanEditScript 1421-1433 and
//      CanEditNotecard's prim-inventory branch 1472-1516)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT
//! The words the two object-side item saves carry between the region's save
//! capability and the frame thread (Q896, P5.104a).
//!
//! A save of an item inside an object is the one save Ferroan's region cannot
//! finish alone. An agent's own inventory lives behind an inventory service the
//! region reads and writes through a client, so Q857's `save_offer` and
//! `save_complete` gate, store and repoint without ever reaching the scene. A
//! prim's inventory does not: it is stored rows on the frame thread, behind the
//! permission gates the frame thread owns, and the pin reaches it from the same
//! two capabilities through `Scene.CapsUpdateItemAsset`'s object branch
//! (`Scene.Inventory.cs` 743-860) and `Scene.CapsUpdateTaskInventoryScriptAsset`
//! (885-965) at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
//!
//! So this module is the seam: what the region sends the frame to ask, and what
//! comes back. It carries no decision of its own. Every refusal named here is a
//! refusal the pin's two handlers write, in the order they test it, and the
//! region — not the frame — turns one into the LLSD text and the alert the
//! viewer is sent, because those texts are the capability's and live beside the
//! rest of the save's in `crates/ferroan-region/src/fetch_caps.rs`.
//!
//! ## The two arms and what each stores
//!
//! [`ObjectItemSave::Notecard`] is `UpdateNotecardTaskInventory`
//! (`BunchOfCaps.cs` 254, `// a object inv`), which registers
//! `UpdateNotecardItemAsset` and so reaches `UpdateInventoryItemAsset` with
//! `AssetType.Notecard` (`UpdateItemAsset.cs` 21-25 and 51-139). Its uploader is
//! `ItemUpdater` (387-466) and its answer is `LLSDAssetUploadComplete` — the
//! seven-field shape Q857's agent arm already answers, so nothing new is
//! serialised for it.
//!
//! [`ObjectItemSave::Script`] is `UpdateScriptTask` and its legacy twin
//! `UpdateScriptTaskInventory` (`BunchOfCaps.cs` 277-282), which share one
//! handler object and reach `UpdateScriptTaskInventory` (230-324). Its uploader
//! is `TaskInventoryScriptUpdater` (472-603) and its answer is
//! `LLSDTaskScriptUploadComplete` (`LLSDTaskScriptUploadComplete.cs` 33-51):
//! `new_asset`, `compiled`, `state`, `errors`. Four fields, no inventory item
//! and no permission masks, and `errors` carries the new source's compile
//! diagnostics — which is why this arm's start is awaited and not posted.
//!
//! The gesture, settings, material and animation-set pairs stay open. The
//! animation-set task twin is commented out at the pin, so it registers nothing
//! and there is nothing to grant; the other three differ in the type numbers
//! their viewer and region enums give them, which
//! [docs/found/Q857.md](../../../docs/found/Q857.md) records.

use uuid::Uuid;

/// Which of the two capabilities' handlers asked (Q896).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectItemSave {
    /// `UpdateNotecardTaskInventory`, through `UpdateInventoryItemAsset` with
    /// `AssetType.Notecard`. The item's own type decides the stored asset's.
    Notecard,
    /// `UpdateScriptTask` and `UpdateScriptTaskInventory`, through
    /// `UpdateScriptTaskInventory`. The stored asset is
    /// `AssetType.LSLText` whatever the item's own type is, because the pin's
    /// `CreateAsset(item.Name, item.Description, (sbyte)AssetType.LSLText, data,
    /// remoteClient.AgentId)` (`Scene.Inventory.cs` 919) names the type rather
    /// than reading it off the row.
    Script,
}

/// Which of the pin's three moments the frame is asked about (Q896).
///
/// The three are not two, and the difference between the first two is the whole
/// of [`ObjectItemPhase::Save`]'s existence: the pin's offer handler and its
/// scene call gate the same save through **different** tests in a different
/// order, and the region has to run each one where the pin runs it. Collapsing
/// them into one gate lets a save the pin refuses at `CanEditNotecard` through,
/// and lets one the pin admits past a defaultless switch fail a type check the
/// switch does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectItemPhase {
    /// The offer's handler, `UpdateInventoryItemAsset`
    /// (`UpdateItemAsset.cs` 51-139): the part (84-92),
    /// `CanEditObjectInventory` (94-101) and the item's own type (106-114
    /// against `ItemAssetType` 145-155). It writes nothing and mints nothing;
    /// the region mints the path and the asset id from its answer.
    Offer,
    /// The scene call's gates, `Scene.CapsUpdateItemAsset`'s object branch
    /// (`Scene.Inventory.cs` 760-790): the part (760-765), the item (767-772),
    /// `CanEditObjectInventory` (774-775) and the arm's own gate inside the
    /// defaultless switch — `CanEditNotecard` for a notecard (782-786). The
    /// script arm's scene call is a different order, `CanEditScript` first
    /// (890-894) and then the part and the item (897-913), and never asks
    /// `CanEditObjectInventory`. No type check belongs here, because the pin's
    /// switch (777-850) has no default and a row of another type falls through
    /// it to the write at 852. It writes nothing: the region stores the asset
    /// between this and [`Self::Commit`], which is the pin's own order at
    /// 852-856 and the reason the two are separate moments.
    Save,
    /// The scene call's write — 852-856 for a notecard, 915-949 for a script —
    /// which the region reaches only once it has stored the asset. It runs the
    /// [`Self::Save`] gates again, because the two POSTs are separate requests
    /// thirty seconds apart at most and the row can have moved between them.
    Commit(ObjectItemCommit),
}

/// Why the frame turned an object-side save down (Q896). One variant per
/// refusal the pin's two handlers write, listed in the order the handler tests
/// them and not alphabetically: the region's LLSD text follows this order, and
/// a reordering here would reorder the refusals a viewer is offered.
///
/// The region turns each into the pin's own text, including the pin's truncated
/// `No permissions to edit objec` (`UpdateItemAsset.cs` 97 and 282), which is a
/// typo of the pin's and not of this port's —
/// [docs/found/Q857.md](../../../docs/found/Q857.md) bullet (f) records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectItemRefusal {
    /// `GetSceneObjectPart(objectID)` answered null: `UpdateItemAsset.cs` 84-92
    /// and 269-277, and `Scene.Inventory.cs` 760-765 and 897-899.
    NoPart,
    /// `Permissions.CanEditObjectInventory(objectID, AgentID)` answered false:
    /// `UpdateItemAsset.cs` 94-101 and 279-286, behind
    /// `PermissionsModule.cs` 1390-1403.
    NoInventory,
    /// The object's inventory carries no such item: `ItemAssetType`'s
    /// `sbyte.MinValue` (`UpdateItemAsset.cs` 145-155) and the item's null read
    /// at `Scene.Inventory.cs` 767 and 904.
    NoItem,
    /// The item is there and is not the type this capability saves.
    /// `UpdateItemAsset.cs` 106-114, which compares the cap's own `atype`
    /// against `ItemAssetType` (145-155) — and on the object arm that reads
    /// `taskItem.Type`, the row's **asset** type (153-154), and not its
    /// `InvType`, which is the number the scene's own switch reads
    /// (`Scene.Inventory.cs` 777). The script arm never answers this: its
    /// handler reads no type and its scene call names `AssetType.LSLText`
    /// without checking the row.
    WrongType,
    /// `Permissions.CanEditScript(itemID, objectID, AgentID)` answered false:
    /// `UpdateItemAsset.cs` 288-295 and `Scene.Inventory.cs` 890-894, behind
    /// `PermissionsModule.cs` 1421-1433. The offer's refusal is a bare LLSD
    /// error; the scene call's is an agent alert and then a zero asset id.
    NoScript,
    /// `Permissions.CanEditNotecard(notecard, objectID, AgentID)` answered
    /// false in its prim-inventory branch (`PermissionsModule.cs` 1472-1516,
    /// ported by `ActionPermissions::can_edit_notecard`). The alert the pin
    /// sends with it is `Insufficient permissions to edit notecard`
    /// (`Scene.Inventory.cs` 782-786).
    NoNotecard,
}

/// What the frame read off one object's task-inventory row for a save (Q896).
///
/// The region stores the asset under these words. The pin reads them at the
/// completion, from the row it has just resolved (`Scene.Inventory.cs` 919 and
/// 852), and so does Ferroan: the [`ObjectItemPhase::Save`] gate reads them, and
/// the region mints the asset from that read before it asks for the write. They
/// are therefore the row's words at the completion and not at the offer, and an
/// item renamed or retyped inside the thirty seconds
/// `ExpiringCapBase.Start(30000)` allows is stored under the name it then
/// carried, as the pin stores it.
///
/// The one word the region does carry across the two POSTs is the compile
/// target, and it is the pin's own: `UpdateScriptTaskInventory` reads it in the
/// offer's map (255-256) and its `TaskInventoryScriptUpdater` holds it until the
/// upload (479-486), which is what [`ObjectItemCommit::compile_target`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectItemFacts {
    /// `TaskInventoryItem.Name`.
    pub name: String,
    /// `TaskInventoryItem.Description`.
    pub description: String,
    /// `TaskInventoryItem.Type`, the row's **asset** type, and not its
    /// `InvType`: `CreateAsset(item.Name, item.Description, (sbyte)item.Type,
    /// data, avatarId)` (`Scene.Inventory.cs` 852) stores this number as the
    /// asset's own type, and `ItemAssetType` (153-154) compares this same
    /// number at the offer. The two fields are distinct and take different
    /// numbers for the same item — a script row carries `InventoryType.LSL`
    /// as its `InvType` and `AssetType.LSLText` as its `Type` — so the region
    /// must not read one where the pin reads the other. The script arm stores
    /// `AssetType.LSLText` whatever this is; the notecard arm stores it as the
    /// asset's own type.
    pub asset_type: i32,
    /// `TaskInventoryItem.InvType`, the number `Scene.Inventory.cs` 777's switch
    /// reads to choose the arm. It is not the asset type above and takes a
    /// different one for the same row, so the region reads it to tell 780-790's
    /// notecard arm — the `CanEditNotecard` gate and the 788 chat — from the
    /// fall-through the six cases leave, which reaches the store at 852 and
    /// speaks nothing.
    pub inv_type: i32,
    /// `TaskInventoryItem.Flags` as the row stood when the offer read it. The
    /// completion's write starts from the row it re-reads and not from this.
    pub flags: u32,
    /// `TaskInventoryItem.ScriptRunning`.
    pub running: bool,
    /// `TaskInventoryItem.ExperienceID`.
    pub experience_id: Uuid,
}

/// What an offer left the completion to write (Q896).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectItemCommit {
    /// The asset id the offer minted, which the region has stored by the time
    /// this rides. The pin's `asset.FullID` from `CreateAsset`
    /// (`Scene.Inventory.cs` 919-921).
    pub asset_id: Uuid,
    /// `is_script_running`, the offer's own read (`UpdateItemAsset.cs` 251-252).
    /// The notecard arm ignores it: `CapsUpdateItemAsset`'s object branch
    /// assigns no field of the row beside the asset id (852-856), and 856's
    /// `UpdateInventoryItem` steps the part's inventory serial and fires
    /// `Changed.INVENTORY` (1439-1441) without touching it.
    pub running: bool,
    /// `experience`, the offer's own read (253-254). The script arm writes it onto
    /// the row at 947; the notecard arm ignores it.
    pub experience: Uuid,
    /// The `target` the offer read, already through the region's
    /// `ScriptEngineChoice` filter and the region's own bound on its length.
    /// `None` for the notecard arm, whose offer reads no target at all:
    /// `UpdateItemAsset.cs` 68-69 reads one only when the cap's asset type is
    /// `LSLText`, while `UpdateScriptTaskInventory`'s read at 255-256 is
    /// ungated. The filter is `save_target_here` (`Scene.Inventory.cs` 314-315),
    /// which the region already applies on the agent arm at
    /// `fetch_caps.rs` 1753-1756, and the rule it leaves behind is
    /// `apply_save_target` (`crates/ferroan-scripting/src/routing.rs` 254) over the
    /// row's own flags — the region owns the
    /// switch and the frame owns the row, so the two halves of the pin's one
    /// expression at `Scene.Inventory.cs` 918 meet here.
    pub compile_target: Option<String>,
}

/// What the frame answered an object-side item save (Q896). One answer for all
/// three moments, because the region sends one `Request` and takes one reply for
/// each of them; which of the three arms a value is tells the caller which phase
/// it is reading, and the caller asked, so it asked for that one.
///
/// The frame answers no reason of its own beside the pin's six
/// ([`ObjectItemRefusal`]), and no text: the LLSD and the alert are the
/// capability's, and live in `crates/ferroan-region/src/fetch_caps.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectItemSaveAnswer {
    /// A gate admitted, with the row it read. The region stores the asset under
    /// these words when the gate was [`ObjectItemPhase::Save`] — the pin's own
    /// order at 852 — and carries on to the minted path when it was
    /// [`ObjectItemPhase::Offer`], which reads the row for its tests and no
    /// further.
    Offered(ObjectItemFacts),
    /// The completion wrote the row. `stopped` says whether the frame also
    /// recorded the item's script end — Ferroan's `RemoveScriptInstance(item
    /// .ItemID, false)` (`Scene.Inventory.cs` 927) — which is always false for
    /// the notecard arm, which stops nothing, and true for the script arm: the
    /// record is made before the row is written, as the pin's stop is.
    Saved { stopped: bool },
    /// The gate refused, at either phase.
    Refused(ObjectItemRefusal),
}
