// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryDesc (Q536, the G19.2 Link inventory row): one integer
// and one string argument, a text answer. The pin's body (LSLSystemAPI.cs
// 14275 at Pin10 7dbaf74dd6) answers through OsslItemByNameOrId
// (13951-13955): the link number resolves through OsslSingleLinkPart
// (12599-12605), an argument that parses as a UUID selects the item by id
// and any other non-empty argument selects the first item whose name equals
// it (StringComparison.Ordinal, SceneObjectPartInventory.cs 1158-1171), and
// the found item's description answers — the empty string when the part is
// gone, the argument is empty or nothing is found. The frame thread answers
// this call (D39) through the handler in
// crates/ferroan-scene/src/frame.rs.
//
// The string argument crosses through the pure path's reader (the scene
// bridge's own reading, the comment above `scene_key` in executor.cpp: the
// text and integer readers are the pure path's, the same chunk cap and the
// same refusal shape), bounded at script.chunk-bytes before the boundary
// copies it. The signature is `VarType.Integer, VarType.String` named
// `linkNumber`, `itemNameorid` (Defaults.cs 6633-6639, TableIndex 934).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// pure_int, pure_string and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this binding;
// the answer is the frame's handler, and the `ossl` table's scene
// registration is the call-site tie the generated test holds.

// ferroan-binding id=53601 name=OS_GET_LINK_INVENTORY_DESC args=is result=text lsl=osGetLinkInventoryDesc cfn=os_get_link_inventory_desc tables=ossl scene=read

int os_get_link_inventory_desc(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    size_t name_len = 0;
    args.text[0] = pure_string(L, 2, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_DESC, args);
}
