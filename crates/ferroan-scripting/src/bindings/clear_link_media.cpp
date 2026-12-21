// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llClearLinkMedia (Q490, the P4.G10.4 prim media row): a link number and a
// face, an integer answer. The pin's body is `LSLSystemAPI.cs` 14907-14913
// at Pin10 7dbaf74dd6 — `ScriptSleep(1000)`, then `GetSingleLinkPart(link)`
// (7115-7124) over `GetLinkParts` (7050-7080), and the one part that
// selection holds takes the same `ClearPrimMedia` the prim form runs
// (15024-15045), `ALL_SIDES` and the face check included. A selection that
// holds no prim, or holds more than one, answers 1003,
// `LSL_STATUS_NOT_FOUND`, and clears nothing. The frame thread answers and
// applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_prim_media.rs resolves the selection
// through the stored scene's own `GetLinkParts` port and runs the same rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, pure_int and scene_invoke sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file at
// all: the answer is the frame's handler.

// ferroan-binding id=49005 name=CLEAR_LINK_MEDIA args=ii result=int lsl=ClearLinkMedia cfn=ll_clear_link_media tables=ll scene=write

int ll_clear_link_media(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_CLEAR_LINK_MEDIA, args);
}