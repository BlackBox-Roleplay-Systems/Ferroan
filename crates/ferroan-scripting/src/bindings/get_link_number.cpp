// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetLinkNumber (Q495): no argument, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 1848 at Pin10 7dbaf74dd6,
// `m_host?.ParentGroup != null && m_host.ParentGroup.PrimCount > 1 ?
// m_host.LinkNum : 0` — so an unlinked prim answers 0 whatever LinkNum it
// kept, as the comment at 1847 says, and the engine declares
// `integer llGetLinkNumber(  )` at `builtins.txt` 143 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this
// call (D39); the handler is in
// crates/ferroan-scene/src/frame/scene_identity_getters.rs.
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

// ferroan-binding id=49501 name=GET_LINK_NUMBER args= result=int lsl=GetLinkNumber cfn=ll_get_link_number tables=ll scene=read

int ll_get_link_number(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_NUMBER, args);
}
