// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetLinkPrimitiveParams (Q501, the P4.G12.7a prim-params walk row): the
// link number and the rule list, no answer. The pin's body is
// `SetPrimParams(GetLinkParts(linknumber), GetLinkSitters(linknumber), rules)`
// followed by `ScriptSleep(200)` (LSLSystemAPI.cs 7022-7027 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the walk runs over every part
// the selector resolves, seated avatars included on the pin, and the fast
// sibling below is the same walk without the pause. The seated-avatar branch
// has no sitter for a Ferroan scene to resolve — no sit order, no sitter link
// numbers and no script-writable sitter pose exist yet — so the walk's sitter
// list is empty here and the gap is recorded in docs/found/Q501.md.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the link number through the
// stored scene's own resolver (Q499's `link_parts`, the two orders apart) and
// runs the walk in crates/ferroan-scene/src/prim_params.rs over the stored
// scene's write paths. The pin's ScriptSleep(200) is the anti-abuse pause
// Q497's pose writes also close with and which changes no recorded value;
// the bridge answers the walk without it (docs/found/Q497.md,
// docs/found/Q501.md). The walk also counts its rule × prim applications
// over the selection, and the frame refuses the call on
// script.prim-params-set-applies before a rule that would carry the walk
// past the cap runs (Q501's review round; the rules before it stay applied).
//
// The list argument crosses through `scene_list` under the arena (D181's
// registry): the charged walk bounds the list's bytes and depth under
// script.scene-list-bytes and script.scene-list-depth before it copies, and
// the entry drain runs before the arena is registered.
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

// ferroan-binding id=50102 name=SET_LINK_PRIMITIVE_PARAMS args=il result=void lsl=SetLinkPrimitiveParams cfn=ll_set_link_primitive_params tables=ll scene=write

int ll_set_link_primitive_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    SceneArena *arena = scene_arena_new();
    scene_list(L, 2, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_SET_LINK_PRIMITIVE_PARAMS, args);
    scene_arena_free(arena);
    return status;
}