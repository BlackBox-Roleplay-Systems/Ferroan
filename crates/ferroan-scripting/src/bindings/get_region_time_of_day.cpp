// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionTimeOfDay (Q461, P4.G7.9): no arguments, a float answer, and the
// pin's body is one line — `return llGetTimeOfDay();` (`LSLSystemAPI.cs`
// 1921-1926 at Pin10 7dbaf74dd6). The comment over it names the reason, "In
// OpenSim without EEP, this is the same as llGetTimeOfDay", and the consequence
// is that the region's `DayOffset` is *not* applied: a region whose day begins
// at another hour answers the number a script anywhere else answers. Ferroan
// reproduces that by answering the same instant arithmetic as
// `llGetTimeOfDay` and adding nothing, rather than by reading the region's day
// offset the name promises. The legacy engine's own copy of the pair
// (`Source/OpenSim.Region.ScriptEngine.Shared/Api/LSL_Api.cs`) has no
// `llGetRegionTimeOfDay` at all, so this is the Phlox body alone.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sun_moon_day.rs is
// `scene_get_region_time_of_day`, which takes no `SceneCall` and reaches no
// host, no land channel and no environment module, so the region's day offset
// is applied nowhere: it answers the same clock reading `llGetTimeOfDay` does,
// and every answer is the frame's and not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46101 name=GET_REGION_TIME_OF_DAY args= result=float lsl=GetRegionTimeOfDay cfn=ll_get_region_time_of_day tables=ll scene=read

int ll_get_region_time_of_day(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_TIME_OF_DAY, args);
}
