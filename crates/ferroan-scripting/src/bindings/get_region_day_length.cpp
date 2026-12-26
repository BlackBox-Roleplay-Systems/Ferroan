// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionDayLength (Q461, P4.G7.9): no arguments, an int answer — the
// length of the region's day, in seconds. The pin's body is `LSLSystemAPI.cs`
// 19682-19687 at Pin10 7dbaf74dd6: `14400` with no environment module, and
// `envModule.GetRegionDayLength()` with one — no position at all, since the
// region form never looks a parcel up (`EnvironmentModule.cs` 1063-1066 answers
// `GetRegionEnvironment().DayLength`). This is the one getter of the fifteen
// Q803's door already carried end to end as a frame-thread read
// (`TerrainFrame::environment_region_day_length`, whose doc names this row as
// the owner of the fifteen LSL names it serves), and the answer the pin gives
// for the rig Q803's recording set builds is already committed at
// `fixtures/script-oracle/environment-module.txt`'s `region-day-length-answer`.
// Q461 binds the LSL name over that path rather than opening a second one.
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

// ferroan-binding id=46113 name=GET_REGION_DAY_LENGTH args= result=int lsl=GetRegionDayLength cfn=ll_get_region_day_length tables=ll scene=read

int ll_get_region_day_length(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_DAY_LENGTH, args);
}
