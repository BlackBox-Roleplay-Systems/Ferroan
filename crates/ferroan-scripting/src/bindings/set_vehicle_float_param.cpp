// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetVehicleFloatParam (Q472, the P4.G8.9 Vehicle parameters row): an
// integer and a float, no answer. The pin's body is
// `llSetVehicleFloatParam(int param, float value)` (LSLSystemAPI.cs
// 2572-2587 at Pin10 7dbaf74dd6). Its guard runs before the null-host test
// and refuses a call whose group is present, not deleted, and whose value is
// not a number or whose code is neither `VehicleFloatParamValid` (2551-2552:
// 24 to 40 but for 30, 31, 34 and 35, and InWorldz's 11001 to 11006) nor
// `VehicleVectorParamValid` (2553-2554) — a vector parameter also takes one
// float for all three of its axes (the comment at 2573) — shouting
// `LSL Runtime Error: llSetVehicleFloatParam(<param>, <value>) is not valid.`
// through `LSLError` (277). A vector's text is OpenMetaverse's `<x, y, z>`,
// which the pin's `value.ToString()` gives and the recording carries. The
// null host returns inside the try (2583); otherwise the call runs
// `RootPart.SetVehicleFloatParam(param, value)` (SceneObjectPart.cs
// 3925-3936), which stores nothing at all on a part that is not yet a vehicle
// — `m_vehicleParams == null` returns before the store and before the actor —
// and otherwise runs `ProcessFloatVehicleParam` and hands the code and value
// to `PhysActor`. The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules through
// crates/ferroan-scene/src/vehicle.rs and forwards to
// `Physics::scene_vehicle_float`.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=47201 name=SET_VEHICLE_FLOAT_PARAM args=if result=void lsl=SetVehicleFloatParam cfn=ll_set_vehicle_float_param tables=ll scene=write

int ll_set_vehicle_float_param(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_VEHICLE_FLOAT_PARAM, args);
}
