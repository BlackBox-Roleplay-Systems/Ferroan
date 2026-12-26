// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetLinkKey (Q495): one integer, a key answer. The pin's body is
// `LSLSystemAPI.cs` 9407-9417 at Pin10 7dbaf74dd6: a gone host or a gone
// group answers the zero key; otherwise the link number's prims —
// `GetLinkParts(linknumber).Take(2)` — and its seated avatars
// (`GetLinkSitters`, 7090-7112) are counted together, and the answer is the
// one selection's key only when the two counts add up to exactly one, a
// prim's UUID when the selection is one prim and a sitter's UUID when it is
// one avatar. A gone host's empty selection answers the zero key through the
// same count test. The engine declares `key llGetLinkKey( integer link )` at
// `builtins.txt` 140 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this
// call (D39).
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

// ferroan-binding id=49502 name=GET_LINK_KEY args=i result=key lsl=GetLinkKey cfn=ll_get_link_key tables=ll scene=read

int ll_get_link_key(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_KEY, args);
}
