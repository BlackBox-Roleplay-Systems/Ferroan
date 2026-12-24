// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionSunDirection (Q461, P4.G7.9): no arguments, a vector answer — the
// sun's direction over the whole region, at the calling part's altitude. The
// pin's body is `LSLSystemAPI.cs` 19717-19723 at Pin10 7dbaf74dd6:
// `Vector3.Zero` with no environment module, and with one
// `float z = m_host.GetWorldPosition().Z; return envModule.GetRegionSunDir(z);`
// — the position's X and Y are read and thrown away, because the region form
// takes no parcel lookup (`EnvironmentModule.cs` 1075-1078 answers
// `GetRegionEnvironment()`, never `GetEnvironment(x, y)`). A part standing on a
// parcel with its own environment therefore answers the *region's* sun here and
// that parcel's sun from `llGetSunDirection`, in the same script, at the same
// instant. `llGetRegionLightDir` (19749-19756) answers the same call.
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

// ferroan-binding id=46106 name=GET_REGION_SUN_DIRECTION args= result=vector lsl=GetRegionSunDirection cfn=ll_get_region_sun_direction tables=ll scene=read

int ll_get_region_sun_direction(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_SUN_DIRECTION, args);
}
