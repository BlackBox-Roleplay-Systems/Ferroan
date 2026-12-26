// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetDayOffset (Q461, P4.G7.9): no arguments, an int answer — the offset of
// the day at the calling part, in seconds, added to the wall clock before the
// modulo (`EnvironmentModule.cs` 1016). The pin's body is `LSLSystemAPI.cs`
// 19675-19680 at Pin10 7dbaf74dd6: `57600` with no environment module, and
// `envModule.GetDayOffset(m_host.GetWorldPosition())` with one. The fallback is
// the pin's own environment default — `ViewerEnvironment.DayOffset` is 57600
// (`ViewerEnvironment.cs` 79-80) — the same default `llGetDayLength`'s fallback
// is, and the same parcel-aware lookup: `GetDayOffset(Vector3)`
// (`EnvironmentModule.cs` 1105-1108) reaches `GetEnvironment(pos.X, pos.Y)`.
// Neither integer getter reads the clock, so both are reproducible byte for
// byte and neither needs a clock window in the recording.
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

// ferroan-binding id=46112 name=GET_DAY_OFFSET args= result=int lsl=GetDayOffset cfn=ll_get_day_offset tables=ll scene=read

int ll_get_day_offset(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_DAY_OFFSET, args);
}
