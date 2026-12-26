// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetTerrainTexture (Q519, P4.G15.3): declared at `ISystemAPI.cs` 670 at
// Pin10 7dbaf74dd6, the Phlox body at `LSLSystemAPI.cs` 13757-13764 and the
// YEngine body at `OSSL_Api.cs` 4154-4168; the shim (`SyscallShim.cs`
// 8642-8647) reads the level with `ConvToInt` and the texture with
// `ConvToString` and defers the call.
//
// The body's order decides the marker's `gate=handler`: the level test
// first — `if (level < 0 || level > 3 || m_host == null) return;` (13759),
// a silent return the pin answers where a master-switch test in front would
// kill the script — then the estate module and the `UUID.TryParse` of the
// texture (13760-13761, both silent returns), and only then
// `if (!World.Permissions.IsGod(m_host.OwnerID)) OsslCheck(TlHigh,
// "osSetTerrainTexture")` (13762): the gate, under the singular name, and
// skipped entirely for a god owner. A generated master-switch test would
// run before the level test and kill a script the pin answers, so the frame
// handler in crates/ferroan-scene/src/frame/scene_os_terrain_height.rs
// carries the test at the pin's own point, and the generated arm omits it.
//
// The write is scene state — `RegionSettings.TerrainTexture1` to `_4`
// through `setEstateTerrainBaseTexture` (`EstateManagementModule.cs`
// 228-254, the OSSL path: the zero-UUID return, the four cases and the
// `default: return`, then `Save()`, `TriggerRegionInfoChange()` and
// `sendRegionHandshakeToAll()` 205-208) — so the call is a scene write
// (D39) and the frame thread answers and applies it.
//
// The key argument crosses through the arena `scene_key` renders into: a
// compressed key's 36 characters are the arena's own string, an uncompressed
// key's text is the VM's own for the call, and the block carries pointers
// only. The arena outlives `scene_invoke`, the only reader of the slots, and
// is freed after it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_int,
// scene_key, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51905 name=SET_TERRAIN_TEXTURE args=ik result=void lsl=osSetTerrainTexture cfn=os_set_terrain_texture tables=ossl scene=write gate=handler

int os_set_terrain_texture(lua_State *L) {
    // `ISystemAPI.cs` 670's one arity: the integer level at slot 0 and the
    // key texture at text slot 0, the key and int kinds each counting their
    // own slot.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_int(L, 1, args, 0);
    scene_key(L, 2, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_SET_TERRAIN_TEXTURE, args);
    scene_arena_free(arena);
    return result;
}