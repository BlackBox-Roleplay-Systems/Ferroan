// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetRot (Q497, the G12 Position and rotation row's write): one rotation
// argument, no answer. The pin's body (LSLSystemAPI.cs 2006-2018 at Pin10
// 7dbaf74dd6) returns on the null host or a deleted group, leaves an object in
// transit alone, normalises the rotation (NormalizedRot, 2028-2032: a zero or
// NaN length reads as no rotation) and then — SL: "If the prim is not the root
// prim it is offset by the root's rotation" — sets the root's rotation
// (UpdateGroupRotationR) or, on a child, the root's rotation times the one
// given; ScriptSleep(200) follows either way. The frame thread answers and
// applies this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs those rules through the stored scene's own change path, and the change
// reaches the viewers with the frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=49707 name=SET_ROT args=r result=void lsl=SetRot cfn=ll_set_rot tables=ll scene=write

int ll_set_rot(lua_State *L) {
    FerroanSceneArgs args{};
    scene_rotation(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_ROT, args);
}