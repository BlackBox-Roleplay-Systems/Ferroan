// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetPhysicsMaterial (Q469, P4.G8.6): a mask and four floats, no answer.
// The pin's body (`LSLSystemAPI.cs` 2641-2648 at Pin10 7dbaf74dd6) returns
// on a null host and returns silently on an attachment part
// (`m_host.ParentGroup?.IsAttachment == true`, the SL "silently fails if
// called from an attachment"), then runs `PrimSetPhysicsMaterial`
// (2656-2669): the mask's bits - `DENSITY` 1, `FRICTION` 2, `RESTITUTION` 4
// and `GRAVITY_MULTIPLIER` 8 (`SlConst.cs` 61-64) - pick which of the four
// values the part takes and leave the others at the part's current value,
// and the part's `UpdateExtraPhysics` (SceneObjectPart.cs 4902-4922) writes
// each through the part's own setter, which ignores a value outside its
// range without storing it (density 1..22587, gravity -1..28, friction
// 0..255, restitution 0..1, 1978-2068). A part with a physics actor then
// `PhySleep`s, which sleeps only under the engine's physics throttle. This
// is the call the argument block waited on: its four floats are the first
// use of the block's fourth float slot (Q469 lifted the cap from three to
// four for it, the marker grammar's own bound, after Q530 lifted it from two
// to three). The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules through the
// stored scene's own change path, and the write reaches the viewers with the
// frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and
// a scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46906 name=SET_PHYSICS_MATERIAL args=iffff result=void lsl=SetPhysicsMaterial cfn=ll_set_physics_material tables=ll scene=write

int ll_set_physics_material(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    // The pin's argument order: mask, gravity multiplier, restitution,
    // friction, density - the mask's bits, not the positions, say which of
    // the four a call writes.
    args.floats[0] = scene_float(L, 2);
    args.floats[1] = scene_float(L, 3);
    args.floats[2] = scene_float(L, 4);
    args.floats[3] = scene_float(L, 5);
    args.float_count = 4;
    return scene_invoke(L, FERROAN_SCENE_SET_PHYSICS_MATERIAL, args);
}