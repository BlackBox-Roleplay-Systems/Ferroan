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
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1–29. The full Halcyon terms
// are also in licenses/Halcyon.txt.
//
// This port remains available under the licences above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (RezScriptFromPrim 2753–2856, the copy's field list 2803–2845)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (CreateScriptInstance 454–564, the start the deferred job runs)
//   Source/OpenSim.Framework/TaskInventoryItem.cs (the constructor's
//     defaults 172–177)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (the source scan inside
//     RemoteLoadScriptPin 3017–3030)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The remote-load start job (Q452, the P4.G6.6 row): what the frame's
//! `llRemoteLoadScriptPin` handler leaves for the region's remote-load worker
//! once the copied item has landed in the destination's task inventory. The
//! pin's `RezScriptFromPrim` copies the source item and rez's it in one
//! synchronous run (`Scene.Inventory.cs` 2753–2856 at Pin10); the frame does
//! no I/O (D39), so the copy lands on the frame thread and the asset fetch the
//! pin's `CreateScriptInstance` runs (`SceneObjectPartInventory.cs` 454–564,
//! the `AssetService.Get` at 533) rides here: one [`RemoteLoadRez`] job per
//! admitted start, through the bounded `region.remote-load-jobs` queue to the
//! worker, which fetches the item's asset and rez's the script on the script
//! thread with the pin's start parameter.
//!
//! The two pure halves of the pin's run live here so the handler stays a
//! check chain over stored-scene reads: [`src_script_item`] is the source
//! scan (`LSLSystemAPI.cs` 3017–3030, the first item of the calling part's
//! task inventory whose name matches and whose asset type is the script's 10)
//! and [`copy_item`] is the destination item the copy builds
//! (`Scene.Inventory.cs` 2803–2845, field for field, with the constructor's
//! own defaults for what the initializer leaves — `TaskInventoryItem.cs`
//! 172–177: `CreationDate` the current Unix time, `ScriptRunning` true until
//! 2845 overwrites it with the call's running flag). The permission
//! propagation the copy carries for differing owners (2825–2839) has no
//! Ferroan branch: the pin's LSL layer refuses differing owners before the
//! copy runs (`LSLSystemAPI.cs` 3003–3008), so the branch is unreachable from
//! `llRemoteLoadScriptPin`, and docs/found/Q452.md records it.

use uuid::Uuid;

use crate::objects::{InventoryItem, ObjectPart};

/// `AssetType.LSLText`: the asset type the pin's source scan matches
/// (`TaskInventoryItem.Type`, `LSLSystemAPI.cs` 3023 at Pin10 — "type 10 =
/// script"), the same constant [`crate::stored_scene`]'s item-grant read uses.
const ASSET_TYPE_LSL_TEXT: i32 = 10;

/// One admitted remote load's deferred start, posted by the frame's scene
/// handler and taken by the region's remote-load worker. The job carries
/// everything the worker needs without a frame read: the surrogate key the
/// script thread counts the script under, the destination part the rez names,
/// the copied item's id and asset, the item's flags for the engine routing,
/// and the start parameter the pin's rez carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteLoadRez {
    /// The script thread's key for this start — its `Command::Rez` id and the
    /// probe its start parameter answers through. The thread's API carries a
    /// `u64` and not the item UUID (`SessionId::Rez`, Q432c), so the frame
    /// allocates one per post: the pin's instance registry keys by the item
    /// (`m_AllScripts[interp.ItemId]`, `PhloxExecutionScheduler.cs` 371–372),
    /// and a destination part's local id would collide when a second script
    /// loads into the same part, which the pin runs both. The production rez
    /// flow owns the field that would carry the item itself (the seam test at
    /// `frame.rs`'s remote-data refusal names it).
    pub id: u64,
    /// The destination part's local id: `RezRouting.object`, the `LocalId`
    /// the pin's `TriggerRezScript` posts (`SceneObjectPartInventory.cs`
    /// 557–558 at Pin10).
    pub object: u32,
    /// The copied item's id — the `UUID.Random()` the pin's copy gives it
    /// (`Scene.Inventory.cs` 2805), logged with the start.
    pub item_id: Uuid,
    /// The asset the worker fetches: the source item's asset id, which the
    /// pin's copy keeps (2808) and `CreateScriptInstance` reads (533).
    pub asset_id: Uuid,
    /// The copied item's flags, as `RezRouting`'s — the item the pin's
    /// `ResolveScriptEngine` reads when it routes the engine (555 at Pin10).
    pub flags: u32,
    /// The start parameter the LSL call carried: the pin's rez hands it to
    /// `CreateScriptInstance` (2849) and the engine gives the fresh script its
    /// start (`PhloxExecutionScheduler.cs` 368).
    pub start_param: i32,
}

