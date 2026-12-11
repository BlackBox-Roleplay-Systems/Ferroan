// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetLinkSitFlags (Q506, the G12.9 row's sit flags write): two integer
// arguments, no answer. The pin's body (LSLSystemAPI.cs 17063-17067 at Pin10
// 7dbaf74dd6) runs `PartSetSitFlags` (17049-17054) for every part the link
// number selects (`GetLinkParts` 7050-7077): ALLOW_UNSIT and SCRIPTED_ONLY
// take the word's bits, NO_COLLIDE and NO_DAMAGE store for read-back, and
// SIT_TARGET is read-only and ignored. The pin schedules no update and pushes
// no properties here, and the recording keeps that. The frame thread answers
// and applies this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// resolves the link number against the stored scene and runs those rules per
// part.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_arenas_drain and scene_invoke sit above. build.rs scans this directory
// and generates the enum, the registration and the Rust dispatch from the
// marker below, so no shared file lists this binding, and a scene binding's
// row edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50607 name=SET_LINK_SIT_FLAGS args=ii result=void lsl=SetLinkSitFlags cfn=ll_set_link_sit_flags tables=ll scene=write

int ll_set_link_sit_flags(lua_State *L) {
    FerroanSceneArgs args{};
    // The registry's per-call clear (D181's closing guard).
    scene_arenas_drain();
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_SET_LINK_SIT_FLAGS, args);
}