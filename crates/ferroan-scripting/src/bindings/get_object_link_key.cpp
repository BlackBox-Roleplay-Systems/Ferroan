// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetObjectLinkKey (Q495): a key and an integer, a key answer. The pin's
// body is `LSLSystemAPI.cs` 9419-9431 at Pin10 7dbaf74dd6 — `llGetLinkKey`'s
// rule over **any** object, not just this one: an unparseable or zero key, a
// key that names no part, and a part with no group each answer the zero key;
// link number 0 or 1 answers the addressed group's **root** part's UUID; and
// any other number answers `group.GetLinkNumPart(linknumber)`'s part when
// there is one. The key crosses through `scene_key` and the call's arena, as
// `llGetOwnerKey`'s does. The engine declares `key
// llGetObjectLinkKey( key object_id, integer link )` at `builtins.txt` 167 of
// secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread
// answers this call (D39).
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

// ferroan-binding id=49513 name=GET_OBJECT_LINK_KEY args=ki result=key lsl=GetObjectLinkKey cfn=ll_get_object_link_key tables=ll scene=read

int ll_get_object_link_key(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_GET_OBJECT_LINK_KEY, args);
    scene_arena_free(arena);
    return result;
}
