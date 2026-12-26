// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetObjectDesc (Q495): one string, no answer. The pin's body is
// `LSLSystemAPI.cs` 1807-1813 at Pin10 7dbaf74dd6, the name setter's shape
// with the description: a gone host returns; else
// `m_host.Description = CapPrimDesc(name)`, `HasGroupChanged = true` and
// `SendPropertiesToAllClients()`. `CapPrimDesc` (1832-1840) counts **UTF-8
// bytes**, returns the string untouched at 127 or fewer, and above that
// walks `cut` back from 127 over every continuation byte (`(utf8[cut] &
// 0xC0) == 0x80`) so a split character drops whole. `SceneObjectPart
// .Description`'s setter (SceneObjectPart.cs 1156-1157) then stores
// `osUTF8(value, 127)`, null for the empty string. The engine declares `void
// llSetObjectDesc( string description )` at `builtins.txt` 441 of
// secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread
// applies this write in frame order (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_arena_drain, scene_arena_new,
// scene_arena_free, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its
// answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_identity_getters.rs (D39: the frame
// owns the scene state, and the script thread blocks for the answer).

// ferroan-binding id=49509 name=SET_OBJECT_DESC args=s result=void lsl=SetObjectDesc cfn=ll_set_object_desc tables=ll scene=write

int ll_set_object_desc(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_OBJECT_DESC, args);
}
