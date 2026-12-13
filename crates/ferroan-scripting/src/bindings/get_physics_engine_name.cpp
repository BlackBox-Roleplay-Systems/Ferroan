// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetPhysicsEngineName (Q531, P4.G18.2): no arguments, a text answer. The
// pin's body (LSLSystemAPI.cs 11838-11843 at Pin10 7dbaf74dd6; the same body
// at Pin9) makes the bare `OsslCheck()` — the gate's master switch only
// (OsslGate.cs 115-119), which throws and stops the script with the gate's
// text when the switch is off — and then answers the region's physics engine
// name: `"NoEngine"` for a null physics scene, otherwise
// `EngineName ?? "UnknownEngine"`. Ferroan's frame answers the call (D39):
// the handler in crates/ferroan-scene/src/frame.rs runs the master-switch
// check and answers the engine identity (`ferroan_physics::ENGINE_NAME`, the
// pin's Jolt module's own `"Jolt 5.x"`); Ferroan's frame always starts its
// engine, so the null-scene branch has no counterpart in a running region.
// The entry lives on the `ossl` table under its full name (D167's OSSL
// routing, `slua-patch/ossl-builtins.txt` 108), registered like its siblings.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=53101 name=GET_PHYSICS_ENGINE_NAME args= result=text lsl=osGetPhysicsEngineName cfn=os_get_physics_engine_name tables=ossl scene=read

int os_get_physics_engine_name(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PHYSICS_ENGINE_NAME, args);
}
