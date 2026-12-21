// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetVehicleRotationParam (Q472, the P4.G8.9 Vehicle parameters row): an
// integer and a rotation, no answer. The pin's body is
// `llSetVehicleRotationParam(int param, Quaternion rot)` (LSLSystemAPI.cs
// 2605-2614 at Pin10 7dbaf74dd6), and its order is the one of the row's other
// two parameter calls reversed: the null-host test comes first (2607) and the
// guard after it (2608-2612). The reversal is not an observable difference:
// the float and vector guards carry the same group-present test as their first
// condition (2575-2576 and 2591-2592), so all three bodies answer a part with
// no group silently and shout only for a call the scene holds, and
// `a_gone_part_answers_the_null_host_on_all_seven` in
// crates/ferroan-scene/src/frame/tests/vehicle_replay.rs holds that on both
// surfaces. The guard here refuses a component that is not a number or a code
// that is not `VehicleRotationParamValid` (2555: the reference frame, 44,
// alone) with `LSL Runtime Error:
// llSetVehicleRotationParam(<param>, <value>) is not valid.` through
// `LSLError` (277), the rotation's text OpenMetaverse's `<x, y, z, w>`. The
// body carries no `PhySleep` the other three do (2569, 2586, 2602), and what
// it stores is `NormalizedRot(rot)` (2028-2032: the quaternion divided by its
// length, and the identity for a length under `1e-6` or a NaN one) — not
// `OsslNormalisedRot`, whose zero-remainder arm answers the zero quaternion.
// The call runs `RootPart.SetVehicleRotationParam` (SceneObjectPart.cs
// 3951-3962), which stores nothing on a part that is not yet a vehicle and
// otherwise runs `ProcessRotationVehicleParam` and hands the code and value
// to `PhysActor`. The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs those rules through
// crates/ferroan-scene/src/vehicle.rs and forwards to
// `Physics::scene_vehicle_rotation`.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=47203 name=SET_VEHICLE_ROTATION_PARAM args=ir result=void lsl=SetVehicleRotationParam cfn=ll_set_vehicle_rotation_param tables=ll scene=write

int ll_set_vehicle_rotation_param(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_rotation(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_VEHICLE_ROTATION_PARAM, args);
}
