// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetInertiaAsSphere (Q530, the G18.1 Inertia row's write): a mass, a
// radius and a centre of mass, no answer. The pin's body is
// `LSLSystemAPI.cs` 12811-12818 at Pin10 7dbaf74dd6: the bare `OsslCheck()`
// master switch, then a null or deleted group and a negative mass all
// return, and the body computes `t = 0.4f * mass * radius * radius`, the
// inertia `(t, t, t)` and the identity quaternion `(0, 0, 0, 1)` built in
// the body — the call takes no rotation. The frame thread applies this call
// (D39): the handler in crates/ferroan-scene/src/frame.rs stores the
// override on the group root through the stored scene's own path and
// forwards it to the worker at the next hand-off, where the Jolt module's
// empty virtual writes nothing.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float,
// scene_vector, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler. The `ossl` table's arm runs the
// master-switch test the marker's table names (the pin's `OsslCheck()` at
// the top of the body) before the block is decoded, as the generated
// dispatch does for every `ossl` scene marker.

// ferroan-binding id=53003 name=SET_INERTIA_AS_SPHERE args=ffv result=void lsl=osSetInertiaAsSphere cfn=os_set_inertia_as_sphere tables=ossl scene=write

int os_set_inertia_as_sphere(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.floats[1] = scene_float(L, 2);
    args.float_count = 2;
    scene_vector(L, 3, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_INERTIA_AS_SPHERE, args);
}