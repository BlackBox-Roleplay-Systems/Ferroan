// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llApplyImpulse (Q464, the P4.G8.1 Forces, impulses and torque row): a vector
// impulse and the flag saying whether the script gave it in the object's own
// axes, no answer. The pin's body is `LSLSystemAPI.cs` 2320-2334 at Pin10
// 7dbaf74dd6: a null or deleted group returns, a group that is not an
// attachment and whose root has no `PrimFlags.Physics` returns (2325), a
// non-finite component returns (2328, behind the pin's own note at 2326-2327
// that the cap below lets a NaN through and turns an infinity into a NaN), a
// force longer than 20000 N is normalised back to 20000 (2329-2330) and then
// the part takes it (2331, `SceneObjectPart.ApplyImpulse` 2229-2238, which adds
// the `inTransit` guard and turns a local one, then `SceneObjectGroup.applyImpulse`
// 3626-3642: an attachment pushes the wearer and anything else hands the impulse
// to the root actor). The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_forces.rs runs those rules and hands the
// impulse to the physics worker.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46405 name=APPLY_IMPULSE args=vi result=void lsl=ApplyImpulse cfn=ll_apply_impulse tables=ll scene=write

int ll_apply_impulse(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_APPLY_IMPULSE, args);
}
