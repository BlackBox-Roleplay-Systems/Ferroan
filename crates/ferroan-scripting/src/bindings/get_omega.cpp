// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetOmega (Q465, the P4.G8.2 velocity and mass readouts): no arguments, a
// vector answer in radians per second — a vector, not a rotation
// (ISystemAPI.cs declares `Vector3 llGetOmega()`). The pin's body is
// `llGetOmega()` (LSLSystemAPI.cs 2139 at Pin10 7dbaf74dd6),
// `m_host?.ParentGroup?.RootPart.AngularVelocity ?? Vector3.Zero`: always the
// ROOT part's spin, so a call from a child prim answers the root's, and a
// part's getter (SceneObjectPart.cs 1097-1107) reads the actor's
// RotationalVelocity only while its actor is physical and the part is the
// root, and answers the part's own cached spin otherwise — which is what
// llTargetOmega and llSetAngularVelocity left there on a non-physical object.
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

// ferroan-binding id=46502 name=GET_OMEGA args= result=vector lsl=GetOmega cfn=ll_get_omega tables=ll scene=read

int ll_get_omega(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_OMEGA, args);
}