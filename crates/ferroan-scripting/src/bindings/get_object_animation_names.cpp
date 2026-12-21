// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetObjectAnimationNames (Q477, the G9.3 Object animation row's read):
// no arguments, a list answer. The pin's Phlox body is
// `LSLSystemAPI.cs` 16985-16993 at Pin10 7dbaf74dd6 (YEngine's is
// `LSL_Api.cs` 4684-4693): the names the part is playing, read from
// `AnimationsNames` — the name half of the part's animation pair
// (`SceneObjectPart.cs` 5996-5998) — in the dictionary's own enumeration
// order, and an empty list for a null or empty collection. The null host —
// the part gone while the script runs — answers the empty list too
// (`m_host?.AnimationsNames`). The frame thread answers this call (D39: it
// owns the scene state): the handler in crates/ferroan-scene/src/frame.rs
// resolves the owner against the stored scene, and the pin's answer for the
// gone part is the frame's, not this file's.
//
// The enumeration order is the pin's .NET `Dictionary<UUID, string>` order —
// insertion order with deleted slots skipped and reused LIFO — which the
// stored scene's animation set models slot for slot; docs/found/Q477.md
// carries the probes that settled it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=47700 name=GET_OBJECT_ANIMATION_NAMES args= result=list lsl=GetObjectAnimationNames cfn=ll_get_object_animation_names tables=ll scene=read

int ll_get_object_animation_names(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_OBJECT_ANIMATION_NAMES, args);
}