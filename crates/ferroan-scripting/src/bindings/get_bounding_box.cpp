// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetBoundingBox (Q496, the G12.2 object-details row's read): a key, a
// list answer of two vectors. The pin's body is `LSLSystemAPI.cs`
// 11543-11586 at Pin10 7dbaf74dd6: an unparseable or zero key answers
// `[<0,0,0>, <0,0,0>]`, a standing or flying avatar answers the fixed box
// `[-0.225, -0.3, -h/2]` to `[0.225, 0.3, h/2 + 0.05]` from its appearance
// height, and an object answers its group's root-relative box — the two
// corners `SceneObjectGroup.GetBoundingBox` (`SceneObjectGroup.cs`
// 2461-2526) computes. The frame thread answers this call (D39): the handler
// in crates/ferroan-scene/src/frame.rs resolves the key against the stored
// scene and the presences and runs those rules, and the pin's answer for a
// seated avatar — whose box is what it sits on, 11556-11559 — has no
// Ferroan counterpart and docs/found/Q496.md records it.
//
// The key argument crosses through `scene_key`, the reader Q496 gives the
// compressed-key rendering: a nil or leading-zero key must not cross as the
// empty text, which the frame reads as the clear the pin answers an empty
// list to.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=49600 name=GET_BOUNDING_BOX args=k result=list lsl=GetBoundingBox cfn=ll_get_bounding_box tables=ll scene=read

int ll_get_bounding_box(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_GET_BOUNDING_BOX, args);
    scene_arena_free(arena);
    return result;
}