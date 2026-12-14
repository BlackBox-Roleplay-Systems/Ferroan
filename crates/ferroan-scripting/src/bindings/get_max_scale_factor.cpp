// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetMaxScaleFactor (Q498, the G12 Scale row's read): no arguments, a
// float answer. The pin's body (LSLSystemAPI.cs 2077-2091 at Pin10
// 7dbaf74dd6) answers 1 on the null host and on a part whose group is null;
// otherwise it folds `64 / axis` over every part of `m_host.ParentGroup.Parts`
// with .NET's `Math.Min` — the smallest maximum factor `llScaleByFactor`
// could use — and rounds the fold to five places, answering 1 when no part
// constrained it (every quotient infinite, a zero-scale group). A zero axis
// divides to infinity and `Math.Min` keeps the finite side; an infinite fold
// is the sentinel's own. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs walks the stored scene's group
// and runs that fold, and the pin's answer for the gone part is the frame's,
// not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=49801 name=GET_MAX_SCALE_FACTOR args= result=float lsl=GetMaxScaleFactor cfn=ll_get_max_scale_factor tables=ll scene=read

int ll_get_max_scale_factor(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_MAX_SCALE_FACTOR, args);
}
