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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q447's inventory-getter bindings: the number, name, type, key,
//! creator, description, acquire time and permission mask.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q447 inventory-getter bindings ───────────────────────────────────
    //
    // The pin's eight bodies are `LSLSystemAPI.cs` 5364-5516 at Pin10
    // 7dbaf74dd6d4c520d31875b7e37a31fade29323a, every one inside
    // `InventoryLock.Read(m_host.TaskInventory)` over the calling part's own
    // task inventory: `llGetInventoryNumber` (5364-5372), `llGetInventoryName`
    // (5373-5377 over `InventoryNameAt` 5426-5430 and `SortedInventoryNames`
    // 5412-5425), `llGetInventoryType` (5431-5438), `llGetInventoryKey`
    // (5446-5460 over `IsMyScript` 5443-5444 and `AssetKeyIfFullPerm`
    // 7207-7208), `llGetInventoryCreator` (5461-5471), `llGetInventoryDesc`
    // (5472-5480), `llGetInventoryAcquireTime` (5481-5494) and
    // `llGetInventoryPermMask` (5495-5516). The frame thread answers every
    // call (D39): the stored part the script belongs to carries the item rows
    // (`TaskInventoryItem`'s fields as `objects::InventoryItem`), and the
    // null host — the gone part — answers each body's own value before any
    // read. The three miss shouts are the pin's `ShoutError` on DEBUG_CHANNEL
    // (`SceneAnswer::ValueDelayed`, the Q375 notecard's shape): the creator's
    // runs `ScriptShoutError` (269-273), the shout and then the 15 ms
    // `ChatSleep` (258-261) under the engine's chat throttle, while the desc
    // and acquire-time bodies reach the plain `ShoutError` (658-662) with no
    // pause. The name order is `crates/ferroan-scene/src/inventory_order.rs`'
    // port of Halcyon's `InvNameComparer`.

    /// The calling part for one inventory-getter call, or `None` for the
    /// pin's null host: a part the scene no longer resolves, or one it hides.
    /// The eight bodies all read `m_host.TaskInventory`, so a gone part
    /// answers before any read (5366, 5375, 5433, 5448, 5463, 5474, 5484,
    /// 5497). The `Arc` is the view's own; the part is not cloned.
    pub(super) fn inventory_part(
        &self,
        call: &SceneCall,
    ) -> Option<Arc<crate::objects::ObjectPart>> {
        let local_id = self.scene_owner_local(&call.owner)?;
        Some(self.objects.view(local_id)?.part)
    }

    /// `IsFullPerm` (7193-7199): the mask carries modify, copy and transfer
    /// together. The same rule gltf.rs's texture path runs against the part's
    /// OwnerMask; here it runs against an item's CurrentPermissions, the field
    /// `llGetInventoryKey` passes to `AssetKeyIfFullPerm` (7207-7208), so it
    /// is local to this row rather than gltf's private one.
    pub(super) fn inventory_is_full_perm(perms: u32) -> bool {
        const FULL: u32 =
            ferroan_types::PERM_MODIFY | ferroan_types::PERM_COPY | ferroan_types::PERM_TRANSFER;
        perms & FULL == FULL
    }

    /// `AssetKeyIfFullPerm` (7207-7208): the asset key shows only when the
    /// item's owner permissions are copy, modify and transfer and the asset is
    /// not the zero key; otherwise `NULL_KEY`.
    pub(super) fn inventory_asset_key(asset_id: Uuid, perms: u32) -> Uuid {
        if !asset_id.is_nil() && Self::inventory_is_full_perm(perms) {
            asset_id
        } else {
            Uuid::nil()
        }
    }

    /// `llGetInventoryNumber` (5364-5372): the count of the part's task
    /// inventory items whose `Type` — the asset type — is the argument, every
    /// item for `type == -1` (`INVENTORY_ALL`, the same value as
    /// `INVENTORY_NONE`), and 0 for the null host.
    pub(super) fn scene_get_inventory_number(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Int(0));
        let Some(part) = self.inventory_part(call) else {
            return gone;
        };
        let Some(&type_) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetInventoryNumber arrived without its type".into());
        };
        let count = part
            .items
            .iter()
            .filter(|item| type_ == -1 || item.asset_type == type_)
            .count();
        SceneAnswer::Value(SceneValue::Int(count as i32))
    }

    /// `llGetInventoryName` (5373-5377): the `number`th name of `type` (-1
    /// any) in the LSL order, the empty string for an index outside
    /// `0..count` and for the null host. The order is
    /// [`SortedInventoryNames`](crate::inventory_order)' port of Halcyon's
    /// `InvNameComparer`; the index rule is `InventoryNameAt` (5426-5430).
    pub(super) fn scene_get_inventory_name(&self, call: &SceneCall) -> SceneAnswer {
        let empty = SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some(part) = self.inventory_part(call) else {
            return empty;
        };
        let Some(&type_) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetInventoryName arrived without its type".into());
        };
        let Some(&number) = call.args.ints.get(1) else {
            return SceneAnswer::Failed("llGetInventoryName arrived without its number".into());
        };
        let mut names: Vec<&str> = part
            .items
            .iter()
            .filter(|item| type_ == -1 || item.asset_type == type_)
            .map(|item| item.name.as_str())
            .collect();
        names.sort_by(|a, b| crate::inventory_order::lsl_name_order(a, b));
        let answer = if number >= 0 && (number as usize) < names.len() {
            names[number as usize]
        } else {
            ""
        };
        SceneAnswer::Value(SceneValue::Text(answer.as_bytes().to_vec()))
    }

    /// `llGetInventoryType` (5431-5438): the asset type of the first item
    /// whose name is the argument, -1 for a name the inventory does not hold
    /// and for the null host. The walk is ordinal and case-sensitive, as the
    /// pin's `kvp.Value.Name == name` is.
    pub(super) fn scene_get_inventory_type(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Int(-1));
        let Some(part) = self.inventory_part(call) else {
            return gone;
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetInventoryType arrived without its name".into());
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        let found = part.items.iter().find(|item| item.name == name);
        SceneAnswer::Value(SceneValue::Int(
            found.map(|item| item.asset_type).unwrap_or(-1),
        ))
    }

    /// `llGetInventoryKey` (5446-5460): the calling script's own item gives
    /// its own asset key whatever its permissions (`IsMyScript` 5443-5444 —
    /// this part's LSLText item under the drive's item id); any other item
    /// gives its asset key only when its CurrentPermissions are copy, modify
    /// and transfer, `NULL_KEY` for anything less (`AssetKeyIfFullPerm`
    /// 7207-7208, the row's "the key of an item the owner cannot copy"). The
    /// null host and a missing name answer `UUID.Zero`.
    pub(super) fn scene_get_inventory_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(part) = self.inventory_part(call) else {
            return Self::nil_key_answer();
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetInventoryKey arrived without its name".into());
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        let key = match part.items.iter().find(|item| item.name == name) {
            None => Uuid::nil(),
            Some(item) => {
                // IsMyScript's `part == m_host` holds by construction — the
                // walk is the part's own inventory — so the asset type and the
                // item id are the whole test, and `ASSET_TYPE_LSL_TEXT` (10)
                // is the constant the notecard fan-out already reads: the asset
                // type a script item carries (`TaskInventoryHelpers.AddScript`
                // sets `Type = (int)AssetType.LSLText`, TaskInventoryHelpers.cs
                // 146-149 at Pin10) and the one `IsMyScript` (5443-5444)
                // matches. The row's recorded path is the region start, whose
                // drive carries the item, and the held-session drive too
                // (`crates/ferroan-scripting/src/scene.rs` 280-286); a rezzed
                // script's drive carries no item id, and there the item-id
                // clause cannot fire. The divergence is recorded in
                // `docs/found/Q447.md` rather than papered over with a refusal:
                // a refusal here would also fail the by-name reads of items the
                // clause has nothing to do with, which the pin answers.
                let is_my_script =
                    item.asset_type == ASSET_TYPE_LSL_TEXT && call.item == Some(item.item_id);
                if is_my_script {
                    item.asset_id
                } else {
                    Self::inventory_asset_key(item.asset_id, item.current_permissions)
                }
            }
        };
        SceneAnswer::Value(SceneValue::Key(key.to_string().into_bytes()))
    }

    /// `llGetInventoryCreator` (5461-5471): the item's creator id for a name
    /// the inventory holds; for a miss the pin runs `ScriptShoutError` (the
    /// DEBUG_CHANNEL shout and then the 15 ms `ChatSleep` under the chat
    /// throttle) and answers the empty string — not `NULL_KEY`, the body's own
    /// `string.Empty`. The null host answers `UUID.Zero` with no shout. The
    /// stored creator text is the `CreatorIdentification` form the pin's
    /// `CreatorID` parses, so the answer is the parsed id's canonical text, as
    /// `CreatorID.ToString()` is.
    pub(super) fn scene_get_inventory_creator(&self, call: &SceneCall) -> SceneAnswer {
        let Some(part) = self.inventory_part(call) else {
            return Self::nil_key_answer();
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetInventoryCreator arrived without its name".into());
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        match part.items.iter().find(|item| item.name == name) {
            Some(item) => {
                let creator = crate::object_properties::creator_uuid(&item.creator_id);
                SceneAnswer::Value(SceneValue::Key(creator.to_string().into_bytes()))
            }
            None => SceneAnswer::ValueDelayed {
                value: SceneValue::Key(Vec::new()),
                // ScriptShoutError's ChatSleep (258-261): 15 ms under the
                // engine's chat throttle, none without it.
                sleep_ms: if self.chat_throttle { 15 } else { 0 },
                shout: Some(script_error_shout(&format!("No item named '{name}'"))),
            },
        }
    }

    /// `llGetInventoryDesc` (5472-5480): the item's description for a name
    /// the inventory holds (`Description ?? string.Empty`; the stored row's
    /// is never null, so the empty one is the pin's own default); for a miss
    /// the plain `ShoutError` with no pause and the empty string. The null
    /// host answers the empty string with no shout.
    pub(super) fn scene_get_inventory_desc(&self, call: &SceneCall) -> SceneAnswer {
        let empty = SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some(part) = self.inventory_part(call) else {
            return empty;
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetInventoryDesc arrived without its name".into());
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        match part.items.iter().find(|item| item.name == name) {
            Some(item) => {
                SceneAnswer::Value(SceneValue::Text(item.description.as_bytes().to_vec()))
            }
            None => SceneAnswer::ValueDelayed {
                value: SceneValue::Text(Vec::new()),
                sleep_ms: 0,
                shout: Some(script_error_shout(&format!("No item named '{name}'"))),
            },
        }
    }

    /// `llGetInventoryAcquireTime` (5481-5494): the item's `CreationDate`
    /// (Unix seconds) rendered as the pin renders it —
    /// `DateTimeOffset.FromUnixTimeSeconds(...).UtcDateTime.ToString(
    /// "yyyy-MM-dd'T'HH:mm:ss.ffffff'Z'")`, the characters `llGetTimestamp`
    /// (1884) spells bare and [`timestamp_text`] already produces; for a miss
    /// the plain `ShoutError` with no pause and the empty string. The null host
    /// answers the empty string with no shout.
    pub(super) fn scene_get_inventory_acquire_time(&self, call: &SceneCall) -> SceneAnswer {
        let empty = SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some(part) = self.inventory_part(call) else {
            return empty;
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llGetInventoryAcquireTime arrived without its name".into(),
            );
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        match part.items.iter().find(|item| item.name == name) {
            Some(item) => {
                // u32 seconds times 10^9 nanoseconds stays inside i64, and
                // every u32 second count is inside DateTimeOffset's range, so
                // the pin's conversion has no arm this cannot render.
                let instant =
                    WallNow::from_unix_nanos(i64::from(item.creation_date) * 1_000_000_000);
                SceneAnswer::Value(SceneValue::Text(timestamp_text(instant).into_bytes()))
            }
            None => SceneAnswer::ValueDelayed {
                value: SceneValue::Text(Vec::new()),
                sleep_ms: 0,
                shout: Some(script_error_shout(&format!("No item named '{name}'"))),
            },
        }
    }

    /// `llGetInventoryPermMask` (5495-5516): the item's permission word the
    /// mask index names — 0 Base, 1 Current, 2 Group, 3 Everyone, 4 Next,
    /// each the pin's `(int)` cast, which wraps past 2^31 as `as i32` does. A
    /// mask outside 0..4 falls out of the walk to the body's -1, as does a
    /// missing name and the null host.
    pub(super) fn scene_get_inventory_perm_mask(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Int(-1));
        let Some(part) = self.inventory_part(call) else {
            return gone;
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetInventoryPermMask arrived without its name".into());
        };
        let Some(&mask) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetInventoryPermMask arrived without its mask".into());
        };
        let decoded = String::from_utf8_lossy(arg);
        let name: &str = &decoded;
        let Some(item) = part.items.iter().find(|item| item.name == name) else {
            return gone;
        };
        let value = match mask {
            0 => item.base_permissions as i32,
            1 => item.current_permissions as i32,
            2 => item.group_permissions as i32,
            3 => item.everyone_permissions as i32,
            4 => item.next_permissions as i32,
            _ => return gone,
        };
        SceneAnswer::Value(SceneValue::Int(value))
    }
}
