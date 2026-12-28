// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetObjectMass (Q465, the P4.G8.2 velocity and mass readouts): a key
// argument, a float answer in lindograms (kg / 100). The pin's body is
// `llGetObjectMass(string id)` (LSLSystemAPI.cs 2389-2399 at Pin10
// 7dbaf74dd6): a key `UUID.TryParse` refuses answers 0; a key that names a
// part answers that part's `ParentGroup.GetMass()`, so any member of a
// linkset answers the whole object's mass; a key that names a presence
// answers 0.01 for a child agent and otherwise its
// `ScenePresence.GetMass()` (ScenePresence.cs 6281-6291); a key that names
// neither answers 0.
//
// The presence branch is Q465a's — the attachment wearer and the avatar's
// mass move there with the attachment branches of llGetVel and llGetMass — so
// this row answers the pin's `sp == null` 0 for a key that names no part, and
// the recording carries no avatar key. The argument is bounded as every key
// argument is: the text is read into the scene arena, which frees it after
// the call, and the key itself is one UUID.
//
// The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_velocity_mass.rs, on the frame thread
// (D39: it owns the scene state).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key, the
// scene arena and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46506 name=GET_OBJECT_MASS args=k result=float lsl=GetObjectMass cfn=ll_get_object_mass tables=ll scene=read

int ll_get_object_mass(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_OBJECT_MASS, args);
    scene_arena_free(arena);
    return result;
}