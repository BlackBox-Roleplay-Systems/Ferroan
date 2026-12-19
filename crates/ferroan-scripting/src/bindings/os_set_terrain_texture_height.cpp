// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetTerrainTextureHeight (Q519, P4.G15.3): declared at `ISystemAPI.cs`
// 672 at Pin10 7dbaf74dd6, the Phlox body at `LSLSystemAPI.cs`
// 13793-13799 and the YEngine body at `OSSL_Api.cs` 4240-4251; the shim
// (`SyscallShim.cs` 8654-8660) reads the corner with `ConvToInt` and the two
// heights with `ConvToFloat` and defers the call.
//
// The body's order decides the marker's `gate=handler`: the corner test
// first — `if (corner < 0 || corner > 3 || m_host == null) return;`
// (13795), a silent return — then `OsslCheck(TlHigh,
// "osSetTerrainTextureHeight")` (13796), the gate every caller runs, god or
// not, unlike the two texture setters above, and only then the god test that
// reaches the estate module (13797-13798): a non-god owner that passed the
// gate returns without writing. A generated master-switch test would run
// before the corner test and kill a script the pin answers, so the frame
// handler in crates/ferroan-scene/src/frame/scene_os_terrain_height.rs
// carries the test at the pin's own point.
//
// The write is `setEstateTerrainTextureHeights`
// (`EstateManagementModule.cs` 330-333) over
// `SetEstateTerrainTextureHeights` (686-713): corner 0 to 3 assign the
// corner's `Elevation1` and `Elevation2` — the region's four texture-height
// corners, SW, NW, SE and NE, not the heightmap — the `default: return`
// before the tail, then `Save()`, `TriggerRegionInfoChange()` and
// `sendRegionHandshakeToAll()` (205-208). The elevation properties clamp to
// `Constants.MinTerrainHeightmap` and `MaxTerrainHeightmap`
// (`RegionSettings.cs` 286-339, `Constants.cs` 60-61), which is
// `terrain_height` in the scene's terrain handshake module. Scene state, so
// a scene write (D39) the frame thread answers and applies.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51907 name=SET_TERRAIN_TEXTURE_HEIGHT args=iff result=void lsl=osSetTerrainTextureHeight cfn=os_set_terrain_texture_height tables=ossl scene=write gate=handler

int os_set_terrain_texture_height(lua_State *L) {
    // `ISystemAPI.cs` 672's one arity: the integer corner at int slot 0 and
    // the two `ConvToFloat` heights at float slots 0 and 1.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.floats[1] = scene_float(L, 3);
    args.float_count = 2;
    return scene_invoke(L, FERROAN_SCENE_SET_TERRAIN_TEXTURE_HEIGHT, args);
}