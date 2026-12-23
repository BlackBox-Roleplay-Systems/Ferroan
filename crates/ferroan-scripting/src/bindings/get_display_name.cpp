// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetDisplayName (Q484a): one key, a text answer. The pin's body is
// `LSLSystemAPI.cs` 4880-4887 at Pin10 7dbaf74dd6: a key that does not parse,
// or that is the zero key, answers the empty string; a key that is not a
// presence in the region answers the empty string; else the region's
// `IDisplayNameModule` answers `GetDisplayName(key)` when it has one, and the
// presence's own `Name` (`ScenePresence.cs` 1200-1202) when it does not.
// Ferroan ports no display-name module — no row owns one, and the pin's is a
// three-line supply over `UserManagementModule.GetUserData`,
// `DisplayNameModule.cs` 92-102, enabled only by
// `[ClientStack.LindenCaps] Cap_SetDisplayName = localhost` (34-36) — so this
// binding answers the module-absent branch, the presence name, which is what
// question 8 of the stage-2 plan decides and what
// `docs/decisions/D-Q484a-the-display-name-answer-is-the-presence-name.md`
// records as the row's one divergence. The key crosses through `scene_key`,
// which stores its canonical UUID text in the call's own arena (executor.cpp
// 2775-2807), because `luaSL_checkuuid` answers a compressed key's 16 binary
// bytes and `strlen` would truncate them. The engine declares
// `string llGetDisplayName( key id )` at `builtins.txt` 113 of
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

// ferroan-binding id=48402 name=GET_DISPLAY_NAME args=k result=text lsl=GetDisplayName cfn=ll_get_display_name tables=ll scene=read

int ll_get_display_name(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_DISPLAY_NAME, args);
    scene_arena_free(arena);
    return result;
}