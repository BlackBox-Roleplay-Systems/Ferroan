// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetWallclock (Q510, the P4.G12.13 Time row's read): no arguments, a
// float answer — the truncated whole seconds since midnight in the region's
// wall-clock zone. The pin's body is
// `WallclockZone.SecondsSinceMidnight(WallclockUtcNow(), WallclockTimeZone)`
// (LSLSystemAPI.cs 1912 at Pin10 7dbaf74dd6): `WallclockUtcNow` (1886) is
// the harness's test seam for "now", and `WallclockTimeZone` (1895-1910)
// reads `GetWallclockTimeZone` from `[InWorldz.Phlox]`, else `[YEngine]`,
// else UTC, cached for the script's life; an unknown id resolves to UTC
// with one warning (`WallclockZone.cs`). The frame thread answers this call
// (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame.rs resolves the zone it read at scene open
// and the instant — its verification cell when a test injects one, the host
// clock otherwise — and converts as `WallclockZone.SecondsSinceMidnight`
// does. The floats follow the pin's arithmetic step for step.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=51000 name=GET_WALLCLOCK args= result=float lsl=GetWallclock cfn=ll_get_wallclock tables=ll scene=read

int ll_get_wallclock(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_WALLCLOCK, args);
}