// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetHealth (Q532, P4.G18.3): one string, a float answer — the avatar's
// health. The pin's body is `osGetHealth(string agent)`
// (`LSLSystemAPI.cs` 11865-11871 at Pin10 7dbaf74dd6): `OsslCheck(ThreatLevel
// .None, "osGetHealth")`, then an id that does not parse or is the zero id
// answers -1f, `World.GetScenePresence(id)` answers -1f for an avatar the
// region does not hold, and the answer is the presence's `Health` — the one
// field Q572's door writes and Q474's `llGetHealth` reads back.
//
// Two differences from `llGetHealth` (Q474, `get_health.cpp`) matter and are
// the reason this is its own binding and not a second table on that one. The
// pin declares the parameter `string` (`ISystemAPI.cs` 442, and the pinned
// engine declares it `string` too — `ossl-builtins.txt` 170 `float
// osGetHealth( string agent )`), where `llGetHealth` is declared `key`, so a
// key argument crosses here as the text the engine's key-to-string cast writes
// and the frame handler parses it with the pin's UUID grammar. And the body
// tests `id.IsZero()` and **not** `IsChildAgent`: a child agent's health is
// this region's answer for it, where `llGetHealth` answers -1f. The gate is
// the pin's `OsslCheck(ThreatLevel.None, "osGetHealth")` (11867), the master
// switch and the per-function test together, through the two-argument
// `OsslCheck` at `LSLSystemAPI.cs` 11748-11749 into `OsslGate.Check`'s
// five-argument form (`OsslGate.cs` 121-128). The scene arm's own
// `Gate::Checked` test runs the master switch alone (`OsslGate.cs` 115-119,
// reached at `executor.rs` 10251-10260), so the frame handler runs the whole
// check itself through `Scene::scene_ossl_check`, which resolves the calling
// part's owner and the script's item the way the pin's `Test` reads them.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53200 name=OS_GET_HEALTH args=s result=float lsl=osGetHealth cfn=os_get_health tables=ossl scene=read

int os_get_health(lua_State *L) {
    FerroanSceneArgs args{};
    // `ConvToString(p0)` of the shim (`SyscallShim.cs` 7254-7257): the
    // avatar's name, declared `string` and so crossing as the text it is,
    // which the handler parses with the pin's UUID grammar. `scene_text`
    // points the block at the stack's own bytes under the pure path's chunk
    // cap, the same reader the scene text arguments ride.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_HEALTH, args);
}