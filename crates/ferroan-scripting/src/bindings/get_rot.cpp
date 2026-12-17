// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRot (Q497, the G12 Position and rotation row's read): no arguments, a
// rotation answer. The pin's body is `m_host == null ? Quaternion.Identity :
// PartRegionRot(m_host)` (LSLSystemAPI.cs 1995 at Pin10 7dbaf74dd6), and
// PartRegionRot (7621-7634) answers the part's region rotation: on an
// attachment's root, the wearer's rotation — the camera's in mouselook — and
// otherwise GetWorldRotation, a child's the root's times its own. The same
// read as PRIM_ROTATION. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs resolves the owner against the
// stored scene and runs that rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=49702 name=GET_ROT args= result=rotation lsl=GetRot cfn=ll_get_rot tables=ll scene=read

int ll_get_rot(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_ROT, args);
}