// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetMassMKS (Q465, the P4.G8.2 velocity and mass readouts): no arguments,
// a float answer in kilograms. The pin's body is `llGetMassMKS()`
// (LSLSystemAPI.cs 2381 at Pin10 7dbaf74dd6), `100f * llGetMass()` — a pure
// scaling with no lookup of its own, so it inherits llGetMass's scope, its
// null group and its attachment branch, and the answer is a lindogram mass
// times one hundred. Halcyon's Kilograms2Lindograms is the identity
// ("returning kg/100.0 would break existing content"), which is why the pin
// keeps its own llGetMass/llGetMassMKS pair (LSLSystemAPI.cs 2382-2387).
//
// The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_velocity_mass.rs, on the frame thread
// (D39: it owns the scene state), and it scales the same read llGetMass
// answers rather than repeating it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46509 name=GET_MASS_MKS args= result=float lsl=GetMassMKS cfn=ll_get_mass_mks tables=ll scene=read

int ll_get_mass_mks(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_MASS_MKS, args);
}