// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestAgentData (Q485): a key and a data code, a key answer now and a
// prim-wide `dataserver` event later. The pin's body is `LSLSystemAPI.cs`
// 16763-16833 at Pin10 7dbaf74dd6: a null host answers the zero key (16765);
// every other call draws a query and returns it (16767-16768) before anything
// is looked up; an id that does not parse posts the empty answer and sleeps the
// hundred milliseconds (16770-16774); and the data code picks the leg —
// presence for `DATA_ONLINE` (16787-16789) and for `DATA_NAME`'s first leg
// (16790-16796), the account service for the account leg of `DATA_NAME`
// (16799-16803), `DATA_BORN` (16807-16809), `DATA_ACCOUNT_TYPE` (16810-16812)
// and `DATA_PAYINFO` (16816-16818) — with `DATA_RATING` a constant
// (16813-16815) and every other code the empty string (16819-16821), each
// answered by `PostDataserverEvent` on the prim-wide fan-out (16823) after the
// body's own 100 ms sleep (16832). The codes are `SlConst.cs` 67-74's plus
// InWorldz's `DATA_ACCOUNT_TYPE` (11001, `LSLSystemAPI.cs` 4934). The shim is
// `RunAsync` (`SyscallShim.cs` 2653-2664): the int pops first and the key
// second, and the body runs on the async lane.
//
// The key rides the scene key reader the way Q484b's `llRequestUsername` does:
// a key object answers its text — the compact bytes formatted as the engine's
// key-to-string cast writes them, a string or LSL-mode key as it is — and the
// cap refuses a key past it. The pin's body takes the id as a `string` and runs
// `UUID.TryParse` on it (16770), so the text crosses whole and the frame's
// handler runs the parse; the engine declares
// `key llRequestAgentData( key id, integer data )` at `builtins.txt` 362 of
// secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread
// answers this call (D39): the query key and the sleep come back inside it and
// the event arrives through the account worker's answer.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_arena_drain, scene_arena_new,
// scene_arena_free, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its
// answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_agent_data.rs (D39: the frame owns
// the scene state, and the script thread blocks for the answer).

// ferroan-binding id=48500 name=REQUEST_AGENT_DATA args=ki result=key lsl=RequestAgentData cfn=ll_request_agent_data tables=ll scene=read

int ll_request_agent_data(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    int result = scene_invoke(L, FERROAN_SCENE_REQUEST_AGENT_DATA, args);
    scene_arena_free(arena);
    return result;
}