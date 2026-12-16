// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetVehicleType (Q472, the P4.G8.9 Vehicle parameters row): one integer and
// no answer. The pin's body is `llSetVehicleType(int type)`
// (LSLSystemAPI.cs 2557-2570 at Pin10 7dbaf74dd6): a group that is present,
// not deleted and a type `VehicleTypeValid` (2550) refuses — anything outside
// 0 to 5 and InWorldz's 10001 and 10002 — shouts
// `LSL Runtime Error: llSetVehicleType(<type>) is not valid.` through
// `LSLError` (277, `ScriptShoutError`) and returns; the null host returns
// inside the try (2566), and the guard's own first condition is the group
// test (2559), so a call whose part is gone never reaches it; and otherwise
// the call runs
// `RootPart.SetVehicleType(type)` (SceneObjectPart.cs 3874-3897), which drops
// the part's `SOPVehicle`, builds a fresh one for any type but `TYPE_NONE`,
// runs `ProcessTypeChange` over it and hands the code to `PhysActor` when the
// part is its group's root and has an actor. The frame thread answers and
// applies this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs those rules on the stored scene's own part state through
// crates/ferroan-scene/src/vehicle.rs, the port of the scene's `SOPVehicle`
// store, and hands the same code to the physics worker's parameter store
// through `Physics::scene_vehicle_type`, as `PhysActor.VehicleType` takes it.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47200 name=SET_VEHICLE_TYPE args=i result=void lsl=SetVehicleType cfn=ll_set_vehicle_type tables=ll scene=write

int ll_set_vehicle_type(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_VEHICLE_TYPE, args);
}
