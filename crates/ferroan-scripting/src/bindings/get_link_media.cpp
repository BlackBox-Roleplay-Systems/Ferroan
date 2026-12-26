// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetLinkMedia (Q490, the P4.G10.4 prim media row): a link number, a face
// and the code list to answer, the list of answers. The pin's body is
// `LSLSystemAPI.cs` 14895-14901 at Pin10 7dbaf74dd6 — `ScriptSleep(1000)`,
// then `GetSingleLinkPart(link)` (7115-7124) over `GetLinkParts`
// (7050-7080), and the one part that selection holds takes the same
// `GetPrimMediaParams` the prim form runs (14917-14962). A selection that
// holds no prim, or holds more than one, answers an empty `LSLList` — the
// get's own miss, not the set's 1003. The frame thread answers this call
// (D39): the handler in crates/ferroan-scene/src/frame/scene_prim_media.rs
// resolves the selection through the stored scene's own `GetLinkParts` port
// and runs the same rule.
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

// ferroan-binding id=49003 name=GET_LINK_MEDIA args=iil result=list lsl=GetLinkMedia cfn=ll_get_link_media tables=ll scene=read

int ll_get_link_media(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    SceneArena *arena = scene_arena_new();
    scene_list(L, 3, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_LINK_MEDIA, args);
    scene_arena_free(arena);
    return result;
}