// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetSimStats (Q459, the P4.G7.7 region identity and flags row's read):
// one integer argument, a float answer. The pin's body is LSLSystemAPI.cs
// 16955-16969 at Pin10 7dbaf74dd6: no stats reporter answers 0, and otherwise
// it reads `StatsReporter.LastReportedSimStats` — the array the reporter's
// three-second heartbeat published at its last beat, and the all-zero
// `ViewerArraySize` (41) entries it holds before the first one — answering 0
// for a null array, a negative code or one at or past the array's length, and
// `stats[statType]` for every code inside it. The bound is against the
// array's own length, so the answers a code past the viewer stats gives
// change when the first beat republishes the array at `ArraySize` (48).
//
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs indexes the last report the
// region's stats reporter published, the port of that heartbeat's
// `lastReportedSimStats = newvalues` line, and the zero answers for a region
// that has published none are the frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=45906 name=GET_SIM_STATS args=i result=float lsl=GetSimStats cfn=ll_get_sim_stats tables=ll scene=read

int ll_get_sim_stats(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_SIM_STATS, args);
}