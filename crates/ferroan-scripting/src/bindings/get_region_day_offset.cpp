// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionDayOffset (Q461, P4.G7.9): no arguments, an int answer — the
// offset of the region's day, in seconds. The pin's body is `LSLSystemAPI.cs`
// 19689-19694 at Pin10 7dbaf74dd6: `57600` with no environment module, and
// `envModule.GetRegionDayOffset()` with one — no position, as
// `llGetRegionDayLength`'s has none (`EnvironmentModule.cs` 1069-1072 answers
// `GetRegionEnvironment().DayOffset`). With `llGetRegionTimeOfDay` this is the
// pair the row's name promises and the pin does not deliver: the region's offset
// is readable here, and `llGetRegionTimeOfDay` (1921-1926) does not apply it.
// The value exists to be read, and the only thing that turns it into a time of
// day is `GetDayFractionTime` (1013-1018), which the ten direction and rotation
// getters reach and this one does not.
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

// ferroan-binding id=46114 name=GET_REGION_DAY_OFFSET args= result=int lsl=GetRegionDayOffset cfn=ll_get_region_day_offset tables=ll scene=read

int ll_get_region_day_offset(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_DAY_OFFSET, args);
}
