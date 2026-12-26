// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSimulatorVersion (Q545, P4.G22.2 simulator version, memory, stats and
// console): no arguments, a text answer. The pin's body is
// `LSLSystemAPI.cs` 11806-11810 at Pin10 7dbaf74dd6: `OsslCheck` at the High
// level, then `World.GetSimulatorVersion()` — `Scene.m_simulatorVersion`,
// the constructor's `simulatorVersion + " (" + Util.RuntimeInformationStr +
// ")"` (`Scene.cs` 964, 1394-1397, 328). The declaration is
// `ISystemAPI.cs` 435 (`ReturnType = VarType.String`, no parameters at
// `Defaults.cs` 4924-4930).
//
// The string is region state the frame thread owns (D39), so the frame
// answers this call: the handler in crates/ferroan-scene/src/frame.rs reads
// the installed `SimulatorGeo.version`, the one text `llGetEnv`'s
// `sim_version` and `long_version` already answer (Q460) — Ferroan's own
// version string, the bare `Ferroan <version>` of Q435's answer 5, without
// the pin's CLR runtime suffix, the divergence `docs/found/Q460.md` records
// and this row follows. The frame runs the gate in front of the read (Q546's
// `scene_gated`, D229's stance), and the generator's master-switch test in
// front of the arm runs first.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=54501 name=GET_SIMULATOR_VERSION args= result=text lsl=osGetSimulatorVersion cfn=os_get_simulator_version tables=ossl scene=read

int os_get_simulator_version(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SIMULATOR_VERSION, args);
}