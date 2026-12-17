// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryPermMask (Q447, the G6.1 inventory-getters row): one text
// and one integer argument, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 5495-5516 at Pin10 7dbaf74dd6: the null host answers -1,
// and a name the part's task inventory holds answers the item's permission
// word the mask index names — 0 BasePermissions, 1 CurrentPermissions,
// 2 GroupPermissions, 3 EveryonePermissions, 4 NextPermissions, each cast to
// an int — while a mask index outside 0..4 and a missing name both fall out
// of the walk to the body's -1. Those are the item's five fields, not an
// aggregate; the row's "each mask" records all five over one item whose five
// words differ, and the cast is the pin's `(int)`, which wraps past 2^31 the
// way Ferroan's `as i32` does.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and its item rows.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and
// a scene binding's row edits no shared Rust file for its answer: the answer
// is the frame's handler.

// ferroan-binding id=44703 name=GET_INVENTORY_PERM_MASK args=si result=int lsl=GetInventoryPermMask cfn=ll_get_inventory_perm_mask tables=ll scene=read

int ll_get_inventory_perm_mask(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_PERM_MASK, args);
}