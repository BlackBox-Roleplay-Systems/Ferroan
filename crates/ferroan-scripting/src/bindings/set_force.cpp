// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetForce (Q464, the P4.G8.1 Forces, impulses and torque row): a vector
// force in newtons and the flag saying whether the script gave it in the
// object's own axes, no answer. The pin's body is `LSLSystemAPI.cs`
// 2266-2283 at Pin10 7dbaf74dd6: a null or deleted group returns, an
// attachment hands the force and the flag to the wearer's presence and returns
// (2271-2275), a root without `PrimFlags.Physics` returns (2276), a root with
// no physics actor returns (2277-2278), a local force is turned by the calling
// prim's world rotation (2279) and then the root stores the region-axes vector
// and hands the pair to the actor (2280, `SceneObjectPart.SetForce`
// 3809-3818). The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_forces.rs runs those rules, stores the
// vector on the group root through the stored scene and hands the pair to the
// physics worker's own seam.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46400 name=SET_FORCE args=vi result=void lsl=SetForce cfn=ll_set_force tables=ll scene=write

int ll_set_force(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_FORCE, args);
}
