// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetAgentList (Q562, P4.G27.6 Agent queries): an integer scope, two vectors
// and a list, a list answer. The pin's body is `LSLSystemAPI.cs` 11713-11740
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a, with the scope as
// `AgentListScope` (11680-11704) and the per-agent values as `AvatarDetails`
// (11492-11542): a scope that is neither AGENT_LIST_PARCEL (1),
// AGENT_LIST_PARCEL_OWNER (2) nor AGENT_LIST_REGION (4) — after the
// OpenSim-only AGENT_LIST_EXCLUDENPC flag (0x4000000) is stripped — answers
// the one-element list holding the text "INVALID_SCOPE" (11716); otherwise
// every presence that is neither a viewer UI god, in transit, a child agent or
// deleted, that the NPC flag admits and that the scope's land keeps answers
// its details when the parameter list is non-empty and its `UUID.ToString()`
// when it is empty or null (11736-11737). The box applies only when both
// corners are non-zero (11723), each axis's 0 and 0 accepting any value and
// the corners able to come either way round (`InRange`, 11721-11722). The shim
// is inline (`SyscallShim.cs` 4981-4991): the four pop in reverse of the call,
// the list first and the scope last. `Defaults.cs` 2828 declares
// `list iwGetAgentList( integer id, vector minPos, vector maxPos, list params )`
// with `TableIndex = 400`, the number `SyscallShim.cs` 489's own comment carries.
//
// This is the `iw` counterpart of Q483's `llGetAgentList` (id 48303,
// crates/ferroan-scripting/src/bindings/get_agent_list.cpp), which takes the
// scope and the options list and reads no box and no details; the marker's
// `name` carries the `_IW` suffix Q561's two carry, and here it is required and
// not only conventional: Q483's is `name=GET_AGENT_LIST`, the generated
// `SCENE_*` constant is the marker's `name`, and one constant cannot carry two
// bindings. The two share the scope machinery: the handler in
// crates/ferroan-scene/src/frame/scene_agent_queries.rs takes Q483's four
// `Self::AGENT_LIST_*` scope constants from scene_agent_information.rs —
// `pub(super)` for this row's sake, `AGENT_LIST_CAP` staying private because
// this row owes no cap of its own — and the `avatar_object_details` port of
// `AvatarDetails` that Q496's `llGetObjectDetails` already answers with.
//
// The answer's entries are the pin's `UUID.ToString()`s and its
// `AvatarDetails` values, which cross as text and the other element kinds Q496
// established; a non-empty parameter list therefore answers a flat list of the
// details' own elements, as the pin's `AvatarDetails(result, sp, paramList)`
// appends them in place (11736). The list argument rides the scene codec's
// charging (`script.scene-list-bytes`, `script.scene-list-depth`) and the
// answer rides the same two on the way back.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, SceneArena, scene_arena_drain,
// scene_arena_new, scene_arena_free, pure_int, scene_vector, scene_list,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler. The integer is a plain read, the two corners are vectors and the
// parameter list is the arena's, so the vector slots are 0 and 1, the list slot
// is 0 and the count check the generated arm runs is `(0, 1, 0, 2, 0, 1)`.

// ferroan-binding id=56202 name=GET_AGENT_LIST_IW args=ivvl result=list lsl=iwGetAgentList cfn=iw_get_agent_list tables=iw scene=read

int iw_get_agent_list(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_vector(L, 2, args, 0);
    scene_vector(L, 3, args, 1);
    scene_list(L, 4, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_AGENT_LIST_IW, args);
    scene_arena_free(arena);
    return result;
}