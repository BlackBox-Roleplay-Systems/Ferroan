// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llWind (Q463, the G7.11 wind, cloud and agent environment row's wind
// half): one vector argument, a vector answer. The pin's body is
// `if (World == null || m_host == null) return Vector3.Zero; Vector3 pos =
// m_host.AbsolutePosition + offset; IWindModule windMod =
// World.RequestModuleInterface<IWindModule>(); if (windMod == null) return
// Vector3.Zero; Vector3 wind = windMod.WindSpeed((int)pos.X, (int)pos.Y,
// (int)pos.Z); wind.Z = 0f; return wind;` (`LSLSystemAPI.cs` 10143-10155 at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a). Four things are the pin's
// and not this row's invention: the sample point is the host's own absolute
// position **plus** the offset, so an offset outside the region samples
// outside it; the three coordinates go to `WindSpeed` as `(int)` casts, which
// on the pinned runtime truncate toward zero and saturate at both ends, a NaN
// becoming 0 (`crates/ferroan-scene/src/wind.rs` 263-278 measured it on .NET
// 10.0.15); the vertical part is dropped after the module answers, so a
// weather volume's Z never reaches a script; and a missing module answers the
// zero vector rather than an error.
//
// A vector result has no pure form — the generated pure results are `int`,
// `str` and `outcome` — so this is a scene binding, and the frame thread
// answers it (D39: it owns the scene state and the wind module). The handler
// in `crates/ferroan-scene/src/frame/scene_wind_calls.rs` resolves the owner
// against the stored scene, adds the offset, casts and asks the module, and
// zeroes Z; the pin's answer for the gone part is the frame's, not this
// file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46301 name=WIND args=v result=vector lsl=Wind cfn=ll_wind tables=ll scene=read

int ll_wind(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_WIND, args);
}