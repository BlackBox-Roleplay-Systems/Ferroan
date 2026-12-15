// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRemoveVehicleFlags (Q472, the P4.G8.9 Vehicle parameters row): one integer
// and no answer. The pin's body is `llRemoveVehicleFlags(int flags)`
// (LSLSystemAPI.cs 2623-2627 at Pin10 7dbaf74dd6), the same shape as
// llSetVehicleFlags with `remove` true: the null host returns, and otherwise
// the call runs `RootPart.SetVehicleFlags(flags, true)`
// (SceneObjectPart.cs 3912-3923), which clears the word's bits out of
// `vd.m_flags` (`SOPVehicle.ProcessVehicleFlags`, 340-350) and hands it to
// `PhysActor` on a root with an actor. A word of `-1` clears every bit, as the
// controller's own comment names (`VehicleController.cs` 799). The frame
// thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules through
// crates/ferroan-scene/src/vehicle.rs and forwards to
// `Physics::scene_vehicle_flags` with `remove` true.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47205 name=REMOVE_VEHICLE_FLAGS args=i result=void lsl=RemoveVehicleFlags cfn=ll_remove_vehicle_flags tables=ll scene=write

int ll_remove_vehicle_flags(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_REMOVE_VEHICLE_FLAGS, args);
}
