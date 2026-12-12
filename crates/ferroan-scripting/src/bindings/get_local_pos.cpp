// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetLocalPos (Q497, the G12 Position and rotation row's read): no
// arguments, a vector answer. The pin's body is `m_host == null ? Vector3.Zero
// : PartLocalPos(m_host)` (LSLSystemAPI.cs 1983 at Pin10 7dbaf74dd6), and
// PartLocalPos (7606-7611) answers a root's region position — an attachment's
// root, its AttachedPos, the offset from the attach point — and a child's
// OffsetPosition, the offset from the root. The same read as PRIM_POS_LOCAL.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene and runs that rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=49701 name=GET_LOCAL_POS args= result=vector lsl=GetLocalPos cfn=ll_get_local_pos tables=ll scene=read

int ll_get_local_pos(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_LOCAL_POS, args);
}