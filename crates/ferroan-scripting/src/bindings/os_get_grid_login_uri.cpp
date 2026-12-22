// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetGridLoginURI (Q544, the P4.G22.1 Grid names and URIs row): no
// arguments, a text answer. The pin's body opens with
// `OsslCheck(ThreatLevel.Moderate, "osGetGridLoginURI")` and answers the
// `[GridInfoService]` section's `login` key or the empty string
// (LSLSystemAPI.cs 11766-11770 at Pin10 7dbaf74dd6); the upstream fallback
// to the login server's info page is not made — the port's own comment
// records it, and D124 makes Phlox the reference. The section read is the
// frame's, so the call crosses like every other scene call (D181), and the
// frame's handler in crates/ferroan-scene/src/frame.rs runs the gate and the
// lookup.
//
// The marker carries no `gate` key: the pin's body runs the gate itself at
// `Moderate`, so the generated arm takes the default shape — the
// master-switch test in front (Q530), as the pin's `Check(level, …)` tests
// the switch before the per-function test (`OsslGate.cs` 121-123) — and the
// frame's handler runs the full check in the D229 stance behind it, the same
// shape Q546's three creation stamps take.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54403 name=GET_GRID_LOGIN_URI args= result=text lsl=osGetGridLoginURI cfn=os_get_grid_login_uri tables=ossl scene=read

int os_get_grid_login_uri(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_GRID_LOGIN_URI, args);
}