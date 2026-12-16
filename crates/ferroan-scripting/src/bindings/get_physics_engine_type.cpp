// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetPhysicsEngineType (Q531, P4.G18.2): no arguments, a text answer. The
// pin's body (LSLSystemAPI.cs 11829-11835 at Pin10 7dbaf74dd6; the same body
// at Pin9) is the non-throwing one of the three: with the OSSL master switch
// off it answers the empty string, and so does a High threat test the gate
// denies (the function carries no `Allow_` line of its own in the shipped
// configuration, so the default VeryLow ceiling denies it and the answer is
// the empty string until the operator allows it), and otherwise it reads the
// region's physics engine type — `World.PhysicsScene?.EngineType ??
// "unknown"`. Ferroan's frame answers the call (D39: it owns the scene
// state): the handler in crates/ferroan-scene/src/frame.rs runs the gate's
// two non-throwing shapes and answers the engine identity
// (`ferroan_physics::ENGINE_TYPE`, the pin's Jolt module's own constant).
// The entry lives on the `ossl` table under its full name (D167's OSSL
// routing, `slua-patch/ossl-builtins.txt` 107), and the populate sites call
// `register_scene(L, "ossl")` after `register_ossl`, whose placeholder the
// entry replaces before any script runs. Q531's id block is 53100-53199.
//
// The marker's `gate=handler` key records that for the scan: the generated
// master-switch denial Q530 runs in front of every `ossl` scene arm would
// turn this row's denial into the pin's kill shape, and the pin's body
// answers the empty string instead — the handler runs the master-switch and
// threat tests itself and answers both denial shapes, so the generator must
// let the call reach it (the recording's `disabled-type` and `engine-`
// sections carry the two).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=53100 name=GET_PHYSICS_ENGINE_TYPE args= result=text lsl=osGetPhysicsEngineType cfn=os_get_physics_engine_type tables=ossl scene=read gate=handler

int os_get_physics_engine_type(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PHYSICS_ENGINE_TYPE, args);
}
