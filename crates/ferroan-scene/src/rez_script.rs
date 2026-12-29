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
//     (RezScript 2575-2585, RezNewScript 2655-2659 and 2667-2742,
//      GetDefaultScriptAsset 205-231, AnyEngineAcceptsCompileTarget 233-241)
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (ScriptCompileTarget 18-28, ScriptCompileTargets.SubtypeMask 42)
//   Source/OpenSim.Framework/Constants.cs (DefaultScript 72, DefaultScriptID 73)
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The texts are licenses/OpenSimulator-BSD-3-Clause.txt.
//
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's `RezScript` (304) as the region reads it: the one packet that
//! puts a script into an object's Contents (Q897, P5.103a).
//!
//! `Scene.RezScript` (`Scene.Inventory.cs` 2575-2585) is a fork on one field.
//! `itemBase.ID.IsZero()` picks [`RezNewScript`] (2667-2742), the viewer's
//! "New Script", which builds a task-inventory row out of the packet's own
//! words and needs nothing from outside the region; anything else picks
//! `RezScriptFromAgentInventory` (2594-2647), which reads the agent's
//! inventory and is a later row's — this module carries the new-script arm
//! and the row names the other as open.
//!
//! Two facts of the pin's fork decide what crosses the circuit.
//! `transactionID` is a parameter of `RezScript` that its body never reads,
//! and `localID` reaches only the agent-inventory arm: `RezNewScript` finds
//! its part by `GetSceneObjectPart(itemBase.Folder)`, the part's **own UUID**,
//! under the comment "The part ID is the folder ID!" (2669). So the local id
//! the packet carries is not read on this path at all, and
//! [`RezScriptJob::part`] is the folder.
//!
//! The other is `GetDefaultScriptAsset` (205-231). A viewer that has been
//! told the region runs Lua sends the Lua subtype in the low byte of the
//! flags; the pin asks its loaded engines whether any takes it, and the ones
//! it does not fall back to the LSL default. Ferroan loads the pin's two
//! engines and neither is a Lua engine, so [`default_script_asset`] answers
//! the LSL default and clears the subtype on every layout it can be given —
//! the arm is dead here rather than divergent, and the row names the Lua
//! default asset's store as open with it.
//!
//! The script's text is not here. `RezNewScript` has a three-argument
//! overload that takes one and stores it as a fresh asset (2693-2703), but its
//! only caller is the two-argument form, which passes `null` (2657), so the
//! pin's own `GetDefaultScriptAsset` arm is the only one reachable and the
//! `CreateAsset` / `AssetService.Store` half is ported nowhere. What the pin
//! stores is the default asset's **id**; the text is read at the start
//! (`CreateScriptInstance`, `SceneObjectPartInventory.cs` 454, the read at 533
//! and its refusal at 534-543), so the region fetches [`DEFAULT_SCRIPT_ASSET`]
//! through its asset client like every other script seed and a grid that holds
//! no such asset answers the pin's `StoreScriptError` "asset ID {0} could not
//! be found".

use uuid::Uuid;

use crate::objects::InventoryItem;
use crate::region_start::RegionScriptItem;
use crate::script_compile_target::SUBTYPE_MASK;

/// `Constants.DefaultScriptID` (`Constants.cs` 73), the asset a new LSL script
/// item carries. The comment beside it — "must be on default assets and
/// cache" — is the grid's obligation, not the region's: a region that finds
/// nothing there answers the pin's missing-asset refusal and starts no script.
pub const DEFAULT_SCRIPT_ASSET: Uuid = Uuid::from_u128(0x2074_003b_8d5f_40e5_8b20_581c_1c50_aedb);

