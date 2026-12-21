// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRegionName (Q459, the P4.G7.7 region identity and flags row's read):
// no arguments, a text answer. The pin's body is one expression,
// `World?.RegionInfo?.RegionName ?? string.Empty` (LSLSystemAPI.cs 1851 at
// Pin10 7dbaf74dd6): the region's own name, and the empty text when the
// scene holds no region info. The frame thread answers this call (D39: it
// owns the scene state) — the handler in crates/ferroan-scene/src/frame.rs
// reads the name off the installed `RegionInfoModel`, which the region builds
// from `Regions.ini`'s section name, and the empty-text answer for a scene
// with no model is the frame's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45901 name=GET_REGION_NAME args= result=text lsl=GetRegionName cfn=ll_get_region_name tables=ll scene=read

int ll_get_region_name(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_NAME, args);
}