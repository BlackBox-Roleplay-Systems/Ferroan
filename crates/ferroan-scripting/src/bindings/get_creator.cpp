// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCreator (Q495): no argument, a key answer. The pin's body is
// `LSLSystemAPI.cs` 1794 at Pin10 7dbaf74dd6, `m_host?.CreatorID.ToString()
// ?? UUID.Zero.ToString()`. `CreatorID` is a public property
// (SceneObjectPart.cs 567) and the part constructor sets
// `RezzerID = LastOwnerID = CreatorID = OwnerID = ownerID` at 486, so a part
// nobody transferred answers its owner and a transferred one answers the
// creator it was rezzy with. The engine declares `key llGetCreator(  )` at
// `builtins.txt` 109 of secondlife/slua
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

// ferroan-binding id=49510 name=GET_CREATOR args= result=key lsl=GetCreator cfn=ll_get_creator tables=ll scene=read

int ll_get_creator(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CREATOR, args);
}
