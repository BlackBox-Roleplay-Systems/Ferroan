// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetStatus (Q469, P4.G8.6): a status word and a value, no answer. The
// pin's body (`LSLSystemAPI.cs` 2451-2497 at Pin10 7dbaf74dd6) returns on a
// null host or a null group, takes `on = value != 0`, and then runs one
// independent guard per bit - not a switch, so a word holding several bits
// sets every bit it names: `STATUS_PHYSICS` (1) through `SetObjectPhysics`
// (2504-2516, which refuses the turn-on when any part's Scale is over
// `World.m_maxPhys` and `PhySleep`s only when it did not), `STATUS_PHANTOM`
// (16) through the group's `ScriptSetPhantomStatus`, `STATUS_CAST_SHADOWS`
// (512) through the host's own `AddFlag`/`RemFlag`, `STATUS_BLOCK_GRAB` (64)
// and `STATUS_BLOCK_GRAB_OBJECT` (1024) as the one `BlockGrab` property,
// `STATUS_DIE_AT_EDGE` (128) and `STATUS_RETURN_AT_EDGE` (256) and
// `STATUS_SANDBOX` (32) through the host's setters, and the three axis bits
// (2, 4, 8) through the group's `SetAxisRotation` as the root's
// `RotationAxisLocks`. The bit values are the pin's own (`SlConst.cs`
// 396-406). The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules through the
// stored scene's own change path, and the write reaches the viewers with the
// frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above - the integer reader
// is the scene section's own, the same refusal shape as the pure path's.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=46900 name=SET_STATUS args=ii result=void lsl=SetStatus cfn=ll_set_status tables=ll scene=write

int ll_set_status(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_SET_STATUS, args);
}