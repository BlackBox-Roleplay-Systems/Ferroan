// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetVehicleFlags (Q472, the P4.G8.9 Vehicle parameters row): no argument
// and one integer. The pin's body is `llGetVehicleFlags()`
// (LSLSystemAPI.cs 22346-22353 at Pin10 7dbaf74dd6, declared at
// ISystemAPI.cs 1105): a part with no group or a deleted one answers 0, and
// otherwise it answers `(int)vehicle.vd.m_flags` — the word the scene's
// `SOPVehicle` holds on the group's root part, the same store
// llSetVehicleType, llSetVehicleFlags and llRemoveVehicleFlags write
// (SceneObjectPart.cs 3912-3923) — or 0 when the part is not a vehicle at all,
// `VehicleParams` being null until a type other than `TYPE_NONE` is set
// (3874-3897). The read consults no physics flag, so it answers on a physical
// prim as on any other, and it takes no `PhySleep`. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs reads the
// stored scene's own part state, the read `crates/ferroan-scene/src/vehicle.rs`
// writes.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=47206 name=GET_VEHICLE_FLAGS args= result=int lsl=GetVehicleFlags cfn=ll_get_vehicle_flags tables=ll scene=read

int ll_get_vehicle_flags(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_VEHICLE_FLAGS, args);
}
