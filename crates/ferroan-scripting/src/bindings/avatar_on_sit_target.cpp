// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llAvatarOnSitTarget (Q479, P4.G9.5): no argument, a key answer. The engine
// declares `key llAvatarOnSitTarget(  )` at builtins.txt 18 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1; the pin's body is
// `LSLSystemAPI.cs` 4069-4074 at Pin10 7dbaf74dd6 — a null host answers the
// zero key, otherwise the part's `SitTargetAvatar` (the agent seated on it),
// the zero key when nobody is. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame/scene_sit_target.rs reads the seat
// claim `Scene::sit_claims` holds for the host part, the same record the sit
// and stand paths write (Q198/Q199a/Q199b), so no second sit state exists.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file for its answer: the answer is the frame's handler.

// ferroan-binding id=47902 name=AVATAR_ON_SIT_TARGET args= result=key lsl=AvatarOnSitTarget cfn=ll_avatar_on_sit_target tables=ll scene=read

int ll_avatar_on_sit_target(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_AVATAR_ON_SIT_TARGET, args);
}