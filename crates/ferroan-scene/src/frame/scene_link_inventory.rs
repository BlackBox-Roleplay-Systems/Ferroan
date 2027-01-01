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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Types/Defaults.cs,
//   Source/InWorldz.Phlox/Compiler/DefaultConstants.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Types/Defaults.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Framework/TaskInventoryItem.cs
//   Source/OpenSim.Framework/SLUtil.cs
//   Source/InWorldz.Phlox/Compiler/DefaultConstants.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/ScriptBase/LSL_Constants.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/Phlox.ScriptEngine/OsslGate.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q536's eight link inventory calls (P4.G19.2): the seven
//! `osGetLinkInventory*` getters and `osRemoveLinkInventory`, each over the
//! one part its link number selects and that part's stored task inventory.
//!
//! The pin's eight bodies are `LSLSystemAPI.cs` 14268-14319 and 12177-12185
//! at Pin10 7dbaf74dd6, over `OsslSingleLinkPart` 12599-12605 and
//! `GetLinkParts` 7050-7080, `OsslFullPerm` 13949-13950 and
//! `OsslItemByNameOrId` 13951-13955.
//!
//! This module is the row's own area, as Q795c's split asks of a feature.
//! The handlers were written into `crate::frame`'s `impl Scene` before the
//! split reached this group, and the merge onto origin/main `a8ecfe6b7a`
//! moved them here. Three things the move changed and no body else: the parse
//! helper is [`crate::omv_uuid_parsed`], the name the same split carries on
//! main where this row called it `omv_uuid_try`; the eight handlers are
//! `pub(super)`, the visibility a private method of `crate::frame` had; and
//! the removal's gate test moved to the generated arm, which runs the pin's
//! bare `OsslCheck()` for every `ossl`-table scene marker (Q530's shape), the
//! seven getters carrying `gate=none` because the pin gates none of them.
//! [docs/found/Q536.md](../../../../docs/found/Q536.md) records the round.

use super::*;

impl Scene {
    // The link inventory row (Q536). The pin's eight bodies are the contract,
    // each cited at its line in `LSLSystemAPI.cs` at Pin10:
    // `osGetLinkInventoryName` 14268-14273, `osGetLinkInventoryDesc` 14275,
    // `osGetLinkInventoryKey` 14277-14283, `osGetLinkInventoryKeys`
    // 14285-14293, `osGetLinkInventoryItemKey` 14295-14299,
    // `osGetLinkInventoryItemKeys` 14301-14309, `osGetLinkInventoryNames`
    // 14311-14319 and `osRemoveLinkInventory` 12177-12185. The helpers they
    // share are cited at theirs: `OsslSingleLinkPart` 12599-12605 over
    // `GetLinkParts` 7050-7080, `OsslFullPerm` 13949-13950 and
    // `OsslItemByNameOrId` 13951-13955.
    //
    // The two key getters answer `SceneValue::Key`, the engine's UUID
    // userdata, because the pin declares their return type `Key`
    // (`Types/Defaults.cs` 6639-6645 and 6653-6659 at Pin10) and a UUID-shaped
    // string reports `TYPE_KEY` on the pin's side too (`LSLSystemAPI.cs`
    // 16127-16130). The engine reads a key back as its dashed text
    // (`lsl_tostring_uuid`, llsl.cpp 1087-1108 at SLua a02d459a) and compares
    // one to a string by that text — the SVC-1770 case in
    // `Tailslide/tests/scripts/lsl_conformance2.lsl` 271 — so a script's
    // `k == "<uuid>"`, `(string)k` and `k == NULL_KEY` answer as they do on
    // the pin, the nil id interning to the same userdata `NULL_KEY` holds.
    //
    // The two key lists answer `ListValue::Key` and the name list
    // `ListValue::Text`. The pin's lists hold each id's `ToString()` and each
    // name as a C# string (`LSLSystemAPI.cs` 14291, 14307, 14317), and its
    // `llGetListEntryType` reports a string that parses as a UUID as the key
    // type (16119-16134, whose comment at 16127-16128 says so); Ferroan's
    // script thread answers that call from the engine's own builtin, which
    // reads the element's stored type instead, so the id elements go across
    // as keys and the engine stores what the pin's query reports. Each of the
    // three handlers cites the measurement beside its own kind.
    //
    // The item order is the stored order. The pin enumerates a
    // `Dictionary<UUID, TaskInventoryItem>`'s values
    // (`SceneObjectPartInventory.cs` 1921-1928 at Pin10) and matches a name
    // with an ordinal first match over the same enumeration (1158-1170);
    // Ferroan keeps [`crate::objects::ObjectPart::items`] in the order its
    // store and its rezzes put them, and the recording fixes what the pin's
    // enumeration answers for the recorded set.
    //
    // The type filter reads the item's **asset** type, `asset_type`, and not the
    // inventory type stored beside it. The pin's four bodies compare
    // `item.Type` — `LSLSystemAPI.cs` 14281, 14291, 14307 and 14317 at Pin10 —
    // and `TaskInventoryItem.Type` and `InvType` are two fields
    // (`TaskInventoryItem.cs` 105-106 at Pin10), not one number seen twice:
    // `SLUtil.cs` 127 maps `AssetType.Gesture` onto `InventoryType.Gesture`,
    // 126 maps `AssetType.Animation` onto `InventoryType.Animation` and 119 maps
    // `AssetType.Clothing` onto `InventoryType.Wearable`, and the three mappings
    // are onto different numbers (21 and 20, 20 and 19, 5 and 18 — the last two
    // pairs read off the pin's own `CofWearableRemovalTests.cs` 29, which names
    // `InvWearable` 18 and `InvGesture` 20, and off the enum the harness builds
    // against). A script's `INVENTORY_*` constants are the **asset**-type
    // numbers (`DefaultConstants.cs` 191-202 and `LSL_Constants.cs` 212-223,
    // where `INVENTORY_GESTURE` is 21 and `INVENTORY_ANIMATION` is 20), so a
    // script asking with the constant of its item's asset type matches on the
    // pin and a comparison reading the inventory type column matches a different
    // item — or none. The recording holds that item: its gesture carries
    // `type 21 invtype 20`, and the read section asks all four filters with both
    // `INVENTORY_GESTURE` and `INVENTORY_ANIMATION`, the pin answering the first
    // with a hit and the second with a miss, and a comparison reading the
    // inventory type column answering the reverse of both.

