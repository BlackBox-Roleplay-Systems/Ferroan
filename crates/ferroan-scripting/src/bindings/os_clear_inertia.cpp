// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osClearInertia (Q530, the G18.1 Inertia row's write): no arguments, no
// answer. The pin's body is `LSLSystemAPI.cs` 12834-12840 at Pin10
// 7dbaf74dd6: the bare `OsslCheck()` master switch, then a null or deleted
// group returns, and the body calls
// `SetInertiaData(-1, Vector3.Zero, Vector3.Zero, Vector4.Zero)` — the
// group method's negative-mass arm nulls the stored override
// (`SceneObjectGroup.cs` 6573-6590: `TotalMass < 0` sets
// `RootPart.PhysicsInertia = null`) and still hands the value to the root's
// actor, whose empty virtual writes nothing. The frame thread applies this
// call (D39): the handler in crates/ferroan-scene/src/frame.rs nulls the
// root's stored override through the stored scene's own path and forwards
// the negative-mass value to the worker at the next hand-off, as the pin's
// `pa?.SetInertiaData` does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// `ossl` table's arm runs the master-switch test the marker's table names
// (the pin's `OsslCheck()` at the top of the body) before the block is
// decoded, as the generated dispatch does for every `ossl` scene marker.

// ferroan-binding id=53004 name=CLEAR_INERTIA args= result=void lsl=osClearInertia cfn=os_clear_inertia tables=ossl scene=write

int os_clear_inertia(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_CLEAR_INERTIA, args);
}