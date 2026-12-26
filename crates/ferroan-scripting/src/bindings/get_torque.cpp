// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetTorque (Q464, the P4.G8.1 Forces, impulses and torque row): no
// arguments, a vector answer. The pin's body is one expression at
// `LSLSystemAPI.cs` 2142 — `m_host?.ParentGroup?.RootPart.Torque ??
// Vector3.Zero` — with its doc at 2141 naming `SceneObjectGroup.GetTorque`
// (3657-3660), which reads `RootPart.Torque` (1783-1804). As `llGetForce`
// reads the part's field and not the physics actor's, so this does, and
// `SceneObjectPart.Torque`'s root-forwarding getter is what makes a child prim
// answer its root's vector. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame/scene_forces.rs reads the root's
// stored vector.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46403 name=GET_TORQUE args= result=vector lsl=GetTorque cfn=ll_get_torque tables=ll scene=read

int ll_get_torque(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_TORQUE, args);
}
