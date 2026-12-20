// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetPrimMediaParams (Q490, the P4.G10.4 prim media row): a face and the
// media rule list, an integer answer. The pin's body is
// `LSLSystemAPI.cs` 14878-14882 at Pin10 7dbaf74dd6 — `ScriptSleep(1000)`
// then `SetPrimMediaParams(m_host, face, parms)`, the helper at
// 14964-15022. The rules are `PRIM_MEDIA_*` codes (`SlConst.cs` 249-263)
// each followed by its value; a face outside `[0, GetNumberOfSides())`
// answers 1003, an unknown code answers 1000 with the entry left as the pin
// leaves it, and a completed walk stores the entry through
// `IMoapModule.SetMediaEntry` and answers 0. The walk is
// `while (i < rules.Length - 1)`, so a trailing code with no value is
// dropped and an empty list stores a default entry. The frame thread answers
// and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_prim_media.rs runs those rules and
// writes through the same `SetMediaEntry` door Q609's script write took.
//
// The list argument is the shim's walk through a script (D181's Notes), the
// shape Q505's `llSetLinkGLTFOverrides` first drove: the trampoline drains
// the per-call arena registry at its entry and frees its own arena after the
// answer, so an engine reader's raise cannot leave a dead vector behind.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_int, scene_list,
// scene_invoke, the arena registry and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=49000 name=SET_PRIM_MEDIA_PARAMS args=il result=int lsl=SetPrimMediaParams cfn=ll_set_prim_media_params tables=ll scene=write

int ll_set_prim_media_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    SceneArena *arena = scene_arena_new();
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_SET_PRIM_MEDIA_PARAMS, args);
    scene_arena_free(arena);
    return result;
}