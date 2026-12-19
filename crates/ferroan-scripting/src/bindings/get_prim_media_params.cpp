// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPrimMediaParams (Q490, the P4.G10.4 prim media row): a face and the
// code list to answer, the list of answers. The pin's body is
// `LSLSystemAPI.cs` 14890-14894 at Pin10 7dbaf74dd6 — `ScriptSleep(1000)`
// then `GetPrimMediaParams(m_host, face, parms)`, the helper at
// 14917-14962. It answers one value per code the list carries, in the
// list's own order, and three shapes answer an empty list instead: a face
// outside `[0, GetNumberOfSides())`, a face whose entry is null, and any
// code the switch does not carry — the `default` arm throws the whole answer
// away, so one unknown code among ten empties all ten. `PRIM_MEDIA_*` is
// `SlConst.cs` 249-263. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame/scene_prim_media.rs reads the
// stored entry and runs that rule.
//
// The list argument is the shim's walk through a script (D181's Notes): the
// trampoline drains the per-call arena registry at its entry and frees its
// own arena after the answer, so an engine reader's raise cannot leave a dead
// vector behind. A list answer crosses the boundary the same way, charged
// against `script.scene-list-bytes` and `script.scene-list-depth`
// (docs/LIMITS.md) by the encoder both ends share.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_int, scene_list,
// scene_invoke, the arena registry and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=49002 name=GET_PRIM_MEDIA_PARAMS args=il result=list lsl=GetPrimMediaParams cfn=ll_get_prim_media_params tables=ll scene=read

int ll_get_prim_media_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    SceneArena *arena = scene_arena_new();
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_PRIM_MEDIA_PARAMS, args);
    scene_arena_free(arena);
    return result;
}