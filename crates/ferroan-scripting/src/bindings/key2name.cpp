// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llKey2Name (Q484a): one key, a text answer. The pin's body is
// `LSLSystemAPI.cs` 4305-4318 at Pin10 7dbaf74dd6: a key that does not parse,
// or that is the zero key, answers the empty string; a key that is a presence
// in the region answers that presence's `Name`
// (`ScenePresence.cs` 1200-1202, the client's first and last); else a key that
// is a part answers that part's `Name` (`SceneObjectPart.cs` 692-698), any
// part root or child, since `SceneGraph.GetSceneObjectPart` resolves through
// the scene-wide part map (`SceneGraph.cs` 1316-1335); else the empty string.
// The key crosses through `scene_key`, which stores its canonical UUID text in
// the call's own arena (executor.cpp 2775-2807), because `luaSL_checkuuid`
// answers a compressed key's 16 binary bytes and `strlen` would truncate them.
// The engine declares `string llKey2Name( key id )` at `builtins.txt` 254 of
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
// crates/ferroan-scene/src/frame/scene_name_facts.rs (D39: the frame owns the
// scene state, and the script thread blocks for the answer).

// ferroan-binding id=48400 name=KEY2NAME args=k result=text lsl=Key2Name cfn=ll_key2_name tables=ll scene=read

int ll_key2_name(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_KEY2NAME, args);
    scene_arena_free(arena);
    return result;
}