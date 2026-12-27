// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetForce (Q464, the P4.G8.1 Forces, impulses and torque row): no
// arguments, a vector answer. The pin's body is `LSLSystemAPI.cs` 2289-2293 at
// Pin10 7dbaf74dd6, and its own doc at 2285-2288 fixes what it answers: the
// force `llSetForce` stored on the object's root, in region axes, as YEngine
// (`SceneObjectPart.GetForce`) reads it, "rather than the physics actor's,
// which an engine need not keep". `SceneObjectPart.Force` (1760-1781)
// root-forwards on both sides, so a child prim answers its root's vector and a
// group with no parent answers `Vector3.Zero` (2291). The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame/scene_forces.rs
// reads the root's stored vector, which is the part's field and not the
// actor's.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46401 name=GET_FORCE args= result=vector lsl=GetForce cfn=ll_get_force tables=ll scene=read

int ll_get_force(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_FORCE, args);
}
