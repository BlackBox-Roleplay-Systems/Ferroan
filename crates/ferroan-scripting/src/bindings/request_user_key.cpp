// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestUserKey (Q485): one text, a key answer and a prim-wide `dataserver`
// event with the account's principal id. The pin's body is `LSLSystemAPI.cs`
// 21008-21055 at Pin10 7dbaf74dd6: a null or empty username answers the empty
// string with no query and no event (21011); every other name draws a query
// (21013), normalizes dots to spaces and takes the first two words — the third
// and later tokens dropped, and a name of only separators answering `("",
// "Resident")` without raising, unlike `llName2Key`'s split at 5173 (21016-
// 21019); the lookup runs unconditionally on `Task.Run`, even for an avatar in
// this region (21022-21041), a null service or a null account answering the
// zero key (21026-21030, 21033); the in-region scan walks the non-child
// presences under `StringComparison.OrdinalIgnoreCase` (21045-21051); and the
// body sleeps the hundred milliseconds only when the region does not hold the
// name (`USER_KEY_REQUEST_DELAY`, 21006 and 21052) before returning the query
// key (21054). The shim is inline (`SyscallShim.cs` 7016-7021) and pushes
// `ConvToLSLType(ret)`, so the pin hands the script a string at the LSL level
// in every case.
//
// Ferroan answers a key instead, as the engine's declaration says: the query's
// text, or the empty key for the empty name. The empty key crosses as the
// engine's LSL-mode raw-text key — `luaSL_pushuuidlstring` on text that fails
// the strict parse (`slua-patch/ll-uuid-dash-check.patch`, Q476) — and its
// bytes are the pin's empty string's, so the script reads the same value
// either way; `docs/found/Q485.md` records the reading. The text crosses
// through `scene_text`, whose reader carries the chunk cap the pure path uses
// (executor.cpp 2668-2677), so the name is bounded before the frame is asked.
// The engine declares `key llRequestUserKey( string username )` at
// `builtins.txt` 370 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread answers this call
// (D39): the query key comes back inside it, the event through the account
// worker's answer, and the sleep with the key when the region does not hold
// the name.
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

// ferroan-binding id=48501 name=REQUEST_USER_KEY args=s result=key lsl=RequestUserKey cfn=ll_request_user_key tables=ll scene=read

int ll_request_user_key(lua_State *L) {
    FerroanSceneArgs args{};
    // `ConvToString(p0)`: the name the body normalizes, splits and scans.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_REQUEST_USER_KEY, args);
}