    /// One integer slot of a scene call's arguments.
    ///
    /// **The index is into this kind's own vector, not into the marker's
    /// `args`.** The block carries one vector per kind and the marker's letters
    /// say which kinds a call has and in what order each kind's appear, so a
    /// binding marked `args=ik` has its integer at `ints[0]` and its key at
    /// `texts[0]` — reading the key at `texts[1]`, its position in the marker,
    /// is past the vector and answers `None`. Each kind's slots run in the
    /// order the marker lists them: `args=isi` is `ints[0]`, `texts[0]` and
    /// `ints[1]`. The generated arm checked the marker's counts before the
    /// bridge ran, so a call short of one is a shape that check cannot produce;
    /// the refusal names the mismatch instead of reading past the array.
    fn scene_int_arg(call: &SceneCall, index: usize) -> Option<i32> {
        call.args.ints.get(index).copied()
    }

    /// One text slot of a scene call's arguments, as the bytes the script
    /// passed — indexed into `texts` alone, by the same rule
    /// [`Self::scene_int_arg`] states. A key-declared argument crosses the
    /// bridge as its text too (`scene_key`, bounded by `script.scene-key-bytes`),
    /// so both slots read the same way.
    fn scene_text_arg(call: &SceneCall, index: usize) -> Option<&[u8]> {
        call.args.texts.get(index).map(Vec::as_slice)
    }

    /// The answer for an argument shape the generated arm's count check cannot
    /// produce: an internal mismatch, refused rather than guessed at.
    fn scene_arg_mismatch(what: &str) -> SceneAnswer {
        SceneAnswer::Failed(format!("a scene call arrived without {what}").into())
    }

    /// The prim a getter reads: the calling part, then the one its link number
    /// selects. `None` is the pin's null host — a gone calling part, or a
    /// number that selects nothing — and each getter answers what its own body
    /// answers for one.
    fn scene_inventory_host(
        &self,
        call: &SceneCall,
        link: i32,
    ) -> Option<Arc<crate::objects::ObjectPart>> {
        let host = self.scene_owner_local(&call.owner)?;
        let part = self.scene_link_part(host, link)?;
        Some(self.objects.view(part)?.part)
    }

