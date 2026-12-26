// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetEnergy (Q465, the P4.G8.2 velocity and mass readouts): no arguments, a
// float answer. The pin's body is `llGetEnergy() => 1.0f;` with the comment
// "Halcyon: always 1.0" (LSLSystemAPI.cs 17493 at Pin10 7dbaf74dd6) — a
// hardcoded constant that reads no host, no velocity and no mass, and the
// pin's own known-defects table records it as a function that always answers
// 1.0 (Docs/PhloxKnownDefects.md 872). Ferroan reproduces the constant rather
// than computing kinetic energy: a computed answer would diverge from the pin
// on every call, which is the one thing this row must not do.
//
// The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_velocity_mass.rs, on the frame thread
// (D39: it owns the scene state).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46504 name=GET_ENERGY args= result=float lsl=GetEnergy cfn=ll_get_energy tables=ll scene=read

int ll_get_energy(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_ENERGY, args);
}