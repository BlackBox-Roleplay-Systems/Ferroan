// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetOwner (Q495, the G12.1 identity row's owner key): no argument, a key
// answer. The pin's body is `LSLSystemAPI.cs` 1793 at Pin10
// 7dbaf74dd6, `m_host?.OwnerID.ToString() ?? UUID.Zero.ToString()`, and the
// engine's own declaration is `builtins.txt` 173 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1 (`key llGetOwner(  )`). The frame
// thread answers this call: the handler resolves the calling part and answers
// its owner, or the zero key for a gone host, in the pin's .NET "D" spelling.
//
// The C function carries a name of its own because the symbol `ll_get_owner`
// is already taken in this translation unit. P4.12 (Q246) bound `llGetOwner`
// for the permission session alone — `executor.cpp` 19122's `ll_get_owner`
// reads the `PermsRecord` the probe's `ferroan_executor_perms_open` fills, and
// `register_perms` 19402-19420 is its only installer, reached from
// `populate_perms` and from no ordinary script's populate path — so an
// ordinary region script had no `llGetOwner` at all and the row's recording
// stopped on its second case with "attempt to call a nil value". The two
// answer the pin's one body from two carriers: the probe's from the owner key
// the host handed the session, this one from the calling part's stored owner,
// which is the same field the probe's host supplies (`ferroan_executor.h`
// 1165-1170). The probe's table is built by `populate_perms`, which never
// calls `register_scene`, so the two installations do not meet and P4.12's
// recording is untouched. docs/found/Q495.md carries the reading.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file for
// its answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_identity_getters.rs (D39: the frame
// owns the scene state, and the script thread blocks for the answer).

// ferroan-binding id=49514 name=GET_OWNER args= result=key lsl=GetOwner cfn=ll_get_owner_host tables=ll scene=read

int ll_get_owner_host(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_OWNER, args);
}