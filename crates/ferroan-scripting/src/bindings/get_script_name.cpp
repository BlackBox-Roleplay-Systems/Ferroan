// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetScriptName (Q495): no argument, a text answer. The pin's body is
// `LSLSystemAPI.cs` 1850 at Pin10 7dbaf74dd6, `GetInventorySelf()?.Name ??
// string.Empty`, and `GetInventorySelf` (527-555) reads the host's task
// inventory under `m_itemID` and answers the row only when
// `item.Type == 10` — the LSLText asset type — so the answer is the
// **inventory item's name**, not a file name, and a part with no such row
// answers the empty string. The engine declares `string
// llGetScriptName(  )` at `builtins.txt` 206 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this
// call (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding, and a scene binding's row edits no shared Rust
// file for its answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_identity_getters.rs (D39: the frame
// owns the scene state, and the script thread blocks for the answer).

// ferroan-binding id=49504 name=GET_SCRIPT_NAME args= result=text lsl=GetScriptName cfn=ll_get_script_name tables=ll scene=read

int ll_get_script_name(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SCRIPT_NAME, args);
}
