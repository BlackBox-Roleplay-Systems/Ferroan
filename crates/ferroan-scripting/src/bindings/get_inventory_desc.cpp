// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryDesc (Q447, the G6.1 inventory-getters row): one text
// argument, a text answer. The pin's body is `LSLSystemAPI.cs` 5472-5480 at
// Pin10 7dbaf74dd6: the null host answers the empty string without a shout, a
// name the part's task inventory holds answers `item.Description ??
// string.Empty`, and a missing name runs the plain `ShoutError("No item named
// '" + item + "'")` (658-662, the shout on DEBUG_CHANNEL with no ChatSleep —
// the body reaches ShoutError, not ScriptShoutError) and answers the empty
// string.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and its item rows, and answers the miss with the shout the pin's runs
// (`SceneAnswer::ValueDelayed`, the Q375 notecard's shape, no pause).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44706 name=GET_INVENTORY_DESC args=s result=text lsl=GetInventoryDesc cfn=ll_get_inventory_desc tables=ll scene=read

int ll_get_inventory_desc(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_DESC, args);
}