// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetSunRotation (Q461, P4.G7.9): no arguments, a rotation answer — the
// sun's rotation at the calling part. The pin's body is `LSLSystemAPI.cs`
// 19710-19715 at Pin10 7dbaf74dd6: `Quaternion.Identity` with no environment
// module, and `envModule.GetSunRot(m_host.GetWorldPosition())` with one. The
// rotation the module answers is the day cycle's own sun track frame blended by
// the day fraction, not a rotation derived from the direction
// (`ViewerEnvironment.cs` 722-741), so `llGetSunDirection` and
// `llGetSunRotation` are two reads of one track and can disagree at a frame
// boundary between the two calls, the pin reading the clock per call.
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

// ferroan-binding id=46105 name=GET_SUN_ROTATION args= result=rotation lsl=GetSunRotation cfn=ll_get_sun_rotation tables=ll scene=read

int ll_get_sun_rotation(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SUN_ROTATION, args);
}
