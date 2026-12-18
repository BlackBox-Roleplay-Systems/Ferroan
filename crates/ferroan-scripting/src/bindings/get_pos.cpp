// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPos (Q497, the G12 Position and rotation row's read): no arguments, a
// vector answer. The pin's body is `m_host == null ? Vector3.Zero :
// SlCompatiblePosition(m_host)` (LSLSystemAPI.cs 1963 at Pin10
// 7dbaf74dd6), and SlCompatiblePosition (1973-1980) answers the part's
// AbsolutePosition — a root's region position, a child's group position plus
// its offset turned by the root's rotation — except for a child of an
// attachment, which answers its offset turned by the wearer's rotation plus
// the wearer's position. The frame thread answers this call (D39: it owns the
// scene state): the handler in crates/ferroan-scene/src/frame.rs resolves the
// owner against the stored scene and runs that rule, and the pin's answer for
// the gone part (Vector3.Zero) and for the attachment's wearer case is the
// frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=49700 name=GET_POS args= result=vector lsl=GetPos cfn=ll_get_pos tables=ll scene=read

int ll_get_pos(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_POS, args);
}