// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetPrimitiveParams (Q501, the P4.G12.7a prim-params walk row): the rule
// list, no answer. The pin's body is `SetPrimParams(m_host, rules)` followed
// by `ScriptSleep(200)` (LSLSystemAPI.cs 7009-7014 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a); the setter walk itself
// (7801-7857) runs every rule over the one part, with PRIM_LINK_TARGET
// re-pointing the rules after it and the walk's two shout stops — a
// non-integer rule code and a rule number none of SL, Halcyon and OpenSim
// defines. This row's rules are PRIM_SIZE, PRIM_ROT_LOCAL, PRIM_POSITION,
// PRIM_POS_LOCAL, PRIM_ROTATION, PRIM_TEXT, PRIM_NAME and PRIM_DESC; the
// walk machinery the four prim-params rows share lands here first.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the walk in
// crates/ferroan-scene/src/prim_params.rs over the stored scene's own write
// paths, and the change reaches the viewers with the frame's next offer, in
// frame order. The pin's ScriptSleep(200) after the walk is the anti-abuse
// pause Q497's three pose writes also close with and which changes no
// recorded value; the bridge answers the walk without it
// (docs/found/Q497.md, docs/found/Q501.md). A stop that shouts answers the
// shout through the call's own answer, as Q432d's channel carries it. The
// walk also counts its rule × prim applications, and the frame refuses the
// call on script.prim-params-set-applies before a rule that would carry the
// walk past the cap runs (Q501's review round; the rules before it stay
// applied).
//
// The list argument crosses through `scene_list` under the arena (D181's
// registry): the charged walk bounds the list's bytes and depth under
// script.scene-list-bytes and script.scene-list-depth before it copies, and
// the entry drain runs before the arena is registered, as the other list
// carrying scene bindings are shaped.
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

// ferroan-binding id=50100 name=SET_PRIMITIVE_PARAMS args=l result=void lsl=SetPrimitiveParams cfn=ll_set_primitive_params tables=ll scene=write

int ll_set_primitive_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    int32_t status = scene_invoke(L, FERROAN_SCENE_SET_PRIMITIVE_PARAMS, args);
    scene_arena_free(arena);
    return status;
}