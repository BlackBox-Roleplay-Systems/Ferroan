// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinkParticleSystem (Q506, the G12.9 row's linkset particle write): one
// integer and one list argument, no answer. The pin's body (LSLSystemAPI.cs
// 9920-9924 at Pin10 7dbaf74dd6) runs `PrimParticleSystem` — the very body
// llParticleSystem carries (9961-10101) — for every part the link number
// selects (`GetLinkParts` 7050-7077: LINK_SET every prim, LINK_ALL_OTHERS
// every prim but the script's own, LINK_ALL_CHILDREN every prim but the root,
// LINK_THIS the script's own, 0 and LINK_ROOT the root, a positive number that
// part, and nothing for the rest). The frame thread answers and applies this
// call (D39): the handler in crates/ferroan-scene/src/frame.rs resolves the
// link number against the stored scene and runs those rules per part.
//
// The list rides the per-call arena registry Q505 settled (D181's Notes, and
// the walk Q432c shipped ahead of its first runtime test): the trampoline's
// arena is the registered heap `SceneArena` — drained before every raise the
// shim controls and cleared at this entry, freed on the success path below.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_list, SceneArena, scene_arena_new, scene_arena_drain,
// scene_arena_free and scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50605 name=LINK_PARTICLE_SYSTEM args=il result=void lsl=LinkParticleSystem cfn=ll_link_particle_system tables=ll scene=write

int ll_link_particle_system(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free.
    scene_arena_drain();
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    SceneArena *arena = scene_arena_new();
    scene_list(L, 2, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_LINK_PARTICLE_SYSTEM, args);
    // The success path: the frame has answered and the Rust side has read the
    // block, so the arena goes now, and the count reads back to its baseline.
    scene_arena_free(arena);
    return status;
}