/// The pin's source scan (`LSLSystemAPI.cs` 3017–3030 at Pin10): the first
/// item of the calling part's task inventory whose name matches and whose
/// asset type is the script's 10, in the inventory's stored order — the pin
/// walks `m_host.TaskInventory` under a read lock (3019), and a dictionary
/// without removals enumerates in insertion order, which the stored vector
/// keeps. An item that is not a script never answers, whatever its name.
pub(crate) fn src_script_item<'a>(
    items: &'a [InventoryItem],
    name: &str,
) -> Option<&'a InventoryItem> {
    items
        .iter()
        .find(|item| item.name == name && item.asset_type == ASSET_TYPE_LSL_TEXT)
}

/// The destination item the pin's copy builds (`Scene.Inventory.cs`
/// 2803–2845 at Pin10): a fresh random id (2805), the creator, creator data,
/// asset, the five permission words, the flags and the experience from the
/// source item (2806–2822), the owner, group and the two part ids from the
/// destination part (2809–2812), the description, name, inventory type and
/// asset type from the source (2841–2844), the constructor's current Unix
/// time as the creation date (`TaskInventoryItem.cs` 172–177), and
/// `ScriptRunning` the call's running flag — the initializer leaves it true
/// (173) and 2845 overwrites it. `AddInventoryItem` overwrites the parent
/// ids, the name and the group again on the way in
/// (`SceneObjectPartInventory.cs` 1078–1081), so the values set here for
/// those four are the same the write lands; the name the inventory chose may
/// differ when a same-name item forced a suffix.
///
/// The differing-owner propagation (2825–2839) is not carried: the pin's LSL
/// layer refuses differing owners before the copy runs
/// (`LSLSystemAPI.cs` 3003–3008), and docs/found/Q452.md records the branch
/// as unreachable from `llRemoteLoadScriptPin`.
pub(crate) fn copy_item(src: &InventoryItem, dest: &ObjectPart, running: i32) -> InventoryItem {
    InventoryItem {
        item_id: Uuid::new_v4(),
        parent_part_id: dest.uuid,
        asset_id: src.asset_id,
        parent_id: dest.uuid,
        inv_type: src.inv_type,
        asset_type: src.asset_type,
        name: src.name.clone(),
        description: src.description.clone(),
        creation_date: crate::xml::unix_now(),
        creator_id: src.creator_id.clone(),
        // The pin's copy keeps the source's `CreatorData` (2807), which
        // Ferroan holds in this column only where the object XML carried it.
        xml_creator_data: src.xml_creator_data.clone(),
        owner_id: dest.owner_id,
        last_owner_id: Uuid::nil(),
        group_id: dest.group_id,
        next_permissions: src.next_permissions,
        current_permissions: src.current_permissions,
        base_permissions: src.base_permissions,
        everyone_permissions: src.everyone_permissions,
        group_permissions: src.group_permissions,
        flags: src.flags,
        experience_id: src.experience_id,
        running: running != 0,
        // The grant a fresh item carries: the pin's zero granter and empty
        // mask, which `CreateScriptInstance` restates on the way in
        // (`SceneObjectPartInventory.cs` 548–550).
        perms_granter: Uuid::nil(),
        perms_mask: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::{blank_item, blank_part};

    /// The scan takes the first script item of the name and no other item
    /// (`LSLSystemAPI.cs` 3021–3028): a same-named non-script item before the
    /// script does not answer, and a script under another name does not
    /// either.
    #[test]
    fn the_source_scan_takes_the_first_script_item_of_the_name() {
        // The three ids are distinct on purpose: `blank_item` gives every
        // item the nil id, and an assertion on the found item's id reads as
        // satisfied by whichever item the scan took. A scan that dropped the
        // type filter would answer the same-named texture under the script.
        let mut texture = blank_item(1);
        texture.name = "loader".to_owned();
        texture.asset_type = 0;
        texture.item_id = Uuid::from_u128(0x4520_0031);
        let mut script = blank_item(2);
        script.name = "loader".to_owned();
        script.asset_type = ASSET_TYPE_LSL_TEXT;
        script.item_id = Uuid::from_u128(0x4520_0032);
        let mut other = blank_item(3);
        other.name = "other".to_owned();
        other.asset_type = ASSET_TYPE_LSL_TEXT;
        other.item_id = Uuid::from_u128(0x4520_0033);
        let script_id = script.item_id;
        let items = [texture, script, other];
        let found = src_script_item(&items, "loader").map(|item| item.item_id);
        assert_eq!(found, Some(script_id));
        assert!(src_script_item(&items, "missing").is_none());
        assert!(src_script_item(&[], "loader").is_none());
    }

    /// The copy takes the pin's fields (2803–2845): the source's creator,
    /// creator data, asset, permissions, flags, experience, description, name
    /// and the two type words; the destination's owner, group and part ids; a
    /// fresh random id; the constructor's creation date, bounded by the clock
    /// the copy ran under; and `ScriptRunning` the running flag, so zero is
    /// the only false.
    #[test]
    fn the_copy_takes_the_pins_fields() {
        let mut src = blank_item(7);
        src.name = "loader".to_owned();
        src.description = "the source".to_owned();
        src.asset_id = Uuid::from_u128(11);
        src.creator_id = "creator".to_owned();
        src.xml_creator_data = Some("creator data".to_owned());
        src.base_permissions = 1;
        src.current_permissions = 2;
        src.next_permissions = 4;
        src.everyone_permissions = 8;
        src.group_permissions = 16;
        src.flags = 32;
        src.experience_id = Uuid::from_u128(13);
        src.inv_type = 10;
        src.asset_type = ASSET_TYPE_LSL_TEXT;
        let mut dest = blank_part();
        dest.uuid = Uuid::from_u128(17);
        dest.owner_id = Uuid::from_u128(19);
        dest.group_id = Uuid::from_u128(23);
        let before = crate::xml::unix_now();
        let copy = copy_item(&src, &dest, 1);
        let after = crate::xml::unix_now();
        assert_ne!(copy.item_id, src.item_id);
        assert_eq!(copy.parent_id, dest.uuid);
        assert_eq!(copy.parent_part_id, dest.uuid);
        assert_eq!(copy.asset_id, src.asset_id);
        assert_eq!(copy.name, src.name);
        assert_eq!(copy.description, src.description);
        assert_eq!(copy.creator_id, src.creator_id);
        assert_eq!(copy.xml_creator_data, src.xml_creator_data);
        assert_eq!(copy.owner_id, dest.owner_id);
        assert_eq!(copy.group_id, dest.group_id);
        assert_eq!(copy.base_permissions, 1);
        assert_eq!(copy.current_permissions, 2);
        assert_eq!(copy.next_permissions, 4);
        assert_eq!(copy.everyone_permissions, 8);
        assert_eq!(copy.group_permissions, 16);
        assert_eq!(copy.flags, 32);
        assert_eq!(copy.experience_id, src.experience_id);
        assert_eq!(copy.inv_type, 10);
        assert_eq!(copy.asset_type, ASSET_TYPE_LSL_TEXT);
        assert!(copy.running);
        assert_eq!(copy.last_owner_id, Uuid::nil());
        assert_eq!(copy.perms_granter, Uuid::nil());
        assert_eq!(copy.perms_mask, 0);
        assert!((before..=after).contains(&copy.creation_date));
        let stopped = copy_item(&src, &dest, 0);
        assert!(!stopped.running);
    }
}
