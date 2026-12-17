// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRootRotation (Q497, the G12 Position and rotation row's read): no
// arguments, a rotation answer. The pin's body is `m_host?.ParentGroup?.
// RootPart is SceneObjectPart root ? PartRegionRot(root) : Quaternion.Identity`
// (LSLSystemAPI.cs 1999-2000 at Pin10 7dbaf74dd6): the root's region rotation
// read — on an attachment's root, the wearer's rotation — so it matches
// llGetRot on the root. The frame thread answers this call (D39): the handler
// in crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene and runs that rule on the root.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=49705 name=GET_ROOT_ROTATION args= result=rotation lsl=GetRootRotation cfn=ll_get_root_rotation tables=ll scene=read

int ll_get_root_rotation(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_ROOT_ROTATION, args);
}