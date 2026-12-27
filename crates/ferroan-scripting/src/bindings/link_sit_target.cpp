// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLinkSitTarget (Q479, P4.G9.5): a link number, a vector and a rotation, no
// answer. The engine declares `void llLinkSitTarget( integer link, vector
// offset, rotation rot )` at builtins.txt 263 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1; the pin's body is
// `LSLSystemAPI.cs` 4096-4101 at Pin10 7dbaf74dd6 — a null host returns,
// otherwise `PrimSetSitTarget` (4058-4068) runs over every part
// `GetLinkParts(link)` selects (7050-7080: LINK_SET, LINK_ALL_OTHERS,
// LINK_ALL_CHILDREN, LINK_THIS, the root, or one numbered prim), each with
// `offset != Vector3.Zero` as its active flag. An empty selection runs
// nothing, as the pin's `foreach` over no parts does. The frame thread answers
// and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sit_target.rs walks the selected parts
// through the stored scene's own change path.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_vector, scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file at
// all: the answer is the frame's handler.

// ferroan-binding id=47901 name=LINK_SIT_TARGET args=ivr result=void lsl=LinkSitTarget cfn=ll_link_sit_target tables=ll scene=write

int ll_link_sit_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_vector(L, 2, args, 0);
    scene_rotation(L, 3, args, 0);
    return scene_invoke(L, FERROAN_SCENE_LINK_SIT_TARGET, args);
}