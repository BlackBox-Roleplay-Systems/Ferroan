// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osTerrainFlush (Q519, P4.G15.3): declared at `ISystemAPI.cs` 647 at Pin10
// 7dbaf74dd6, the Phlox body at `LSLSystemAPI.cs` 13487-13494 and the
// YEngine body at `OSSL_Api.cs` 598-609; the shim (`SyscallShim.cs`
// 8509-8512) is inline and pushes nothing.
//
// The body's order is the throttle first: `Util.GetTimeStamp()` (the
// stopwatch reading, `Util.cs` 3678-3681) against the per-script
// `m_lastOsTerrainFlush` (13484, constructed once per loaded script —
// `PhloxExecutionScheduler.cs` 276), and a call inside 60 seconds of the
// last one returns before any gate test (13490). The stamp is taken before
// `OsslCheck(TlVeryLow, "osTerrainFlush")` (13491-13492), so a denied flush
// still stamps, and only then does the body reach
// `World?.RequestModuleInterface<ITerrainModule>()?.TaintTerrain()` (13493),
// which sets every client's patch-update flags from the heightmap
// (`TerrainModule.cs` 584-594) so the next terrain check sends the patches.
// The shipped `[OSSL]` line for the name is `ESTATE_MANAGER,ESTATE_OWNER`
// (`osslDefaultEnable.ini` 112).
//
// The throttle has no script-visible effect — TaintTerrain reaches viewers,
// not the script — so the recording holds the call's silence and the gate
// section's kill, and docs/found/Q519.md records what the two engines'
// harnesses can and cannot tell apart. The marker takes the generated
// master-switch test in front; the frame handler in
// crates/ferroan-scene/src/frame/scene_os_terrain_height.rs carries the
// throttle, the stamp, the threat test and the pending taint. The taint is
// a write to the running heightmap's patch bits, so it rides the same
// pending mutation as the cell write and the frame loop applies it after
// the answer, before the next request is answered.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=51904 name=TERRAIN_FLUSH args= result=void lsl=osTerrainFlush cfn=os_terrain_flush tables=ossl scene=write

int os_terrain_flush(lua_State *L) {
    // `ISystemAPI.cs` 647's one arity: no arguments.
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_TERRAIN_FLUSH, args);
}