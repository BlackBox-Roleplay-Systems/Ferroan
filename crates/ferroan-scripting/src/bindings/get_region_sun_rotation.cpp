// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionSunRotation (Q461, P4.G7.9): no arguments, a rotation answer —
// the sun's rotation over the whole region, at the calling part's altitude. The
// pin's body is `LSLSystemAPI.cs` 19725-19731 at Pin10 7dbaf74dd6:
// `Quaternion.Identity` with no environment module, and with one
// `float z = m_host.GetWorldPosition().Z; return envModule.GetRegionSunRot(z);`
// — X and Y read and discarded, as `llGetRegionSunDirection`'s are. The
// region form reaches `GetRegionEnvironment()` (`EnvironmentModule.cs`
// 1007-1010), the stored row or the default, and never a parcel's own
// environment, so a script in a parcel with its own sun answers the region's
// rotation here.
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

// ferroan-binding id=46107 name=GET_REGION_SUN_ROTATION args= result=rotation lsl=GetRegionSunRotation cfn=ll_get_region_sun_rotation tables=ll scene=read

int ll_get_region_sun_rotation(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_SUN_ROTATION, args);
}