    /// `OsslSingleLinkPart` (`LSLSystemAPI.cs` 12599-12605 at Pin10): the one
    /// prim a link number selects. The gone host — a calling part with no live
    /// group, the pin's `m_host?.ParentGroup == null` or an `IsDeleted` one —
    /// answers `None` for every number. `LINK_SET`, `LINK_ALL_OTHERS` and
    /// `LINK_ALL_CHILDREN` select several prims, which this single-part rule
    /// refuses; `LINK_THIS` is the host itself; `0` and `LINK_ROOT` are the
    /// group's root; a number in `[2, PrimCount]` is the first part carrying
    /// it (`GetLinkParts` 7069-7077 over `GetLinkNumPart`,
    /// `SceneObjectGroup.cs` 4192-4216 at Pin10); and any other number — an
    /// unknown negative, one past the last prim — selects nothing.
    fn scene_link_part(&self, host: u32, link: i32) -> Option<u32> {
        // The engine's own numbers (`builtins.txt` 923-927 at SLua a02d459a),
        // which are the pin's link constants.
        const LINK_ALL_CHILDREN: i32 = -3;
        const LINK_ALL_OTHERS: i32 = -2;
        const LINK_ROOT: i32 = 1;
        const LINK_SET: i32 = -1;
        const LINK_THIS: i32 = -4;
        // The host first: a hidden or removed part is the null host, and every
        // number then answers nothing.
        self.objects.view(host)?;
        let part = match link {
            LINK_SET | LINK_ALL_OTHERS | LINK_ALL_CHILDREN => return None,
            LINK_THIS => host,
            0 | LINK_ROOT => self.objects.root_local(host)?,
            number if number >= 2 => {
                // `PrimCount` is the group's part count
                // (`SceneObjectGroup.cs` 620-624 at Pin10), and a number past
                // the last prim selects nothing (7070).
                let group = self.objects.group_local_ids(host)?;
                if number > group.len() as i32 {
                    return None;
                }
                group.into_iter().find(|id| {
                    self.objects
                        .view(*id)
                        .is_some_and(|view| view.part.link_num == number)
                })?
            }
            _ => return None,
        };
        self.objects.view(part).is_some().then_some(part)
    }

