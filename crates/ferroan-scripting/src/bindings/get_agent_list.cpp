// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAgentList (Q483, P4.G9.9 Agent information): an integer scope and the
// options list, a list answer. The pin's body is `llGetAgentList(int scope,
// LSLList options)` (LSLSystemAPI.cs 11657-11672 at Pin10 7dbaf74dd6) with
// the scope as `AgentListScope` (11680-11704): a scope that is neither
// AGENT_LIST_PARCEL (1), AGENT_LIST_PARCEL_OWNER (2) nor AGENT_LIST_REGION
// (4) — after the OpenSim-only AGENT_LIST_EXCLUDENPC flag (0x4000000) is
// stripped — answers the one-element list holding the text
// "INVALID_SCOPE"; otherwise every presence the scope keeps answers its UUID
// text, a god presence answering the zero UUID in its own place, child and
// deleted presences filtered, NPCs filtered under the flag, the parcel
// scopes comparing the land under the calling part's root against the land
// under each presence, and the list capped at 100 entries after the add. The
// options argument is never read by the body (11657 takes it and does not
// touch it), but the trampoline still reads it so the dispatch's counts match
// the marker's.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's rule against the stored
// scene. The answer's entries are the pin's `UUID.ToString()`s — dashed,
// lower case C# text, not keys — so they cross as text elements, as
// Q496's object-details UUID answers do.
//
// The integer rides `pure_int` and the list `scene_list`, under the same
// arena (D181's registry, settled by Q505): the entry drain runs before the
// arena is registered, so nothing frees the arena under the call. The two
// readers' slots are counted per kind and not per argument: `scene_list`
// numbers the list slots and sets `list_count` to `slot + 1`, and the int is
// a plain read, so the list slot is 0.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, pure_int, scene_list,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48303 name=GET_AGENT_LIST args=il result=list lsl=GetAgentList cfn=ll_get_agent_list tables=ll scene=read

int ll_get_agent_list(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_list(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_AGENT_LIST, args);
    scene_arena_free(arena);
    return result;
}