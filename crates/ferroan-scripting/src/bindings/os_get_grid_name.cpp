// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetGridName (Q544, the P4.G22.1 Grid names and URIs row): no arguments,
// a text answer. The pin's body is `World?.SceneGridInfo?.GridName ??
// string.Empty` (LSLSystemAPI.cs 11753 at Pin10 7dbaf74dd6) — the region's
// grid name, not the part's, so the call has no pure-binding route and
// crosses to the frame like every other scene call (D181). The frame's
// handler in crates/ferroan-scene/src/frame.rs answers it from the grid
// identity the region installs at startup.
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the plan's gate column reading "no
// `OsslCheck`" — so the generator must not put the bare master-switch test
// in front of this arm the way it does every other `ossl`-table scene marker
// (Q530's shape): under `AllowOSFunctions = false` the pin answers the name,
// and the recording's `switch-off` section is the pin's side of that stance.
// The shipped ini's `Allow_osGetGridName = true` line (osslDefaultEnable.ini
// 139) is one the Phlox body never reads.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding.

// ferroan-binding id=54400 name=GET_GRID_NAME args= result=text lsl=osGetGridName cfn=os_get_grid_name tables=ossl scene=read gate=none

int os_get_grid_name(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_GRID_NAME, args);
}