/// What one `RezScript` (304) asks for, as the circuit decoded it and as
/// `RezNewScript` reads it.
///
/// Every field is one the pin's `TaskInventoryItem` initializer (2705-2729)
/// copies off `itemBase`, one its gate reads, or the one the fork reads. The
/// packet carries more — the sale type, the sale price, `GroupOwned`, the
/// transaction id, the object's local id and the `Enabled` bit — and
/// `RezNewScript` reads none of them, so none crosses the circuit:
/// [`RezScriptJob`] is the block's own words and nothing beside, as
/// [`crate::inventory_rez::RezItem`] is for the object rez.
///
/// `GroupPermissions` is deliberately absent. The pin's initializer has the
/// line commented out and writes `GroupPermissions = 0` (2721-2722), so the
/// packet's group mask reaches nothing and carrying it would suggest otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RezScriptJob {
    /// The client the packet arrived on. `HandleRezScript`
    /// (`LLClientView.cs` 10652-10686) refuses a packet whose
    /// `AgentData.SessionID` or `AgentData.AgentID` is not its own client's
    /// before it invokes `OnRezScript`, so the circuit checks both and only
    /// the agent reaches the region; the pin's event carries one client and
    /// `RezNewScript` is called with `remoteClient.AgentId`.
    pub agent: Uuid,
    /// `itemBase.ID`, the packet's `InventoryBlock.ItemID` — the field the
    /// pin's fork reads. `Scene.RezScript` (2579) sends a zero id to
    /// [`RezNewScript`], the act this row ports, and any other id to
    /// `RezScriptFromAgentInventory` (2594-2647), which reads the agent's
    /// inventory and is a later row's. The id crosses the circuit with the
    /// rest of the block so the fork stays where the pin puts it — in the
    /// scene, and not in the decoder — and so the arm this row does not carry
    /// is witnessed rather than dropped at the wire.
    pub item_id: Uuid,
    /// `itemBase.Folder`, which `RezNewScript` reads as the part's own UUID
    /// (2669, "The part ID is the folder ID!").
    pub part: Uuid,
    /// `itemBase.Name`.
    pub name: String,
    /// `itemBase.Description`.
    pub description: String,
    /// `itemBase.InvType`, the gate's first argument and the row's `InvType`.
    pub inv_type: i32,
    /// `itemBase.AssetType`, the row's `Type`.
    pub asset_type: i32,
    /// `itemBase.Owner`, the row's `OwnerID`.
    pub owner: Uuid,
    /// `itemBase.CreatorIdAsUuid`, the row's `CreatorID`.
    pub creator: Uuid,
    /// `itemBase.GroupID`, the row's `GroupID` — which `AddInventoryItem`
    /// then overwrites with the part's own group
    /// (`SceneObjectPartInventory.cs` 1078-1081).
    pub group: Uuid,
    /// `itemBase.BasePermissions`.
    pub base_permissions: u32,
    /// `itemBase.CurrentPermissions`.
    pub current_permissions: u32,
    /// `itemBase.EveryOnePermissions`, which the pin reads as
    /// `EveryOnePermissions` and writes as the row's `EveryonePermissions`.
    pub everyone_permissions: u32,
    /// `itemBase.NextPermissions`.
    pub next_permissions: u32,
    /// `itemBase.Flags`, the flags `GetDefaultScriptAsset` is handed and
    /// returns corrected.
    pub flags: u32,
    /// `(uint)itemBase.CreationDate` (2711): the packet's signed word read as
    /// the row's unsigned one, which is the pin's own cast.
    pub creation_date: u32,
}

/// What the frame answered for one [`RezScriptJob`]: the seed the region's
/// worker starts, or `None` when the act stopped before the add and there is
/// nothing to start.
///
/// The seed carries the item id [`new_script_item`] drew and the part the add
/// landed it on. The worker fetches the item's asset — [`DEFAULT_SCRIPT_ASSET`]
/// for every job this module admits — and posts the start through
/// [`crate::TerrainFrame::start_new_script`], the door whose arrival is
/// `CreateScriptInstance(taskItem, 0, false, DefaultScriptEngine, 1)`'s
/// (2732): `StateSource.NewRez`, so no arrival change, and `PostOnRez`
/// **false**, the one fact that tells this door apart from the
/// agent-inventory rez's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RezScriptAnswer {
    /// The item to start, `None` for every refusal.
    pub seed: Option<RegionScriptItem>,
}

