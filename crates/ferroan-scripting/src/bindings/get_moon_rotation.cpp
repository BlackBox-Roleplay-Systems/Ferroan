// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetMoonRotation (Q461, P4.G7.9): no arguments, a rotation answer — the
// moon's rotation at the calling part. The pin's body is `LSLSystemAPI.cs`
// 19703-19708 at Pin10 7dbaf74dd6: `Quaternion.Identity` with no environment
// module, and `envModule.GetMoonRot(m_host.GetWorldPosition())` with one. The
// identity is again the module's refusal answer and not a separate one:
// `getPositions_moonrot` (`ViewerEnvironment.cs` 765-784) pre-assigns
// `Quaternion.Identity`, and `GetMoonRot` (1056-1060) discards its flag. The
// moon's rotation is the sun's altitude plus pi (`ViewerEnvironment.cs`
// 157-164, `convertFromAngles`), which is why the two rotation answers differ
// by a half turn and not by an independent track.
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

// ferroan-binding id=46104 name=GET_MOON_ROTATION args= result=rotation lsl=GetMoonRotation cfn=ll_get_moon_rotation tables=ll scene=read

int ll_get_moon_rotation(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_MOON_ROTATION, args);
}
