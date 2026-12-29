// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwIsPlusUser (Q562, P4.G27.6 Agent queries): a key and an integer. The pin's
// body is `LSLSystemAPI.cs` 5067 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a — one line,
// `public int iwIsPlusUser(string id) { return 0; /* InWorldz-specific, not
// applicable */ }` — which reads no scene state, no account and no presence,
// and answers 0 for every key. The shim is inline (`SyscallShim.cs`
// 5851-5858): the key pops as text and the answer crosses back through
// `ConvToLSLType`. `Defaults.cs` 3500 declares `integer iwIsPlusUser( key id )`
// with `TableIndex = 496`, the number `SyscallShim.cs` 585's own comment
// carries.
//
// The call is a scene binding and not a pure one because the `iw` table has no
// generated pure registration: `executor.cpp` calls `register_scene(L, "iw")`
// and no `register_pure(L, "iw")`, so every one of the 18 `iw` markers already
// on main carries `scene=read` or `scene=write` and none is pure. The
// constant answers 0 in the frame's handler for the same reason the row's
// `llIsFriend` does — the stage-2 plan's module rule
// (PHASE4-FUNCTIONS-STAGE2.md 59) makes the pin's no-module answer the row's
// answer until a row supplies the module, and here the pin's own body is the
// no-module answer (crates/ferroan-scene/src/frame/
// scene_agent_information.rs 398-408). The observable result is the pin's on
// every path; the boundary crossing is the table's, not this row's choice.
//
// The key crosses as its text under `script.scene-key-bytes`
// (`docs/LIMITS.md`), a compressed key rendered to the canonical 36-character
// form. The handler reads no scene state for it, so an unparsable key, the
// zero key and a key the region holds all answer 0, exactly as the pin does.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, scene_key and scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=56204 name=IS_PLUS_USER args=k result=int lsl=iwIsPlusUser cfn=iw_is_plus_user tables=iw scene=read

int iw_is_plus_user(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_IS_PLUS_USER, args);
    scene_arena_free(arena);
    return result;
}