impl RezScriptAnswer {
    /// The pin's two `return null`s, at 2677 and 2685: no part and no
    /// permission. `RezScript`'s `partWhereRezzed?.SendPropertiesToClient`
    /// (2584) is a null-conditional and sends nothing. A refusal of the add is
    /// not among them — `AddInventoryItem` is void, so the pin returns the part
    /// whatever the add did (2741) and the start that follows finds no task item
    /// (500-509).
    pub fn stopped() -> Self {
        Self { seed: None }
    }
}

/// `GetDefaultScriptAsset` (211-231) for the arm Ferroan can reach: the asset
/// a new script item gets and the flags it comes back with.
///
/// The pin asks `(flags & SubtypeMask) == (uint)ScriptCompileTarget.Luau`
/// whether the viewer asked for Lua (216-217), then
/// `AnyEngineAcceptsCompileTarget` (233-241) whether any loaded engine takes
/// it, falling back to `Unspecified` when none does (218-219), and writes the
/// answer back with `WithTarget` (220).
///
/// Ferroan's layouts load `Engine::YEngine` and `Engine::Phlox` and nothing
/// else (`ferroan_scripting::Engine`), and neither is a Lua engine, so the
/// middle step always answers false and `asked` is never `Luau` past it: the
/// flags come back with the low byte cleared and the LSL default is returned.
/// The pin's other arm — store [`DefaultLuaScript`] on first use and return
/// its id (225-230) — is therefore unreachable here and is not ported; the row
/// names it as open with the Lua default asset's store, and
/// [`crate::script_compile_target::ScriptCompileTarget::from_flags`] is the
/// reader a row that ports it starts from.
///
/// [`DefaultLuaScript`]: the pin's `Source/OpenSim.Framework/DefaultLuaScript.cs` 17.
pub fn default_script_asset(flags: u32) -> (Uuid, u32) {
    (DEFAULT_SCRIPT_ASSET, flags & !SUBTYPE_MASK)
}

