// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetVehicleFlags (Q472, the P4.G8.9 Vehicle parameters row): one integer
// and no answer. The pin's body is `llSetVehicleFlags(int flags)`
// (LSLSystemAPI.cs 2617-2621 at Pin10 7dbaf74dd6): the null host returns, and
// otherwise the call runs `RootPart.SetVehicleFlags(flags, false)`
// (SceneObjectPart.cs 3912-3923), which stores nothing on a part that is not
// yet a vehicle and otherwise ORs the word into `vd.m_flags`
// (`SOPVehicle.ProcessVehicleFlags`, 340-350) and hands it to `PhysActor` on a
// root with an actor. No bit is tested on either side: the comment at 2616
// names `VEHICLE_FLAG_CAMERA_DECOUPLED`, which the scene's store keeps, as the
// reason Halcyon's "is not implemented" error is not needed here. The frame
// thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules through
// crates/ferroan-scene/src/vehicle.rs and forwards to
// `Physics::scene_vehicle_flags` with `remove` false.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47204 name=SET_VEHICLE_FLAGS args=i result=void lsl=SetVehicleFlags cfn=ll_set_vehicle_flags tables=ll scene=write

int ll_set_vehicle_flags(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_VEHICLE_FLAGS, args);
}
