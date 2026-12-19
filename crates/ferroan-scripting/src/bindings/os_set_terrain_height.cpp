// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetTerrainHeight (Q519, P4.G15.3): the pin declares one form
// (`ISystemAPI.cs` 643 at Pin10 7dbaf74dd6, `int osSetTerrainHeight(int x,
// int y, float val)`), the Phlox body is `LSLSystemAPI.cs` 13449-13456 and
// the YEngine body `OSSL_Api.cs` 548-552 over the private `SetTerrainHeight`
// 562-572; the shim (`SyscallShim.cs` 8479-8486) is inline, reads the two
// coordinates with `ConvToInt` and the height with `ConvToFloat`, and pushes
// the `ConvToLSLType` answer back.
//
// The body's order is the gate first — `OsslCheck(TlHigh,
// "osSetTerrainHeight")` at 13450, the master switch and the per-function
// test together (`OsslGate.cs` 121-128) — then `TerrainInBounds`
// (13437-13446: the DEBUG_CHANNEL shout and the 0 answer for a coordinate
// past `RegionSizeX - 1` or `RegionSizeY - 1` or below 0, and the 0 for a
// null heightmap), then `CanTerraformLand(m_host.OwnerID, new Vector3(x, y,
// 0))` (13453), then the write `World.Heightmap[x, y] = val` (13454) and
// the 1. The YEngine face throws `OSSLError("osSetTerrainHeight: Coordinate
// out of bounds")` (`OSSL_Api.cs` 564-565) where the Phlox body shouts and
// answers 0; the recording is the Phlox harness's, so the shout and the 0
// are the behaviour this row ports, and docs/found/Q519.md records the
// divergence.
//
// The write is scene state — the heightmap cell and its 16 m taint — so the
// call is a scene write (D39): the frame thread answers and applies it. The
// marker takes the generated master-switch test in front, the pin's body
// opening with the gate; the frame handler in
// crates/ferroan-scene/src/frame/scene_os_terrain_height.rs carries the
// threat test and the body. The running heightmap is a local of the frame
// loop and a scene call holds it immutably, so the cell write rides the
// scene's pending mutation and the frame loop applies it after the answer
// and before the next request is answered — the same iteration, so the
// script's next call reads the cell this one was answered with.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51900 name=SET_TERRAIN_HEIGHT args=iif result=int lsl=osSetTerrainHeight cfn=os_set_terrain_height tables=ossl scene=write

int os_set_terrain_height(lua_State *L) {
    // `ISystemAPI.cs` 643's one arity: x and y are the pin's `ConvToInt`
    // coordinates and val its `ConvToFloat` height, in the LSL order the
    // marker names.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    args.floats[0] = scene_float(L, 3);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_TERRAIN_HEIGHT, args);
}