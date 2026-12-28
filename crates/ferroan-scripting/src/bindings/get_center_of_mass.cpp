// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCenterOfMass (Q465, the P4.G8.2 velocity and mass readouts): no
// arguments, a vector answer in region coordinates. The pin's body is
// `llGetCenterOfMass()` (LSLSystemAPI.cs 2144-2148 at Pin10 7dbaf74dd6): a
// null group answers Vector3.Zero, and otherwise
// `SceneObjectGroup.GetCenterOfMass()` (SceneObjectGroup.cs 6515-6545) — the
// root actor's CenterOfMass in region coordinates while the root carries
// PrimFlags.Physics and holds an actor, and otherwise the mass-weighted mean
// of every part's `GetPartCenterOfMass()` (SceneObjectPart.cs 2727-2731, the
// part actor's centre or its AbsolutePosition), weighted by
// `1 / total` only when the total is not zero, so a massless group's answer
// stays at zero instead of dividing.
//
// This is the absolute centre, not the root-relative one `GetInertiaData`
// answers (SceneObjectGroup.cs 6547-6569 subtracts AbsolutePosition and turns
// the result by the conjugate of the root rotation); Q530's
// `osGetInertiaData` is the other read and this row does not touch it.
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

// ferroan-binding id=46505 name=GET_CENTER_OF_MASS args= result=vector lsl=GetCenterOfMass cfn=ll_get_center_of_mass tables=ll scene=read

int ll_get_center_of_mass(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CENTER_OF_MASS, args);
}