/// The `TaskInventoryItem` `RezNewScript` builds (2704-2731), before
/// `AddInventoryItem`'s own overwrites.
///
/// `item_id` is the `UUID.Random()` the pin draws at 2707 and the caller draws,
/// so the seed the frame answers names the row that will exist;
/// `asset_id` and `flags` are [`default_script_asset`]'s pair; `name`,
/// `description`, `creation_date`, the four masks, `group`, `owner`, `creator`,
/// `asset_type` and `inv_type` are the job's.
///
/// Four fields are the pin's constants and not the packet's. `OldItemID` and
/// `PermsGranter` are `UUID.Zero` and `PermsMask` is 0 (2708, 2726-2727), the
/// row's record of a script nobody transferred and nobody granted. `GroupID`
/// is the job's here and the part's group after the add
/// (`SceneObjectPartInventory.cs` 1080), which is the pin's own order: the
/// initializer writes `itemBase.GroupID` at 2724 and `AddInventoryItem`
/// replaces it at 1080. `running` is `true`, which is `TaskInventoryItem`'s
/// parameterless constructor's (`TaskInventoryItem.cs` 172-176) and not a
/// Ferroan default, as [`crate::notecard`]'s add records for the same reason.
/// `xml_creator_data` and `last_owner_id` are Ferroan's own columns and the pin
/// writes neither on this path, so they take the empty readings the notecard
/// add takes.
pub fn new_script_item(
    job: &RezScriptJob,
    item_id: Uuid,
    asset_id: Uuid,
    flags: u32,
) -> InventoryItem {
    InventoryItem {
        item_id,
        parent_part_id: job.part,
        asset_id,
        parent_id: job.part,
        inv_type: job.inv_type,
        asset_type: job.asset_type,
        name: job.name.clone(),
        description: job.description.clone(),
        creation_date: job.creation_date,
        creator_id: job.creator.to_string(),
        xml_creator_data: None,
        owner_id: job.owner,
        last_owner_id: Uuid::nil(),
        group_id: job.group,
        next_permissions: job.next_permissions,
        current_permissions: job.current_permissions,
        base_permissions: job.base_permissions,
        everyone_permissions: job.everyone_permissions,
        group_permissions: 0,
        flags,
        experience_id: Uuid::nil(),
        running: true,
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default asset id is the pin's, and the flags come back with the
    /// subtype cleared whatever the viewer asked for: no Ferroan layout loads
    /// an engine that takes Lua, so the pin's `AnyEngineAcceptsCompileTarget`
    /// answers false and `asked` falls back to `Unspecified`.
    #[test]
    fn a_new_script_takes_the_lsl_default_and_loses_its_subtype() {
        let plain = default_script_asset(0);
        assert_eq!(plain, (DEFAULT_SCRIPT_ASSET, 0));

        let luau = default_script_asset(0x0010_0001);
        assert_eq!(luau.0, DEFAULT_SCRIPT_ASSET);
        assert_eq!(luau.1, 0x0010_0000);

        let lsl_on_luau = default_script_asset(0x0100_0002);
        assert_eq!(lsl_on_luau.0, DEFAULT_SCRIPT_ASSET);
        assert_eq!(lsl_on_luau.1, 0x0100_0000);

        // The mask the pin's `WithTarget` writes through is the reader's own,
        // and the reader agrees with the mask on what the low byte means.
        assert_eq!(SUBTYPE_MASK, 0xff);
        assert_eq!(
            crate::script_compile_target::ScriptCompileTarget::from_flags(0x0000_0001),
            crate::script_compile_target::ScriptCompileTarget::Luau
        );
        assert_eq!(
            crate::script_compile_target::ScriptCompileTarget::from_flags(0x0000_0002),
            crate::script_compile_target::ScriptCompileTarget::Unspecified
        );
    }

    /// The row the pin builds, field for field: the part in both parent
    /// columns, the group the packet named (which the add overwrites), the
    /// zero `OldItemID`/`PermsGranter`/`PermsMask` trio the pin writes as
    /// constants, and `running` from the constructor rather than from a
    /// Ferroan default.
    #[test]
    fn the_new_script_row_carries_the_packet_and_the_pins_constants() {
        let job = RezScriptJob {
            agent: Uuid::from_u128(7),
            item_id: Uuid::nil(),
            part: Uuid::from_u128(11),
            name: "New Script".to_owned(),
            description: String::new(),
            inv_type: crate::region_start::INV_TYPE_LSL,
            asset_type: 10,
            owner: Uuid::from_u128(13),
            creator: Uuid::from_u128(17),
            group: Uuid::from_u128(19),
            base_permissions: 0x1fff_ffff,
            current_permissions: 0x0000_0000,
            everyone_permissions: 0x0000_0000,
            next_permissions: 0x0000_0000,
            flags: 0x0010_0001,
            creation_date: 1_700_000_000,
        };
        let item = new_script_item(&job, Uuid::from_u128(23), DEFAULT_SCRIPT_ASSET, 0x0010_0000);
        assert_eq!(item.parent_id, job.part);
        assert_eq!(item.parent_part_id, job.part);
        assert_eq!(item.asset_id, DEFAULT_SCRIPT_ASSET);
        assert_eq!(item.flags, 0x0010_0000);
        assert_eq!(item.group_id, job.group);
        assert_eq!(item.creator_id, job.creator.to_string());
        assert_eq!(item.creation_date, 1_700_000_000);
        assert_eq!(item.group_permissions, 0);
        assert_eq!(item.perms_granter, Uuid::nil());
        assert_eq!(item.perms_mask, 0);
        assert!(item.running);
        assert!(item.xml_creator_data.is_none());
    }

    /// The stopped answer is the pin's `return null`, and it carries no seed:
    /// a refusal starts nothing.
    #[test]
    fn a_refusal_carries_no_seed() {
        assert_eq!(RezScriptAnswer::stopped(), RezScriptAnswer { seed: None });
    }
}
