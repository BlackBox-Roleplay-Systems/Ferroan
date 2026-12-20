// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetGridCustom (Q544, the P4.G22.1 Grid names and URIs row): one text
// argument, a text answer. The pin's body opens with
// `OsslCheck(ThreatLevel.Moderate, "osGetGridCustom")`, guards the empty
// key, then answers the `[GridInfoService]` section's lookup of the key
// itself or the empty string (LSLSystemAPI.cs 11780-11785 at Pin10
// 7dbaf74dd6); the upstream remote `GridUserInfo` fallback is not made, as
// in the login URI. The section read is the frame's, so the call crosses
// like every other scene call (D181), and the frame's handler in
// crates/ferroan-scene/src/frame.rs runs the gate, the guard and the lookup.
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
// in executor.cpp, where FerroanSceneArgs, pure_string, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54405 name=GET_GRID_CUSTOM args=s result=text lsl=osGetGridCustom cfn=os_get_grid_custom tables=ossl scene=read

int os_get_grid_custom(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_GRID_CUSTOM, args);
}