    /// `TaskInventory.GetInventoryItem(ReadOnlySpan<char> name)`
    /// (`SceneObjectPartInventory.cs` 1158-1172 at Pin10): the first item
    /// whose name equals the text, ordinal, over the dictionary's values — the
    /// stored order `ObjectPart::items` keeps.
    pub(super) fn scene_item_by_name<'a>(
        part: &'a crate::objects::ObjectPart,
        name: &[u8],
    ) -> Option<&'a crate::objects::InventoryItem> {
        part.items.iter().find(|item| item.name.as_bytes() == name)
    }

    /// `TaskInventory.GetInventoryItem(UUID itemId)`
    /// (`SceneObjectPartInventory.cs` 1149-1156 at Pin10): the item carrying
    /// that id. The pin reads a dictionary and this scans; ids are unique on a
    /// part, so both answer the same item or neither.
    fn scene_item_by_id(
        part: &crate::objects::ObjectPart,
        item_id: Uuid,
    ) -> Option<&crate::objects::InventoryItem> {
        part.items.iter().find(|item| item.item_id == item_id)
    }

    /// `OsslFullPerm` (`LSLSystemAPI.cs` 13949-13950 at Pin10): copy, transfer
    /// and modify all set on the item's current permissions. The pin's mask is
    /// those three bits and no others, so `PERM_ALL_EFFECTIVE`'s export and
    /// move bits do not serve here.
    fn scene_item_full_perm(item: &crate::objects::InventoryItem) -> bool {
        use ferroan_types::{PERM_COPY, PERM_MODIFY, PERM_TRANSFER};
        const FULL: u32 = PERM_COPY | PERM_TRANSFER | PERM_MODIFY;
        item.current_permissions & FULL == FULL
    }

    /// `UUID.Zero.ToString()` (`LSLSystemAPI.cs` 14281 and 14298 at Pin10):
    /// the miss the two key getters answer, the nil id in OpenMetaverse's
    /// dashed lowercase form — the text `omv_uuid`'s parse accepts back, and
    /// the text the engine interns to the userdata `NULL_KEY` holds.
    fn scene_zero_key() -> Vec<u8> {
        Uuid::nil().to_string().into_bytes()
    }

    /// `osGetLinkInventoryName` (`LSLSystemAPI.cs` 14268-14273 at Pin10): the
    /// name of the item whose **id** the text parses as, and the empty text
    /// for a gone part, a text that does not parse, or no such item. There is
    /// no name fallback here, unlike `Desc`: a failing `UUID.TryParse` answers
    /// null, not a by-name lookup.
    pub(super) fn scene_os_get_link_inventory_name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(item_id) = Self::scene_text_arg(call, 0) else {
            return Self::scene_arg_mismatch("its item id");
        };
        let name = self.scene_inventory_host(call, link).and_then(|part| {
            let id = crate::omv_uuid_parsed(std::str::from_utf8(item_id).ok()?)?;
            Some(Self::scene_item_by_id(&part, id)?.name.as_bytes().to_vec())
        });
        SceneAnswer::Value(SceneValue::Text(name.unwrap_or_default()))
    }

    /// `osGetLinkInventoryDesc` (`LSLSystemAPI.cs` 14275 at Pin10) over
    /// `OsslItemByNameOrId` (13951-13955): the item's description, looked up
    /// by id when the text parses as one and by name when it does not, and the
    /// empty text for a gone part, an empty text or no such item. The pin's
    /// `string.IsNullOrEmpty` guard runs before the lookup, so an empty
    /// argument answers empty without touching the inventory.
    pub(super) fn scene_os_get_link_inventory_desc(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(name_or_id) = Self::scene_text_arg(call, 0) else {
            return Self::scene_arg_mismatch("its name or id");
        };
        let description = self.scene_inventory_host(call, link).and_then(|part| {
            let text = std::str::from_utf8(name_or_id).ok()?;
            if text.is_empty() {
                return None;
            }
            let item = match crate::omv_uuid_parsed(text) {
                Some(id) => Self::scene_item_by_id(&part, id)?,
                None => Self::scene_item_by_name(&part, name_or_id)?,
            };
            Some(item.description.as_bytes().to_vec())
        });
        SceneAnswer::Value(SceneValue::Text(description.unwrap_or_default()))
    }

    /// `osGetLinkInventoryKey` (`LSLSystemAPI.cs` 14277-14283 at Pin10): the
    /// **asset** id of the item of that name and type when the item carries
    /// full permission, and the nil id otherwise. The lookup is by name only —
    /// an id-shaped name is not parsed here — a type of -1 means any type and
    /// any other type is the item's **asset** type (14281), not the inventory
    /// type stored beside it, and a gone part takes the miss branch as
    /// `part?.Inventory` does.
    pub(super) fn scene_os_get_link_inventory_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(name) = Self::scene_text_arg(call, 0) else {
            return Self::scene_arg_mismatch("its name");
        };
        let Some(kind) = Self::scene_int_arg(call, 1) else {
            return Self::scene_arg_mismatch("its type");
        };
        let key = self.scene_inventory_host(call, link).and_then(|part| {
            let item = Self::scene_item_by_name(&part, name)?;
            // `(type != -1 && item.Type != type)` (14281): the asset type.
            if kind != -1 && item.asset_type != kind {
                return None;
            }
            if !Self::scene_item_full_perm(item) {
                return None;
            }
            Some(item.asset_id.to_string().into_bytes())
        });
        SceneAnswer::Value(SceneValue::Key(key.unwrap_or_else(Self::scene_zero_key)))
    }

    /// `osGetLinkInventoryKeys` (`LSLSystemAPI.cs` 14285-14293 at Pin10): the
    /// asset ids of every full-permission item of that type (-1 = any), in the
    /// inventory's order, and an empty list for a gone part.
    ///
    /// The elements are [`ListValue::Key`] and not text, and the recording is
    /// what fixes that. The pin's list holds each id's `ToString()` as a C#
    /// string (14291), and its `llGetListEntryType` (16119-16134) answers the
    /// type from the element's text: `if (v is string sv) return
    /// UUID.TryParse(sv, out _) ? TYPE_KEY : TYPE_STRING;`, with the comment
    /// at 16127-16128 saying "Keys are strings in Phlox's lists". Ferroan's
    /// script thread has no C# body behind that call — the engine's own
    /// builtin answers it, reading the element's stored type
    /// (`lll.cpp` 302-318 over `lua_lsl_type`; `llsl.h` 6-17 numbers
    /// `LST_STRING` 3 and `LST_KEY` 4) — so a text element answers 3 where
    /// the recording says 4. A key element goes across as the engine's UUID
    /// object (`executor.cpp`, `push_scene_element`'s `FERROAN_SCENE_KIND_KEY`
    /// arm, `luaSL_pushuuidlstring`), answers 4, and still dumps as the same
    /// dashed text the recording carries, because casting a key to a string
    /// renders the compressed bytes (`llsl.cpp` 480-499) — which is the arm
    /// `llDumpList2String` walks (`lsl_list_to_string`, 535-555).
    pub(super) fn scene_os_get_link_inventory_keys(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(kind) = Self::scene_int_arg(call, 1) else {
            return Self::scene_arg_mismatch("its type");
        };
        let keys = self.scene_inventory_host(call, link).map(|part| {
            part.items
                .iter()
                .filter(|item| {
                    // `(item.Type == type || type == -1)` (14291): the asset type,
                    // beside the permission test the pin pairs it with.
                    (item.asset_type == kind || kind == -1) && Self::scene_item_full_perm(item)
                })
                .map(|item| ListValue::Key(item.asset_id.to_string().into_bytes()))
                .collect()
        });
        SceneAnswer::Value(SceneValue::List(keys.unwrap_or_default()))
    }

    /// `osGetLinkInventoryItemKey` (`LSLSystemAPI.cs` 14295-14299 at Pin10):
    /// the item's **own** id when it carries full permission, and the nil id
    /// otherwise. No type argument, so every type qualifies, and the lookup is
    /// by name only.
    pub(super) fn scene_os_get_link_inventory_item_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(name) = Self::scene_text_arg(call, 0) else {
            return Self::scene_arg_mismatch("its name");
        };
        let key = self.scene_inventory_host(call, link).and_then(|part| {
            let item = Self::scene_item_by_name(&part, name)?;
            if !Self::scene_item_full_perm(item) {
                return None;
            }
            Some(item.item_id.to_string().into_bytes())
        });
        SceneAnswer::Value(SceneValue::Key(key.unwrap_or_else(Self::scene_zero_key)))
    }

    /// `osGetLinkInventoryItemKeys` (`LSLSystemAPI.cs` 14301-14309 at Pin10):
    /// the item ids of every full-permission item of that type (-1 = any), in
    /// the inventory's order, and an empty list for a gone part.
    ///
    /// The elements are [`ListValue::Key`] for the reason
    /// `scene_os_get_link_inventory_keys` carries above it. This list's own
    /// lines are the two dumps, `itemkeys-any` and `itemkeys-nc`, which the
    /// key element renders as the same dashed text a string element would;
    /// the recording asks no type of it, so `keytype` is the asset list's
    /// evidence and not this list's.
    pub(super) fn scene_os_get_link_inventory_item_keys(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(kind) = Self::scene_int_arg(call, 1) else {
            return Self::scene_arg_mismatch("its type");
        };
        let keys = self.scene_inventory_host(call, link).map(|part| {
            part.items
                .iter()
                .filter(|item| {
                    // `(item.Type == type || type == -1)` (14307): the asset type,
                    // beside the permission test the pin pairs it with.
                    (item.asset_type == kind || kind == -1) && Self::scene_item_full_perm(item)
                })
                .map(|item| ListValue::Key(item.item_id.to_string().into_bytes()))
                .collect()
        });
        SceneAnswer::Value(SceneValue::List(keys.unwrap_or_default()))
    }

    /// `osGetLinkInventoryNames` (`LSLSystemAPI.cs` 14311-14319 at Pin10): the
    /// name of every item of that type (-1 = any), in the inventory's order,
    /// and an empty list for a gone part. **No permission filter**: the pin's
    /// body tests the asset type alone (14317), unlike the row's two key lists,
    /// so a locked item's name is handed out while its key is not.
    ///
    /// The elements stay [`ListValue::Text`]. A name is a name: the pin appends
    /// `item.Name` (14317) to the same `LSLList` it appends ids to, and the two
    /// differ only in what a type query reads out of the element. A name that
    /// happened to parse as a UUID would report the key type on the pin's side
    /// and the string type on this one, and no line in the recording covers
    /// that — the four names here are `cfg`, `secret`, `rootnote` and
    /// `script1`.
    pub(super) fn scene_os_get_link_inventory_names(&self, call: &SceneCall) -> SceneAnswer {
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(kind) = Self::scene_int_arg(call, 1) else {
            return Self::scene_arg_mismatch("its type");
        };
        let names = self.scene_inventory_host(call, link).map(|part| {
            part.items
                .iter()
                .filter(|item| {
                    // `(item.Type == type || type == -1)` (14317): the asset type,
                    // and no permission test beside it.
                    item.asset_type == kind || kind == -1
                })
                .map(|item| ListValue::Text(item.name.as_bytes().to_vec()))
                .collect()
        });
        SceneAnswer::Value(SceneValue::List(names.unwrap_or_default()))
    }

    /// `osRemoveLinkInventory` (`LSLSystemAPI.cs` 12177-12185 at Pin10): the
    /// row's one write. The pin runs `OsslCheck()` first — the bare master
    /// switch, `OsslGate.cs` 115-119 at Pin10, no threat level and no function
    /// name — so a region with `AllowOSFunctions = false` stops the script with
    /// the pin's own text before the inventory is read. The generated arm runs
    /// that test for this marker and dies on its denial; the handler sees only
    /// the calls that passed. Then the prim the link
    /// number selects, then the item of that name, and the removal
    /// (`SceneObjectPartInventory.cs` 1472-1501). A gone part or a missing
    /// name removes nothing and answers nothing, as the pin's two `return`s
    /// do.
    ///
    /// The pin checks no permission and no self-item: upstream
    /// `OSSL_Api.cs` throws `ScriptDeleteException` when a script removes its
    /// own item, and the Phlox port this row follows does not — its own comment
    /// at 12176 calls the body "ungated upstream" — so a script removing its
    /// own item is answered as the port answers it, and the divergence is
    /// recorded in `docs/found/Q536.md`.
    ///
    /// The removal is offered as the pin's `ScheduleFullUpdate`
    /// (`SceneObjectPartInventory.cs` 1493) asks: a full update for the part.
    /// Ferroan sends no task inventory to a viewer, so the offer carries the
    /// part's other properties and no inventory block; the script's own view of
    /// the removal is what the recording reads.
    ///
    /// The same `RemoveInventoryItem` ends a `Control` record with the item
    /// (Q799's review FIX, the second round): the pin drops the item's script
    /// instance at 1482 and raises `TriggerRemoveScript` at 1497, so the words
    /// the instance carried (`LSLSystemAPI.cs` 3439-3440) end here, while the
    /// group stays in the region. `&mut self` is what lets the handler reach
    /// `Scene::retire_control_records`; nothing else in the body writes.
    pub(super) fn scene_os_remove_link_inventory(&mut self, call: &SceneCall) -> SceneAnswer {
        // The pin's `OsslCheck()` runs in the generated arm, before the block
        // is decoded or the frame is asked — every `ossl`-table scene marker's
        // master-switch test lives there (Q530's shape) — so a denied call
        // dies with the pin's own text and never reaches this handler. The
        // row's earlier round ran the same test here and answered
        // `SceneAnswer::Failed`; the merge onto origin/main moved it to the
        // arm, where the kill status carries the text, and this handler reads
        // no gate.
        let Some(link) = Self::scene_int_arg(call, 0) else {
            return Self::scene_arg_mismatch("its link number");
        };
        let Some(name) = Self::scene_text_arg(call, 0) else {
            return Self::scene_arg_mismatch("its name");
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(part) = self.scene_link_part(host, link) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(view) = self.objects.view(part) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(item) = Self::scene_item_by_name(&view.part, name) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let item_id = item.item_id;
        if self.objects.remove_inventory_item(part, item_id) {
            // The record ends with the item, not with the group (Q799's review
            // FIX, the second round): the pin's `m_scripts.Remove` (1482) and
            // its `TriggerRemoveScript` (1497) end the instance the
            // `Control` words live on, and this prim stays in the region, so
            // no group door will ever enumerate this item again.
            self.retire_control_records(&[item_id]);
            // The pin's `ScheduleFullUpdate` on the part whose inventory
            // changed (1494), which `offer_edit` hands the viewers in frame
            // order.
            self.offer_edit(&[Offer::Full(part)]);
        }
        SceneAnswer::Value(SceneValue::Void)
    }
}
