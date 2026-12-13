// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llParticleSystem (Q506, the G12.9 row's particle write): one list argument,
// no answer. The pin's body is `PrimParticleSystem(m_host, rules)`
// (LSLSystemAPI.cs 9919 at Pin10 7dbaf74dd6): an empty list removes the part's
// particle system, a non-empty one builds the system from SL's defaults and
// applies every rule/value pair of the list in order — the rule id reads as an
// integer, the values through the pin's own conversions — sets the system's
// CRC to 1 and stores it, and the part schedules a full update either way
// (9961-10101). The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules and the
// serialization, and the write reaches the viewers with the frame's next
// offer, in frame order.
//
// The list rides the per-call arena registry Q505 settled (D181's Notes, and
// the walk Q432c shipped ahead of its first runtime test): the trampoline's
// arena is the registered heap `SceneArena` — drained before every raise the
// shim controls and cleared at this entry, freed on the success path below.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_list,
// SceneArena, scene_arena_new, scene_arena_drain, scene_arena_free and
// scene_invoke sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file at
// all: the answer is the frame's handler.

// ferroan-binding id=50601 name=PARTICLE_SYSTEM args=l result=void lsl=ParticleSystem cfn=ll_particle_system tables=ll scene=write

int ll_particle_system(lua_State *L) {
    // The registry's per-call clear (D181's Notes): a previous list call's
    // engine-reader raise may have left an arena for this entry to free.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_PARTICLE_SYSTEM, args);
    // The success path: the frame has answered and the Rust side has read the
    // block, so the arena goes now, and the count reads back to its baseline.
    scene_arena_free(arena);
    return status;
}