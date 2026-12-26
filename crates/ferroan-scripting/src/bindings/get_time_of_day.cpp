// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetTimeOfDay (Q461, P4.G7.9): no arguments, a float answer — the seconds
// since midnight, cycling on the four-hour SL day. The pin's body is
// `LSLSystemAPI.cs` 1915-1919 at Pin10 7dbaf74dd6:
// `(float)(DateTime.UtcNow.TimeOfDay.TotalSeconds % (3600.0 * 4.0))`. It reads
// the wall clock and reaches no environment module, so the region's day length
// and day offset play no part in it — the pin's own comment over the body says
// the cycle is "a 4-hour SL day period" and not the region's. This clock has no
// seam either: `WallclockUtcNow` (1886) serves `llGetWallclock` alone, so the
// frame's verification cell is what fixes the instant for a replay, as Q510's
// four unseamable "now" getters are (`docs/found/Q510.md`).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sun_moon_day.rs is
// `scene_get_time_of_day`, which takes no `SceneCall` and reaches no host, no
// land channel and no environment module, so it answers the clock reading the
// body above gives and every answer is the frame's and not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46100 name=GET_TIME_OF_DAY args= result=float lsl=GetTimeOfDay cfn=ll_get_time_of_day tables=ll scene=read

int ll_get_time_of_day(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_TIME_OF_DAY, args);
}
