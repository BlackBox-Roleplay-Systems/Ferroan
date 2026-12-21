// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRegionCorner (Q459, the P4.G7.7 region identity and flags row's
// read): no arguments, a vector answer. The pin's body is
// LSLSystemAPI.cs 1854-1861 at Pin10 7dbaf74dd6: a scene with no region info
// answers Vector3.Zero, and otherwise the region's grid position in metres —
// `RegionLocX * Constants.RegionSize` on X, `RegionLocY * Constants.RegionSize`
// on Y and 0 on Z, `Constants.RegionSize` being 256 (Constants.cs 46). Both
// multiplies are `uint * uint` in the pin, so they wrap at 2^32 rather than
// overflowing; the frame's handler does the same, in wrapping arithmetic.
//
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs reads the region's installed
// location pair — the same `RegionInfo.RegionLocX`/`RegionLocY` the SimStats
// report reads — and the zero answer for a scene with none is the frame's,
// not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45900 name=GET_REGION_CORNER args= result=vector lsl=GetRegionCorner cfn=ll_get_region_corner tables=ll scene=read

int ll_get_region_corner(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_CORNER, args);
}