// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetRegionLightDir (Q461, P4.G7.9): no arguments, a vector answer — the
// region's dominant light direction. The pin's body is `LSLSystemAPI.cs`
// 19749-19756 at Pin10 7dbaf74dd6, and it is **a pure alias for
// `llGetRegionSunDirection`**: the comment over it reads "Dominant light
// direction = sun direction for the region", the no-module fallback is
// `new Vector3(0f, 0.7071068f, 0.7071068f)` — a literal, and not
// `(0, sqrt(0.5), sqrt(0.5))`, whose float is 0.7071067811865476 — and the
// module path is `float z = m_host.GetWorldPosition().Z; return
// envModule.GetRegionSunDir(z);`, the very call 19717-19723 makes. The body
// never reads `RegionLightShareData`, so the light-share block the estate's sun
// settings write has no part in this answer; the module's own
// `MakeLightShareData` (857-906) belongs to the viewer path and to Q569d.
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

// ferroan-binding id=46110 name=GET_REGION_LIGHT_DIR args= result=vector lsl=GetRegionLightDir cfn=ll_get_region_light_dir tables=ll scene=read

int ll_get_region_light_dir(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_LIGHT_DIR, args);
}
