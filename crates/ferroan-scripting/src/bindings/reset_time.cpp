// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llResetTime (Q510, the P4.G12.13 Time row's write): no arguments, no
// answer. The pin's body is `m_thisScript?.ScriptState?.ResetRuntime()`
// (LSLSystemAPI.cs 1934-1937 at Pin10 7dbaf74dd6), and `ResetRuntime` sets
// `OtherRuntime` to 0 and `StartTimeOnSimulator` to the tick source's
// reading now (`RuntimeState.cs` 565-569) — the script's run time starts
// again, as the llGetTime page says it does on a script reset. The frame
// thread answers this call (D39): the run-time marks live in the shared
// `SharedRuntime` (crates/ferroan-scripting/src/runtime.rs), and the
// handler in crates/ferroan-scene/src/frame.rs resets the mark the session's
// identity keys at the shared clock's reading now — the frozen cell
// `ScriptThread::set_region_clock` writes, else the thread's own monotonic
// reading — so the next `llGetTime` measures from this call.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51002 name=RESET_TIME args= result=void lsl=ResetTime cfn=ll_reset_time tables=ll scene=write

int ll_reset_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_RESET_TIME, args);
}