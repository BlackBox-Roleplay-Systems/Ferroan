// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetStatus (Q469, P4.G8.6): a status word, one integer answer. The
// pin's body (`LSLSystemAPI.cs` 2518-2546 at Pin10 7dbaf74dd6) answers 0 on
// a null host and otherwise reads the host's effective object flags
// (`GetEffectiveObjectFlags`, the part's own and its local flags) and
// switches on the word's EXACT value: `STATUS_PHYSICS` (1), `STATUS_PHANTOM`
// (16) and `STATUS_CAST_SHADOWS` (512) are bit tests on those flags,
// `STATUS_BLOCK_GRAB` (64) and `STATUS_BLOCK_GRAB_OBJECT` (1024) both answer
// the one `BlockGrab` property, `STATUS_DIE_AT_EDGE` (128),
// `STATUS_SANDBOX` (32) and `STATUS_RETURN_AT_EDGE` (256) answer the
// part's getters, the three axis bits (2, 4, 8) answer the ROOT's
// `GetAxisRotation` - 1 while the lock bit is clear, 0 while it is set - and
// the `default` answers 0, so a combined word reads 0 even where
// `llSetStatus` would have set every bit it names. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs reads
// the stored part's own state.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46901 name=GET_STATUS args=i result=int lsl=GetStatus cfn=ll_get_status tables=ll scene=read

int ll_get_status(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_GET_STATUS, args);
}