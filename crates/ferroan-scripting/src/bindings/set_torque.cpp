// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetTorque (Q464, the P4.G8.1 Forces, impulses and torque row): a vector
// torque and the flag saying whether the script gave it in the object's own
// axes, no answer. The pin's body is `LSLSystemAPI.cs` 2295-2307 at Pin10
// 7dbaf74dd6, and it is `llSetForce`'s without the attachment branch: a null or
// deleted group returns, a root without `PrimFlags.Physics` returns, a root
// with no physics actor returns, a local torque is turned by the calling prim's
// world rotation (2303) and then the root stores the region-axes vector and
// hands the pair to the actor (2304, `SceneObjectPart.SetTorque` 3823-3832). A
// worn item's torque therefore goes nowhere on the pin either, and the frame's
// handler keeps that asymmetry rather than giving the two calls the same cuts.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_forces.rs runs those rules.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46402 name=SET_TORQUE args=vi result=void lsl=SetTorque cfn=ll_set_torque tables=ll scene=write

int ll_set_torque(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_TORQUE, args);
}
