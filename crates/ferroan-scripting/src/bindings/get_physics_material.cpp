// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPhysicsMaterial (Q469, P4.G8.6): no arguments, a list answer. The
// pin's body (`LSLSystemAPI.cs` 2628-2639 at Pin10 7dbaf74dd6) answers an
// empty list on a null host and otherwise
// `new LSLList(new object[] { m_host.GravityModifier, m_host.Restitution,
// m_host.Friction, m_host.Density })` - four floats in that order, read off
// the part's own properties (`SceneObjectPart.cs` 1978-2068, whose defaults
// are gravity 1.0, restitution 0.5, friction 0.6 and density 1000.0 at
// 408-411). The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the stored part's four fields and
// answers them as the list.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46905 name=GET_PHYSICS_MATERIAL args= result=list lsl=GetPhysicsMaterial cfn=ll_get_physics_material tables=ll scene=read

int ll_get_physics_material(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PHYSICS_MATERIAL, args);
}