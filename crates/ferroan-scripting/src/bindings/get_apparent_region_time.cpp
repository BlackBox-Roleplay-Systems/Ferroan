// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetApparentRegionTime (Q547, P4.G23.2 Apparent time): no arguments, a
// float answer. The pin's body is the same line as `osGetApparentTime`'s,
//     OsslCheck(); float f = OsslDayFraction(); return f < 0 ? 0f : 86400f * f;
// (`LSLSystemAPI.cs` 14131 at Pin10 7dbaf74dd6), over the same `OsslDayFraction`
// (14116) and the same bare master-switch gate (11747), and the legacy
// engine's copy beside it (`OSSL_Api.cs` 1602-1611, gating on
// `CheckThreatLevel()` 301-305) is the same two answers again. The pin's own
// doc comment at 14130 says so: "The same value as osGetApparentTime under EEP
// (one region day)."
//
// The word "Region" in the name is therefore not a distinction the code makes.
// Both of this row's float names read `GetRegionDayFractionTime`
// (`EnvironmentModule.cs` 1021-1024) → `GetRegionEnvironment` (1007-1010) →
// `m_scene.RegionEnvironment ?? m_DefaultEnv`, and neither reaches
// `GetEnvironment(x, y)` (997-1004) or `GetEnvironment(Vector3 pos)` (987-994),
// the two parcel-lookup forms the position names use. A script standing on a
// parcel with its own environment reads the
// **region's** `DayLength` and `DayOffset` from both names; only the position
// forms answer that parcel. Ferroan binds what the pin does and adds no
// parcel branch here — `docs/found/Q547.md` carries the reading, and Q461's
// `day_cycle_region` note in
// crates/ferroan-scene/src/frame/scene_sun_moon_day.rs is the same stance for
// the five region direction and rotation names.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_apparent_time.rs is
// `scene_get_apparent_region_time`, which asks for the installed module through
// Q803's door and holds no environment state of its own; the arithmetic is
// `ferroan_scripting::apparent_time_seconds`, the same function the non-region
// name reaches, because the pin's two bodies are the same line.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding. The marker carries no `gate=` key, for the reason
// `get_apparent_time.cpp` gives: the bare `OsslCheck()` is the master-switch
// test the generator's gated `ossl` arm runs (Q530's shape) and no threat level
// follows it.

// ferroan-binding id=54702 name=GET_APPARENT_REGION_TIME args= result=float lsl=osGetApparentRegionTime cfn=os_get_apparent_region_time tables=ossl scene=read

int os_get_apparent_region_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_APPARENT_REGION_TIME, args);
}