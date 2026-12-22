// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetUnixTime (Q510, the P4.G12.13 Time row's read): no arguments, an
// int answer — the Unix seconds. The pin's body is
// `(int)DateTimeOffset.UtcNow.ToUnixTimeSeconds()` (LSLSystemAPI.cs 1914 at
// Pin10 7dbaf74dd6): the C# int cast, which wraps past 2^31 the way
// Ferroan's `as i32` does. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs reads its wall instant — the
// verification cell when a test injects one, the host clock otherwise —
// and casts the same way. Like the other three "now" getters this has no
// pin seam, so the recording holds the tool's asserted verdict lines for
// it (docs/found/Q510.md) and the replay injects the fixed instant and
// asserts the exact value.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51007 name=GET_UNIX_TIME args= result=int lsl=GetUnixTime cfn=ll_get_unix_time tables=ll scene=read

int ll_get_unix_time(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_UNIX_TIME, args);
}