// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryKey (Q447, the G6.1 inventory-getters row): one text
// argument, a key answer. The pin's body is `LSLSystemAPI.cs` 5446-5460 at
// Pin10 7dbaf74dd6 and the signature table answers a key for it
// (Defaults.cs 1252-1258, `ReturnType = VarType.Key`): the null host and a
// missing name answer `UUID.Zero.ToString()`, and a name the part's task
// inventory holds answers `IsMyScript(m_host, item) ? item.AssetID.ToString()
// : AssetKeyIfFullPerm(item.AssetID, item.CurrentPermissions)` (7207-7208) —
// the calling script's own item (Halcyon IsMyScript, 5443-5444: this part,
// the LSLText asset type, the item id the drive carries) gives its own asset
// key whatever its permissions, and any other item gives its asset key only
// when its CurrentPermissions carry copy, modify and transfer (IsFullPerm,
// 7193-7199, the 0xE000 bits), NULL_KEY for anything less. That is the row's
// "the key of an item the owner cannot copy".
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to, the item id the drive carries, and the part's item rows.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44702 name=GET_INVENTORY_KEY args=s result=key lsl=GetInventoryKey cfn=ll_get_inventory_key tables=ll scene=read

int ll_get_inventory_key(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_KEY, args);
}