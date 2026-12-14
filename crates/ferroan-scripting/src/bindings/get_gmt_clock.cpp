// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetGMTclock (Q510, the P4.G12.13 Time row's read): no arguments, a
// float answer — the seconds since midnight UTC, the fraction kept. The
// pin's body is `(float)DateTime.UtcNow.TimeOfDay.TotalSeconds`
// (LSLSystemAPI.cs 1913 at Pin10 7dbaf74dd6): not truncated, as
// `llGetWallclock` is — the day's ticks over 10^7 as a double, then the
// float cast. The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads its wall instant — the
// verification cell when a test injects one, the host clock otherwise —
// and keeps the pin's float order. Like the other three "now" getters
// this has no pin seam, so the recording holds the tool's asserted verdict
// lines for it (docs/found/Q510.md) and the replay injects the fixed
// instant and asserts the exact value.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51006 name=GET_GMT_CLOCK args= result=float lsl=GetGMTclock cfn=ll_get_gmt_clock tables=ll scene=read

int ll_get_gmt_clock(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_GMT_CLOCK, args);
}