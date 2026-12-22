// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetKey (Q495, the G12.1 identity row's prim key): no argument, a key
// answer. The pin's body is `LSLSystemAPI.cs` 1792 at Pin10 7dbaf74dd6,
// `m_host?.UUID.ToString() ?? UUID.Zero.ToString()`, and the engine's own
// declaration is `builtins.txt` 138 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1 (`key llGetKey(  )`). The frame
// thread answers this call: the handler resolves the calling part and answers
// its UUID, or the zero key for a gone host, in the pin's .NET "D" spelling.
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

// ferroan-binding id=49500 name=GET_KEY args= result=key lsl=GetKey cfn=ll_get_key tables=ll scene=read

int ll_get_key(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_KEY, args);
}
