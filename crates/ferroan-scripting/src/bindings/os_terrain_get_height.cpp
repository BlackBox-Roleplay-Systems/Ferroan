// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osTerrainGetHeight (Q519, P4.G15.3): the deprecated name for
// osGetTerrainHeight, declared at `ISystemAPI.cs` 646 at Pin10
// 7dbaf74dd6, with the Phlox body at `LSLSystemAPI.cs` 13477-13482 and the
// YEngine body at `OSSL_Api.cs` 583-588; the shim (`SyscallShim.cs`
// 8502-8508) is the sibling's inline shape.
//
// The Phlox body is osGetTerrainHeight's body under its own bounds-shout
// name: the bare `OsslCheck()` (13478), then `TerrainInBounds(x, y,
// "osTerrainGetHeight")` — whose shout names this function (13440) — then
// the raw cell. It runs no deprecation shout, unlike the YEngine face
// (`OSSL_Api.cs` 586), so the port carries none; docs/found/Q519.md records
// the divergence. The marker takes the generated master-switch test in
// front, the pin's whole gate for this name, and the frame handler in
// crates/ferroan-scene/src/frame/scene_os_terrain_height.rs carries the
// bounds and the read.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51903 name=TERRAIN_GET_HEIGHT args=ii result=float lsl=osTerrainGetHeight cfn=os_terrain_get_height tables=ossl scene=read

int os_terrain_get_height(lua_State *L) {
    // `ISystemAPI.cs` 646's one arity, the sibling's shape under this name.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_TERRAIN_GET_HEIGHT, args);
}