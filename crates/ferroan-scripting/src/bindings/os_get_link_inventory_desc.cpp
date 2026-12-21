// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryDesc (Q536, the G19.2 Link inventory row): one integer
// and one string argument, a text answer. The pin's body (LSLSystemAPI.cs
// 14275 at Pin10 7dbaf74dd6) answers through OsslItemByNameOrId
// (13951-13955): the link number resolves through OsslSingleLinkPart
// (12599-12605), an argument that parses as a UUID selects the item by id
// and any other non-empty argument selects the first item whose name equals
// it (StringComparison.Ordinal, SceneObjectPartInventory.cs 1158-1172), and
// the found item's description answers — the empty string when the part is
// gone, the argument is empty or nothing is found. The frame thread answers
// this call (D39) through the handler in
// crates/ferroan-scene/src/frame/scene_link_inventory.rs.
//
// The string argument crosses through the scene bridge's own text filler
// (`scene_text` in executor.cpp, the pair Q535's inventory getters filled
// their slots through), which reads the pure path's `pure_string` — the same
// chunk cap and the same refusal shape — bounded at script.chunk-bytes
// before the boundary copies it. The signature is
// `VarType.Integer, VarType.String` named `linkNumber`, `itemNameorid`
// (Defaults.cs 6632-6638, TableIndex 934).
//
// The marker carries `gate=none`: the pin gates none of the row's seven
// getters. `osGetLinkInventoryName` 14268-14273, `Desc` 14275, `Key`
// 14277-14283, `Keys` 14285-14293, `ItemKey` 14295-14299, `ItemKeys`
// 14301-14309 and `Names` 14311-14319 at Pin10 carry no `OsslCheck()`
// line, and the removal's 12177-12185 carries one at 12179, so the
// generator must not put the bare master-switch test in front of this arm
// the way it does every other `ossl`-table scene marker (Q530's shape):
// under `AllowOSFunctions = false` the pin answers this getter, and this
// row's recording is the pin's side of that stance
// (`fixtures/script-oracle/linkinventory.txt`'s `disabled` section says the
// three getter answers before the removal stops the script).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// scene_int, scene_text and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this binding;
// the answer is the frame's handler, and the `ossl` table's scene
// registration is the call-site tie the generated test holds.

// ferroan-binding id=53601 name=OS_GET_LINK_INVENTORY_DESC args=is result=text lsl=osGetLinkInventoryDesc cfn=os_get_link_inventory_desc tables=ossl scene=read gate=none

int os_get_link_inventory_desc(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_text(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_DESC, args);
}
