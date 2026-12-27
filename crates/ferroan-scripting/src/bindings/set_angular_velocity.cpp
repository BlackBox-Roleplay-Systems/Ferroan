// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetAngularVelocity (Q465, the P4.G8.2 velocity and mass readouts): a
// vector and an integer, no answer. The pin's body is
// `llSetAngularVelocity(Vector3 force, int local)` (LSLSystemAPI.cs
// 2669-2673 at Pin10 7dbaf74dd6): a null host or group runs nothing, and
// otherwise the root part's `SceneObjectPart.SetAngularVelocity(force,
// local != 0)` (SceneObjectPart.cs 2266-2288), which returns for a deleted or
// in-transit group, for an attachment and for a vehicle root, and for a root
// whose actor is null or not physical — so a non-physical object's call is
// inert, as the pin's is. A local flag turns the spin into a world frame
// (`pAngVel *= GetWorldRotation()`, 2284-2285), and that frame is the root's
// and not the calling part's: the body above redirects to
// `ParentGroup.RootPart` (LSLSystemAPI.cs 2672), so the setter runs on the
// root, and a root's `GetWorldRotation` is its own `RotationOffset`
// (2760-2765), which its getter answers from the live actor while one exists
// (997-1010). A child script's ask therefore turns by the root's rotation and
// not its own. The answer is the root's AngularVelocity, set through the
// getter's own setter (SceneObjectPart.cs 1108-1120), which replaces a value
// carrying a NaN or infinite component with `Vector3.Zero` (1110-1113) and
// then writes the actor only while its actor is physical and the part is the
// root. The call does not make the prim physical, and it overwrites the spin
// llTargetOmega set.
//
// The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_velocity_mass.rs, on the frame thread
// (D39: it owns the scene state): it runs those guards and hands the root's
// new spin to the physics worker's `set_scene_prim_angular`, which commands
// the body Jolt steps.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46507 name=SET_ANGULAR_VELOCITY args=vi result=void lsl=SetAngularVelocity cfn=ll_set_angular_velocity tables=ll scene=write

int ll_set_angular_velocity(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    scene_int(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_ANGULAR_VELOCITY, args);
}