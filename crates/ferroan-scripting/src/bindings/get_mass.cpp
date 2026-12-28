// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetMass (Q465, the P4.G8.2 velocity and mass readouts): no arguments, a
// float answer in lindograms (kg / 100). The pin's body is `llGetMass()`
// (LSLSystemAPI.cs 2372-2379 at Pin10 7dbaf74dd6): a null group answers 0, an
// attachment answers the wearer's mass (ScenePresence.GetMass,
// ScenePresence.cs 6281-6291 — the actor's mass, or the mass it last had when
// the actor is null), and otherwise `group.GetMass()`
// (SceneObjectGroup.cs 6504-6512), the sum of every part's
// `SceneObjectPart.GetMass()` (SceneObjectPart.cs 2712-2716, `pa is null ? 0
// : pa.Mass`). The scope is YEngine's, the whole object read from any prim of
// it, not the script's own prim.
//
// The attachment branch is Q465a's: Ferroan models no wearer, so an
// attachment here answers the pin's own null-presence fallback, 0, until
// Q465a gives the branch its source. The handler is this row's own module,
// crates/ferroan-scene/src/frame/scene_velocity_mass.rs, on the frame thread
// (D39: it owns the scene state).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46503 name=GET_MASS args= result=float lsl=GetMass cfn=ll_get_mass tables=ll scene=read

int ll_get_mass(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_MASS, args);
}