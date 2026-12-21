// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetRegionPos (Q497, the G12 Position and rotation row's write): one
// vector argument, an integer answer. The pin's body (LSLSystemAPI.cs
// 2211-2245 at Pin10 7dbaf74dd6) answers FALSE, with the object left where it
// is, for a deleted group, one in transit, an avatar attachment, a dynamic
// (physical) object, a position more than 10 m outside the region or above
// 4096 m, a NaN component, an object-entry refusal, a parcel refusal, and a
// position past the edge with no region there (RegionExistsAt, 2248-2254);
// below ground the object goes to ground level, and the call is FALSE if that
// is more than 0.1 m up. Inside the region the object takes core's object
// entry check and the rez check when it changes parcel. The frame thread
// answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules through the stored
// scene's own change path, the terrain and the parcels the frame owns, and
// the move reaches the viewers with the frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=49709 name=SET_REGION_POS args=v result=int lsl=SetRegionPos cfn=ll_set_region_pos tables=ll scene=write

int ll_set_region_pos(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_REGION_POS, args);
}