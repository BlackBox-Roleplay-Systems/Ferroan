// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryNumber (Q447, the G6.1 inventory-getters row): one integer
// argument, an integer answer. The pin's body is `LSLSystemAPI.cs`
// 5364-5372 at Pin10 7dbaf74dd6: the null host answers 0, and the count
// walks `m_host.TaskInventory` under `InventoryLock.Read` counting the items
// whose `Type` is the argument, `type == -1` (INVENTORY_ALL, the same value
// as INVENTORY_NONE, LSL_Constants.cs 212-213) counting every item.
// `TaskInventoryItem.Type` is the asset type (AddScript sets
// `(int)AssetType.LSLText`, TaskInventoryHelpers.cs), which the frame's
// handler reads off the stored part's item as `asset_type`.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and counts its items.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44700 name=GET_INVENTORY_NUMBER args=i result=int lsl=GetInventoryNumber cfn=ll_get_inventory_number tables=ll scene=read

int ll_get_inventory_number(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_NUMBER, args);
}