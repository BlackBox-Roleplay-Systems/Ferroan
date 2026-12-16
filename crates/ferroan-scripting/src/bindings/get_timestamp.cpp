// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetTimestamp (Q510, the P4.G12.13 Time row's read): no arguments, a
// text answer — the UTC timestamp. The pin's body is
// `DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ")` (LSLSystemAPI.cs
// 1884 at Pin10 7dbaf74dd6): the literal `T` and `Z`, six fractional digits
// truncated from the reading. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs reads its wall instant — the
// verification cell when a test injects one, the host clock otherwise —
// and formats the same shape. Like the other three "now" getters this has
// no pin seam, so the recording holds the tool's asserted verdict lines for
// it (docs/found/Q510.md) and the replay injects the fixed instant and
// asserts the exact pin-format text.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51005 name=GET_TIMESTAMP args= result=text lsl=GetTimestamp cfn=ll_get_timestamp tables=ll scene=read

int ll_get_timestamp(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_TIMESTAMP, args);
}