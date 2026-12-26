// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llApplyRotationalImpulse (Q464, the P4.G8.1 Forces, impulses and torque
// row): a vector torque impulse and the flag saying whether the script gave it
// in the object's own axes, no answer. The pin's body is `LSLSystemAPI.cs`
// 2336-2345 at Pin10 7dbaf74dd6 and is the shortest of the row's seven: a null
// or deleted group returns, a root without `PrimFlags.Physics` returns (2341)
// and then the part takes the impulse (2342, `SceneObjectPart.ApplyAngularImpulse`
// 2298-2307, which adds the `inTransit` guard and turns a local one, then
// `SceneObjectGroup.ApplyAngularImpulse` 3644-3655, which hands it to the root
// actor and does nothing for an attachment). There is no cap and no finiteness
// guard here, unlike `llApplyImpulse`, and the frame's handler keeps that
// asymmetry rather than giving the two the same cuts. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame/scene_forces.rs
// runs those rules.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46406 name=APPLY_ROTATIONAL_IMPULSE args=vi result=void lsl=ApplyRotationalImpulse cfn=ll_apply_rotational_impulse tables=ll scene=write

int ll_apply_rotational_impulse(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_APPLY_ROTATIONAL_IMPULSE, args);
}
