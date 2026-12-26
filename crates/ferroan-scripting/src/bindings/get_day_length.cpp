// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetDayLength (Q461, P4.G7.9): no arguments, an int answer — the length of
// the day at the calling part, in seconds. The pin's body is `LSLSystemAPI.cs`
// 19668-19673 at Pin10 7dbaf74dd6: `14400` with no environment module, and
// `envModule.GetDayLength(m_host.GetWorldPosition())` with one. The fallback is
// the pin's own environment default — `ViewerEnvironment.DayLength` is 14400
// (`ViewerEnvironment.cs` 78-79) — so the two branches agree when the region
// runs the stock cycle and part company the moment a parcel stores its own.
// `GetDayLength(Vector3)` (`EnvironmentModule.cs` 1099-1102) is
// `GetEnvironment(pos.X, pos.Y).DayLength`, so this is the parcel-aware form and
// not the region one: a part on a parcel with its own environment answers that
// parcel's length here and the region's from `llGetRegionDayLength`.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sun_moon_day.rs reads the region's
// installed environment module through Q803's door and runs the module's own
// getter, so every answer below the fallback is the pin's `EnvironmentModule`
// and not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46111 name=GET_DAY_LENGTH args= result=int lsl=GetDayLength cfn=ll_get_day_length tables=ll scene=read

int ll_get_day_length(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_DAY_LENGTH, args);
}
