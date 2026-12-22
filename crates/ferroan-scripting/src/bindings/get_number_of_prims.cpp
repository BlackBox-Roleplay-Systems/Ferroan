// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetNumberOfPrims (Q495): no argument, an integer answer. The pin's body
// is `LSLSystemAPI.cs` 1842-1846 at Pin10 7dbaf74dd6 — Halcyon's
// `LinkCount`, the prims **plus the avatars seated on them**:
// `group == null ? 1 : group.PrimCount + group.GetSittingAvatarsCount()`.
// `GetSittingAvatarsCount` (SceneObjectGroup.cs 6777-6781) is the length of
// the group's own sitting list, so a two-prim linkset with one sitter
// answers 3. The engine declares `integer llGetNumberOfPrims(  )` at
// `builtins.txt` 162 of secondlife/slua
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

// ferroan-binding id=49511 name=GET_NUMBER_OF_PRIMS args= result=int lsl=GetNumberOfPrims cfn=ll_get_number_of_prims tables=ll scene=read

int ll_get_number_of_prims(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_NUMBER_OF_PRIMS, args);
}
