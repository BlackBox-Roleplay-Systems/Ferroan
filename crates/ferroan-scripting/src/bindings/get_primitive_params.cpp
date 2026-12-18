// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPrimitiveParams (Q501, the P4.G12.7a prim-params walk row): the rule
// list in, the answers list out. The pin's body is
// `GetPrimParams(new[] { m_host }, new List<ScenePresence>(), parms)` with
// the null host's empty list (LSLSystemAPI.cs 7016-7020 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a); the getter walk (8573-8614)
// reads each rule for every part before the next rule, finds each
// PRIM_LINK_TARGET by the getter value counts and re-points the rules after
// it at the prims its link selects, and never shouts — a rule the per-part
// walk does not answer contributes nothing to the list.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs walks the rules through
// crates/ferroan-scene/src/prim_params.rs and reads the parts through the
// stored scene's own read authority, so a value the part's own script wrote
// reads back. This row's rules are PRIM_POSITION, PRIM_POS_LOCAL, PRIM_SIZE,
// PRIM_ROTATION, PRIM_ROT_LOCAL, PRIM_TEXT, PRIM_NAME and PRIM_DESC.
//
// The list argument crosses through `scene_list` under the arena (D181's
// registry); the answer is the frame's list value, which the frame's walk
// charges under the same two bounds as it appends the answers — an answer
// past the budget is refused before the frame builds it, on
// script.scene-list-bytes, with the encoder's own refusal text riding the
// call (Q501's review round) — and which the bridge's encoder charges again
// before it pushes. The walk also counts the reads it performs, because a
// rule the reader does not answer builds no entry for that charge to trip
// on: the frame refuses the call on script.prim-params-get-reads before a
// rule that would carry the walk past the cap runs (Q501's review round).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_list,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=50101 name=GET_PRIMITIVE_PARAMS args=l result=list lsl=GetPrimitiveParams cfn=ll_get_primitive_params tables=ll scene=read

int ll_get_primitive_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_GET_PRIMITIVE_PARAMS, args);
    scene_arena_free(arena);
    return status;
}