// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetTerrainTextures (Q519, P4.G15.3): declared at `ISystemAPI.cs` 671 at
// Pin10 7dbaf74dd6, the Phlox body at `LSLSystemAPI.cs` 13767-13790 and the
// YEngine body at `OSSL_Api.cs` 4180-4231; the shim (`SyscallShim.cs`
// 8648-8653) reads the list with `ConvToLSLList` and the type with
// `ConvToInt` and defers the call.
//
// The body's order decides the marker's `gate=handler` as its sibling's
// does: the estate module test first — `if (estate == null || m_host ==
// null) return;` (13770), a silent return — then `if
// (!World.Permissions.IsGod(m_host.OwnerID)) OsslCheck(TlHigh,
// "osSetTerrainTexture")` (13771), the gate under the SINGULAR name and
// skipped for a god owner, and only then the four-element list test and the
// 0-to-2 type test, each a `ShoutError` on DEBUG_CHANNEL and a return
// (13772-13776). A generated master-switch test would run before all of
// them and kill a script the pin answers, so the frame handler in
// crates/ferroan-scene/src/frame/scene_os_terrain_height.rs carries the
// test at the pin's own point.
//
// The four entries are keys or inventory names: `GetLSLStringItem` (13778)
// turns each element to its text — the port is
// `crate::notecard::list_item_string` — an empty element is the zero UUID,
// an unparseable one is an inventory lookup by name (the texture type first,
// the material type when the type is 1), and a name the prim holds no item
// for is the third `ShoutError` and a return (13779-13790). The write is
// `SetEstateTerrainTextures` (`EstateManagementModule.cs` 256-328): type 2
// writes the classic and the PBR slot, type 1 the PBR slot, type 0 the
// classic slot, each only for a non-zero id, then `Save()`,
// `TriggerRegionInfoChange()` and `sendRegionHandshakeToAll()` (205-208).
// Scene state, so a scene write (D39) the frame thread answers and applies.
//
// The list crosses the arena-charged scene walk, against the same budgets
// (`script.scene-list-bytes`, `script.scene-list-depth`) every list argument
// is charged against, and the arena outlives `scene_invoke`, the only reader
// of the slots, and is freed after it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_int,
// scene_list, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=51906 name=SET_TERRAIN_TEXTURES args=li result=void lsl=osSetTerrainTextures cfn=os_set_terrain_textures tables=ossl scene=write gate=handler

int os_set_terrain_textures(lua_State *L) {
    // `ISystemAPI.cs` 671's one arity: the list of four at list slot 0 and
    // the integer type at int slot 0, each kind counting its own slot.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_list(L, 1, args, 0, *arena);
    scene_int(L, 2, args, 0);
    int result = scene_invoke(L, FERROAN_SCENE_SET_TERRAIN_TEXTURES, args);
    scene_arena_free(arena);
    return result;
}