// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
// llGetSunDirection (Q461, P4.G7.9): no arguments, a vector answer — the sun's
// direction at the calling part. The pin's body is `LSLSystemAPI.cs`
// 10157-10168 at Pin10 7dbaf74dd6, and it is the one of the fifteen that sits
// apart from its eleven siblings rather than in the Tier 1 block at 19666.
// With no environment module it answers a crude UTC angle (10160-10165):
// `double hours = DateTime.UtcNow.TimeOfDay.TotalHours; double angle =
// (hours / 24.0) * Math.PI * 2.0; return new Vector3((float)Math.Cos(angle),
// (float)Math.Sin(angle), 0.4f);`. That vector is **not** normalised — its
// length is about 1.0770 at every instant, since cos^2 + sin^2 is 1 and 0.4^2
// is added — and its Z is the literal 0.4f rather than anything the module
// answers, so the two branches disagree in kind and not only in value. With the
// module it answers `envModule.GetSunDir(m_host.GetWorldPosition())` (10167),
// whose altitude is the part's Z and whose direction comes from the day cycle.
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

// ferroan-binding id=46102 name=GET_SUN_DIRECTION args= result=vector lsl=GetSunDirection cfn=ll_get_sun_direction tables=ll scene=read

int ll_get_sun_direction(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SUN_DIRECTION, args);
}
