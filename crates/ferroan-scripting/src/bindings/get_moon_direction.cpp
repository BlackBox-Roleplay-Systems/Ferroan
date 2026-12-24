// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetMoonDirection (Q461, P4.G7.9): no arguments, a vector answer — the
// moon's direction at the calling part. The pin's body is `LSLSystemAPI.cs`
// 19696-19701 at Pin10 7dbaf74dd6: `Vector3.Zero` with no environment module,
// and `envModule.GetMoonDir(m_host.GetWorldPosition())` with one. The zero is
// the module's own refusal answer rather than a second convention —
// `getPositions_moondir` (`ViewerEnvironment.cs` 743-763) pre-assigns
// `Vector3.Zero` and returns false when the altitude matches no track, and
// `GetMoonDir` (1050-1054) discards that flag — so a part above every sky
// track's altitudes answers zero from both branches by different routes.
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

// ferroan-binding id=46103 name=GET_MOON_DIRECTION args= result=vector lsl=GetMoonDirection cfn=ll_get_moon_direction tables=ll scene=read

int ll_get_moon_direction(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_MOON_DIRECTION, args);
}
