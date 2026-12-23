// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestUsername (Q484b): one key, a key answer. The pin's body is
// `LSLSystemAPI.cs` 4900-4931 at Pin10 7dbaf74dd6: a key that does not parse
// answers the zero key through `ReturnQueryKey` (19536, `SysReturn` with no
// delay) and raises no event; any other key draws a query id
// (`NewDataserverQuery` 846-851, `UUID.Random()`), hands that key back through
// the call's own sequenced return with the pin's 100 ms at 4905, and then
// answers the event — an avatar the region holds and that is not a child agent
// gives its own `Name` (4910-4913), a key the region does not hold as a root
// gives the account's first and last name joined by one space (4927), and a
// key with neither gives the query no answer at all, the pending entry removed
// and the body returned into at 4924-4925. The event rides the pin's
// `PostDataserverEvent` (19538-19546) and so reaches every script of the
// asker's prim, which is the fan-out `PhloxEngine.cs` 2137-2163 runs and the
// frame already carries for the notecard answers.
//
// Note what the body does *not* test: unlike `llGetUsername` (4894-4898) and
// `llKey2Name` (4305-4318) it never compares the parsed key with `UUID.Zero`,
// so the zero key draws a query, finds no presence and no account and answers
// the key with silence — the case the recording carries.
//
// The key crosses through `scene_key`, which stores its canonical UUID text in
// the call's own arena (executor.cpp 2775-2807), because `luaSL_checkuuid`
// answers a compressed key's 16 binary bytes and `strlen` would truncate them.
// The engine declares `key llRequestUsername( key id )` at `builtins.txt` 371
// of secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread
// answers this call (D39), as it answers Q484a's three.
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
// crates/ferroan-scene/src/frame/scene_name_requests.rs (D39: the frame owns
// the scene state, and the script thread blocks for the answer).

// ferroan-binding id=48403 name=REQUEST_USERNAME args=k result=key lsl=RequestUsername cfn=ll_request_username tables=ll,llcompat scene=read

int ll_request_username(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_REQUEST_USERNAME, args);
    scene_arena_free(arena);
    return result;
}