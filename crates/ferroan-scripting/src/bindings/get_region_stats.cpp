// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetRegionStats (Q545, P4.G22.2 simulator version, memory, stats and
// console): no arguments, a list answer. The pin's body is
// `LSLSystemAPI.cs` 11796-11803 at Pin10 7dbaf74dd6: `OsslCheck` at the
// Moderate level, then `World.StatsReporter?.LastReportedSimStats` — the
// array the reporter's three-second heartbeat published at its last beat
// (`SimStatsReporter.cs` 72, 123, 258 and 403), each float pushed into a
// `List<object>` and answered as an `LSLList`; a null array answers the
// empty list. The declaration is `ISystemAPI.cs` 434
// (`ReturnType = VarType.List`, no parameters at `Defaults.cs` 4917-4923).
//
// The array is scene state the frame thread owns (D39), so the frame answers
// this call: the handler in crates/ferroan-scene/src/frame.rs reads the
// region's stats reporter last report — the same array `llGetSimStats`
// indexes (Q459) and the sim-stats packet carries (P4.17, Q699) — and the
// forty-one zeros it starts at (`SimStatsReporter.cs` 123, `SimStats.cs`
// 150) are the untouched answer, as they are on both sides. The frame runs
// the gate in front of the read (Q546's `scene_gated`, D229's stance), and
// the generator's master-switch test in front of the arm runs first.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=54500 name=GET_REGION_STATS args= result=list lsl=osGetRegionStats cfn=os_get_region_stats tables=ossl scene=read

int os_get_region_stats(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_STATS, args);
}