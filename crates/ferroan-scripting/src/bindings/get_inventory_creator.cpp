// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetInventoryCreator (Q447, the G6.1 inventory-getters row): one text
// argument, a key answer. The pin's body is `LSLSystemAPI.cs` 5461-5471 at
// Pin10 7dbaf74dd6 and the signature table answers a key for it
// (Defaults.cs 2043-2049, `ReturnType = VarType.Key`): the null host answers
// `UUID.Zero.ToString()` without a shout, a name the part's task inventory
// holds answers `item.CreatorID.ToString()`, and a missing name runs
// `ScriptShoutError("No item named '" + item + "'")` (269-273: the shout on
// DEBUG_CHANNEL through ShoutError 658-662, then the 15 ms ChatSleep 258-261
// under the chat throttle) and answers the empty string — not NULL_KEY, the
// body's own `string.Empty`. The stored part's creator text is the
// `CreatorIdentification` form the pin's CreatorID property parses, so the
// handler answers the parsed id's canonical text, as `CreatorID.ToString()`
// does.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part the script belongs
// to and its item rows, and answers the miss with the shout and the pause the
// pin's runs (`SceneAnswer::ValueDelayed`, the Q375 notecard's shape).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44704 name=GET_INVENTORY_CREATOR args=s result=key lsl=GetInventoryCreator cfn=ll_get_inventory_creator tables=ll scene=read

int ll_get_inventory_creator(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_INVENTORY_CREATOR, args);
}