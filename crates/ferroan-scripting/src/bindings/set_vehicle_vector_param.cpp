// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetVehicleVectorParam (Q472, the P4.G8.9 Vehicle parameters row): an
// integer and a vector, no answer. The pin's body is
// `llSetVehicleVectorParam(int param, Vector3 vec)` (LSLSystemAPI.cs
// 2589-2603 at Pin10 7dbaf74dd6). Its guard runs before the null-host test
// and refuses a call whose group is present, not deleted, and whose value has
// a component that is not a number or whose code is not
// `VehicleVectorParamValid` (2553-2554: 16 to 20, the four per-axis motor
// timescales 30, 31, 34 and 35, and InWorldz's two wind efficiencies 12001
// and 12002), shouting `LSL Runtime Error: llSetVehicleVectorParam(<param>,
// <value>) is not valid.` through `LSLError` (277), the vector's text
// OpenMetaverse's `<x, y, z>`. The null host returns inside the try (2599);
// otherwise the call runs `RootPart.SetVehicleVectorParam(param, vec)`
// (SceneObjectPart.cs 3938-3949), which stores nothing on a part that is not
// yet a vehicle and otherwise runs `ProcessVectorVehicleParam` and hands the
// code and value to `PhysActor`. The frame thread answers and applies this
// call (D39): the handler in crates/ferroan-scene/src/frame.rs runs those
// rules through crates/ferroan-scene/src/vehicle.rs and forwards to
// `Physics::scene_vehicle_vector`.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_vector, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=47202 name=SET_VEHICLE_VECTOR_PARAM args=iv result=void lsl=SetVehicleVectorParam cfn=ll_set_vehicle_vector_param tables=ll scene=write

int ll_set_vehicle_vector_param(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_vector(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_VEHICLE_VECTOR_PARAM, args);
}
