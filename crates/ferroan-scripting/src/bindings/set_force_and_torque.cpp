// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetForceAndTorque (Q464, the P4.G8.1 Forces, impulses and torque row): a
// force, a torque and the one local flag both take, no answer. The pin's body
// is `LSLSystemAPI.cs` 2309-2313 at Pin10 7dbaf74dd6 and is nothing but the
// two calls in that order — `llSetForce(force, local); llSetTorque(torque,
// local);` — so each half runs its own guards, its own turn and its own store,
// and a force half the pin refuses still lets the torque half run. The frame
// thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_forces.rs runs the two bodies in that
// order rather than merging them into one call with one set of guards.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46404 name=SET_FORCE_AND_TORQUE args=vvi result=void lsl=SetForceAndTorque cfn=ll_set_force_and_torque tables=ll scene=write

int ll_set_force_and_torque(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    scene_vector(L, 2, args, 1);
    args.ints[0] = pure_int(L, 3);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_FORCE_AND_TORQUE, args);
}
