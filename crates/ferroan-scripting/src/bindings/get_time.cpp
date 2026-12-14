// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetTime (Q510, the P4.G12.13 Time row's read): no arguments, a float
// answer — the script's run time in seconds. The pin's body is
// `m_thisScript?.ScriptState?.TotalRuntime ?? 0f` (LSLSystemAPI.cs 1932 at
// Pin10 7dbaf74dd6), and `TotalRuntime` is `OtherRuntime +
// ((Clock.GetLongTickCount() - StartTimeOnSimulator) / 1000.0f)`
// (`RuntimeState.cs` 284-302): the run time measured on the engine's one
// tick source, which the harness freezes and steps by hand
// (`Clock.SetSourceForTesting`). The frame thread answers this call (D39):
// the script thread is blocked inside it, so the run-time marks the thread
// publishes at session admission live in the shared `SharedRuntime`
// (crates/ferroan-scripting/src/runtime.rs) and the handler in
// crates/ferroan-scene/src/frame.rs computes the pin's float arithmetic
// from the mark the session's identity keys, on the shared clock — the
// frozen cell `ScriptThread::set_region_clock` writes, else the thread's
// own monotonic reading.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51001 name=GET_TIME args= result=float lsl=GetTime cfn=ll_get_time tables=ll scene=read

int ll_get_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_TIME, args);
}