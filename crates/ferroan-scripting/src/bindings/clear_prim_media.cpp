// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llClearPrimMedia (Q490, the P4.G10.4 prim media row): a face, an integer
// answer. The pin's body is `LSLSystemAPI.cs` 14902-14906 at Pin10
// 7dbaf74dd6 — `ScriptSleep(1000)` then `ClearPrimMedia(m_host, face)`, the
// helper at 15024-15045. `ALL_SIDES` (`SlConst.cs` 38, −1) is tested first
// and clears every face below the side count, one `ClearMediaEntry` each, so
// the negative face that the next check would refuse is the selector rather
// than a miss; any other face outside `[0, GetNumberOfSides())` answers 1003,
// `LSL_STATUS_NOT_FOUND`, and a face inside it answers 0 after the entry is
// nulled. The frame thread answers and applies this call (D39): the handler
// in crates/ferroan-scene/src/frame/scene_prim_media.rs runs that order and
// writes through the same `ClearMediaEntry` door Q609's script write took.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_int and scene_invoke sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file at
// all: the answer is the frame's handler.

// ferroan-binding id=49004 name=CLEAR_PRIM_MEDIA args=i result=int lsl=ClearPrimMedia cfn=ll_clear_prim_media tables=ll scene=write

int ll_clear_prim_media(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_CLEAR_PRIM_MEDIA, args);
}