// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llAvatarOnLinkSitTarget (Q479, P4.G9.5): a link number, a key answer. The
// engine declares `key llAvatarOnLinkSitTarget( integer link )` at
// builtins.txt 17 of secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1;
// the pin's body is `LSLSystemAPI.cs` 4103-4112 at Pin10 7dbaf74dd6 — a null
// host answers the zero key, otherwise the first part `GetLinkParts(linknumber)`
// selects (7050-7080) whose `SitTargetAvatar` is not the zero key answers it,
// and a selection with no sitter answers the zero key. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame/scene_sit_target.rs
// walks the selected parts and reads the seat claim each holds in
// `Scene::sit_claims`, the record the sit and stand paths write.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=47903 name=AVATAR_ON_LINK_SIT_TARGET args=i result=key lsl=AvatarOnLinkSitTarget cfn=ll_avatar_on_link_sit_target tables=ll scene=read

int ll_avatar_on_link_sit_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_AVATAR_ON_LINK_SIT_TARGET, args);
}