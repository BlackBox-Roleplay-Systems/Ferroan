// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAndResetTime (Q510, the P4.G12.13 Time row's write): no arguments, a
// float answer — the run time before the reset. The pin's body reads
// `llGetTime()` then calls `llResetTime()` and returns the elapsed
// (LSLSystemAPI.cs 1939-1944 at Pin10 7dbaf74dd6), so on the harness's
// frozen clock the two reads are one reading. The frame thread answers this
// call (D39): the run-time marks live in the shared `SharedRuntime`
// (crates/ferroan-scripting/src/runtime.rs), and the handler in
// crates/ferroan-scene/src/frame.rs takes the elapsed and the reset as one
// step on the shared clock — the frozen cell `ScriptThread::set_region_clock`
// writes, else the thread's own monotonic reading — so a live region gains
// no more than the clock's own jitter between the two, as the pin's two
// reads do.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51003 name=GET_AND_RESET_TIME args= result=float lsl=GetAndResetTime cfn=ll_get_and_reset_time tables=ll scene=write

int ll_get_and_reset_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_AND_RESET_TIME, args);
}