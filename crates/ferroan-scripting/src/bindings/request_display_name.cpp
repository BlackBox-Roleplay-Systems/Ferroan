// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestDisplayName (Q484b): one key, a key answer, and a body that is one
// line. The pin's `LSLSystemAPI.cs` 4889-4892 at Pin10 7dbaf74dd6 is
// `llRequestUsername(id)` and nothing else, so every rule this name answers —
// the query id, the 100 ms at 4905, the presence leg at 4910-4913, the account
// leg at 4927 and the owed silence at 4924-4925 — is `request_username.cpp`'s
// and is not restated here. What the two differ on is only what they are
// *asked* for: the display name the wiki page
// (https://wiki.secondlife.com/wiki/LlRequestDisplayName) promises, which at
// this pin is the account's first and last name exactly as the user name is,
// the grid's display-name module being the one thing that could part them and
// that Ferroan ports nowhere (D-Q484a records the getter's half of that).
//
// The key crosses through `scene_key`, which stores its canonical UUID text in
// the call's own arena (executor.cpp 2775-2807), for the reason
// `request_username.cpp` names. The engine declares
// `key llRequestDisplayName( key id )` at `builtins.txt` 363 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this call
// (D39).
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
// crates/ferroan-scene/src/frame/scene_name_requests.rs (D39: the frame owns
// the scene state, and the script thread blocks for the answer).

// ferroan-binding id=48404 name=REQUEST_DISPLAY_NAME args=k result=key lsl=RequestDisplayName cfn=ll_request_display_name tables=ll,llcompat scene=read

int ll_request_display_name(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_REQUEST_DISPLAY_NAME, args);
    scene_arena_free(arena);
    return result;
}