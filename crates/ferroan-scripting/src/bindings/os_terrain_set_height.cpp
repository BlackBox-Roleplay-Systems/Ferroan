// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osTerrainSetHeight (Q519, P4.G15.3): the deprecated name for
// osSetTerrainHeight, declared at `ISystemAPI.cs` 644 at Pin10
// 7dbaf74dd6, with the Phlox body at `LSLSystemAPI.cs` 13459-13466 and the
// YEngine body at `OSSL_Api.cs` 555-561; the shim (`SyscallShim.cs`
// 8487-8494) is the same inline three-read shape as its sibling's.
//
// The Phlox body is osSetTerrainHeight's body under its own gate key:
// `OsslCheck(TlHigh, "osTerrainSetHeight")` at 13460, then the same
// `TerrainInBounds`, the same null-heightmap 0, the same
// `CanTerraformLand(m_host.OwnerID, ...)` and the same heightmap write. It
// runs no deprecation shout, unlike the YEngine face, whose
// `OSSLDeprecated("osTerrainSetHeight", "osSetTerrainHeight")`
// (`OSSL_Api.cs` 558, over `OSSLDeprecated` 534-537 and `OSSLShoutError`
// 282-297) shouts on DEBUG_CHANNEL (287-291) and sleeps the script a
// second (294). The recording is the Phlox
// harness's and holds no shout for this name, so the port carries none;
// docs/found/Q519.md records the divergence.
//
// The marker takes the generated master-switch test in front and the frame
// handler in crates/ferroan-scene/src/frame/scene_os_terrain_height.rs
// carries the threat test, the bounds, the permission and the pending cell
// write, as its sibling's does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51901 name=TERRAIN_SET_HEIGHT args=iif result=int lsl=osTerrainSetHeight cfn=os_terrain_set_height tables=ossl scene=write

int os_terrain_set_height(lua_State *L) {
    // `ISystemAPI.cs` 644's one arity, the sibling's shape under this name.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    args.floats[0] = scene_float(L, 3);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_TERRAIN_SET_HEIGHT, args);
}