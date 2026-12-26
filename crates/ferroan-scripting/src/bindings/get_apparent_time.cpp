// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetApparentTime (Q547, P4.G23.2 Apparent time): no arguments, a float
// answer — the seconds into the region's day. The pin's body is one line,
//     OsslCheck(); float f = OsslDayFraction(); return f < 0 ? 0f : 86400f * f;
// (`LSLSystemAPI.cs` 14127 at Pin10 7dbaf74dd6), over two helpers the same
// file carries: `OsslDayFraction` (14116), which is
// `World?.RequestModuleInterface<IEnvironmentModule>()?.GetRegionDayFractionTime() ?? -1f`,
// and the gate, the bare `OsslCheck()` (11747) — the master switch alone, with
// no threat level of its own. The legacy engine's copy of the call
// (`OSSL_Api.cs` 1559-1568) gates on `CheckThreatLevel()` (301-305), reaches
// `m_envModule` directly and answers `0` for a null one: the same two answers by
// a different route, and the same master switch behind both; D124 makes the
// Phlox body the reference for script results and this follows it.
//
// The name promises nothing the region pair does not also do. `osGetApparentRegionTime`
// (14131) is the same line over the same helper, and the helper reads
// `GetRegionDayFractionTime` (`EnvironmentModule.cs` 1021-1024), which reads
// `GetRegionEnvironment` (1007-1010), `m_scene.RegionEnvironment ??
// m_DefaultEnv`. So a script standing on a parcel that carries its own
// environment still reads the **region's** `DayLength` and `DayOffset` from
// this name, and that parcel's only from a position form. The pin's own doc
// comment at 14130 says the two are "the same value … under EEP (one region
// day)"; `docs/found/Q547.md` records the reading, where the two pairs differ
// from the position forms, and that the pin's four `OSSL_Api.cs` cross-references
// name ranges the file does not hold.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_apparent_time.rs is
// `scene_get_apparent_time`, which asks for the installed module through Q803's
// door and holds no environment state of its own, and the arithmetic is
// `ferroan_scripting::apparent_time_seconds`. The instant has no seam on the
// pin's side — `GetDayFractionTime` (1013-1018) reads
// `Util.UnixTimeSinceEpochSecs` (`Util.cs` 1136-1140) inside the method — so
// the frame's wall instant is what a replay fixes, as Q461's fifteen names are.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding. The marker carries no `gate=` key: the body opens with
// the bare `OsslCheck()`, which is the master-switch test the generator puts in
// front of every gated `ossl` arm (Q530's shape), and no threat level follows
// it, so the handler runs no `scene_gated` of its own.

// ferroan-binding id=54700 name=GET_APPARENT_TIME args= result=float lsl=osGetApparentTime cfn=os_get_apparent_time tables=ossl scene=read

int os_get_apparent_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_APPARENT_TIME, args);
}