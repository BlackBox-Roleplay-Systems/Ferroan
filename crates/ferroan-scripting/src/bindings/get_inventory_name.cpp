// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryName (Q447, the G6.1 inventory-getters row): two integer
// arguments, a text answer. The pin's body is `LSLSystemAPI.cs` 5373-5377 at
// Pin10 7dbaf74dd6: the null host answers the empty string, and the answer
// is `InventoryNameAt(new[] { m_host }, type, number)` (5426-5430) — the
// names of `type` (-1 any) in the part's own task inventory, sorted into the
// LSL order by `SortedInventoryNames` (5412-5425) through Halcyon's
// `InvNameComparer` (5385-5409, the OrderLSL order the row's "by type and
// index" depends on), then `number >= 0 && number < names.Count ?
// names[number] : string.Empty`. The comparer is the port the frame's
// handler runs (`crates/ferroan-scene/src/inventory_order.rs`); a name
// index past the end answers the empty string, as the pin's does.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and sorts its item names.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44701 name=GET_INVENTORY_NAME args=ii result=text lsl=GetInventoryName cfn=ll_get_inventory_name tables=ll scene=read

int ll_get_inventory_name(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_NAME, args);
}