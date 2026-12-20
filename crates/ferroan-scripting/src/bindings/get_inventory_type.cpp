// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryType (Q447, the G6.1 inventory-getters row): one text
// argument, an integer answer. The pin's body is `LSLSystemAPI.cs`
// 5431-5438 at Pin10 7dbaf74dd6: the null host answers -1, and the walk over
// `m_host.TaskInventory` answers the first item whose `Name` is the argument
// — its `Type`, the asset type the LSL INVENTORY_* constants number
// (LSL_Constants.cs 212-225: TEXTURE 0, SOUND 1, LANDMARK 3, NOTECARD 7,
// SCRIPT 10, ANIMATION 20) — and -1 for a name the inventory does not hold.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and its item rows.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44705 name=GET_INVENTORY_TYPE args=s result=int lsl=GetInventoryType cfn=ll_get_inventory_type tables=ll scene=read

int ll_get_inventory_type(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_TYPE, args);
}