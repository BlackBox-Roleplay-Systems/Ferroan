// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetVisualParams (Q483, P4.G9.9 Agent information): a key and the
// parameter-index list, a list answer. The pin's body is
// `llGetVisualParams(string agent, LSLList paramIndices)`
// (LSLSystemAPI.cs 5048-5066 at Pin10 7dbaf74dd6): an id that does not
// parse, a presence the region does not hold, or a presence whose appearance
// is null answers the empty list — this body reads no child-agent state, so
// a child presence answers its own visual params where `llGetAgentInfo` and
// `llGetAgentSize` refuse it — and otherwise each index answers one entry:
// `paramIndices.GetLSLIntegerItem(i)` converted to an int, the appearance's
// byte at that index when the index is in `0..VisualParams.Length`, and -1
// when it is not.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's rule against the
// presence's look. The entries cross as the codec's integers; a byte is 0
// to 255 and never negative, so the -1 arm is the only one that can.
//
// The key argument crosses through `scene_key` and the list argument through
// `scene_list`, both under the same arena (D181's registry, settled by
// Q505), exactly as Q496's `llGetObjectDetails` does — that row's note on
// the two readers' per-kind slots and on the compressed-key rendering stands
// for this one too: `scene_key` numbers the text and key slots and
// `scene_list` numbers the list slots, so a marker carrying a key and a list
// gives the list slot 0.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_key,
// scene_list, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=48305 name=GET_VISUAL_PARAMS args=kl result=list lsl=GetVisualParams cfn=ll_get_visual_params tables=ll scene=read

int ll_get_visual_params(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_VISUAL_PARAMS, args);
    scene_arena_free(arena);
    return result;
}