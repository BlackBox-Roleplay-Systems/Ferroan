// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetVel (Q465, the P4.G8.2 velocity and mass readouts): no arguments, a
// vector answer in metres per second. The pin's body is `llGetVel()`
// (LSLSystemAPI.cs 2115-2122 at Pin10 7dbaf74dd6): a null host answers
// Vector3.Zero, an attachment answers the wearer's world velocity
// (ScenePresence.GetWorldVelocity, ScenePresence.cs 1078-1086), and
// otherwise `m_host.Velocity` (SceneObjectPart.cs 1046-1060) — the actor's
// velocity while its actor is physical, and the part's own cached one
// otherwise, with no redirect to the root.
//
// The attachment branch is Q465a's: Ferroan models no wearer
// (SceneObjectGroup.AttachedAvatar is not modelled), so an attachment here
// answers the pin's own null-presence fallback, Vector3.Zero, until Q465a
// gives the branch its source. The handler is this row's own module,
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

// ferroan-binding id=46500 name=GET_VEL args= result=vector lsl=GetVel cfn=ll_get_vel tables=ll scene=read

int ll_get_vel(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_VEL, args);
}