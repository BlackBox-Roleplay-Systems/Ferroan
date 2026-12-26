// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetBuoyancy (Q466a, P4.G8.3a): one float, no answer. The pin's body is
// `llSetBuoyancy(float buoyancy)` (LSLSystemAPI.cs 2400-2404 at Pin10
// 7dbaf74dd6): a null host, a null group or a deleted group runs nothing, else
// `ParentGroup.RootPart.SetBuoyancy(buoyancy)` (SceneObjectPart.cs 3776-3779
// into the `Buoyancy` property at 1730-1758): the value lands on the group
// root whatever prim the script runs on, an attachment's routes on to the
// wearer's presence, a part that holds an actor writes `PhysActor.Buoyancy` —
// the JoltPrim setter (JoltPrim.cs 2000-2014) that refuses a non-finite value,
// takes InWorldz's 0.977-to-1 boundary as one
// (`HalcyonBasicForces.LegacyBuoyancy`), skips an unchanged value, stores
// `_buoyancy` and rewrites the body's gravity factor with a wake
// (`ApplyScriptGravity`, 2018-2024) — and every root stores `m_buoyancy`
// beside it, actor or not, attachment routed to the wearer or not, which is
// what a later actor creation reads (SceneObjectPart.cs 5076). The handler in
// `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs` runs those
// rules and stores the root's buoyancy on the stored scene — the field the
// placement's `PrimDynamics` reads — and forwards the write to the physics
// worker's `Physics::set_scene_prim_buoyancy`, the port of the pin's setter on
// the region scene's own bodies; the move and hover springs read the stored
// value's derived gravity factor at every Update.

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float
// and scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46606 name=SET_BUOYANCY args=f result=void lsl=SetBuoyancy cfn=ll_set_buoyancy tables=ll scene=write

int ll_set_buoyancy(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_BUOYANCY, args);
}