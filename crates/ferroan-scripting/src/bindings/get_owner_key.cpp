// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetOwnerKey (Q495): one key, a key answer. The pin's body is
// `LSLSystemAPI.cs` 4295-4304 at Pin10 7dbaf74dd6: an unparseable key
// answers the zero key; a key that is a part answers that part's `OwnerID`;
// a key that is a presence answers **the key itself**, avatars owning
// themselves; and a key that is neither answers `id` — the string the call
// carried, not the parsed key, as the 4300 comment says. The key crosses
// through `scene_key`, which stores its canonical UUID text in the call's own
// arena (executor.cpp 2700-2740), because `luaSL_checkuuid` answers a
// compressed key's 16 binary bytes and `strlen` would truncate them. The
// engine declares `key llGetOwnerKey( key id )` at `builtins.txt` 174 of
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

// ferroan-binding id=49505 name=GET_OWNER_KEY args=k result=key lsl=GetOwnerKey cfn=ll_get_owner_key tables=ll scene=read

int ll_get_owner_key(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_OWNER_KEY, args);
    scene_arena_free(arena);
    return result;
}
