// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetTerrainHeight (Q519, P4.G15.3): declared at `ISystemAPI.cs` 645 at
// Pin10 7dbaf74dd6, the Phlox body at `LSLSystemAPI.cs` 13469-13474 and the
// YEngine body at `OSSL_Api.cs` 577-581 over the private `GetTerrainHeight`
// 590-596; the shim (`SyscallShim.cs` 8495-8501) is inline and pushes the
// `ConvToLSLType` float back.
//
// The body opens with the bare `OsslCheck()` (13470) — the master switch
// alone (`OsslGate.cs` 115-119) — then `TerrainInBounds(x, y,
// "osGetTerrainHeight")` (13437-13446: the DEBUG_CHANNEL shout and the 0f
// answer for a coordinate out of the region) or a null heightmap, then
// `World.Heightmap[x, y]`, the raw cell through `TerrainData`'s indexer
// (`TerrainData.cs` 99-112), not the interpolated `GetHeight`. The YEngine
// face throws where the Phlox body shouts and answers 0f; the recording is
// the Phlox harness's and docs/found/Q519.md records the divergence.
//
// The marker takes the generated master-switch test in front, which is the
// pin's whole gate for this name; the frame handler in
// crates/ferroan-scene/src/frame/scene_os_terrain_height.rs carries the
// bounds shout and the cell read. A read is a scene read: the frame thread
// answers it and the write side never reaches the pending mutation.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51902 name=GET_TERRAIN_HEIGHT args=ii result=float lsl=osGetTerrainHeight cfn=os_get_terrain_height tables=ossl scene=read

int os_get_terrain_height(lua_State *L) {
    // `ISystemAPI.cs` 645's one arity: the two `ConvToInt` coordinates.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_GET_TERRAIN_HEIGHT, args);
}