// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInertiaData (Q530, the G18.1 Inertia row's read): no arguments, a
// four-element list answer. The pin's body is `LSLSystemAPI.cs` 12143-12162
// at Pin10 7dbaf74dd6: the bare `OsslCheck()` master switch, then an empty
// list for a null or deleted group, and otherwise the group's
// `GetInertiaData` (`SceneObjectGroup.cs` 6547-6571) — a physical root's
// actor base data, a non-physical part's computed mass, centre of mass minus
// the position turned by the conjugate of the root rotation, zero inertia
// and zero aux — with the mass, the inertia and the aux's first three terms
// divided by the mass when the mass is positive. The list is the mass, the
// centre, the inertia and the aux as a rotation. The frame thread answers
// this call (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene, reads the worker's part states and runs that rule, so the answer is
// the frame's, not this file's.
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

// ferroan-binding id=53000 name=GET_INERTIA_DATA args= result=list lsl=osGetInertiaData cfn=os_get_inertia_data tables=ossl scene=read

int os_get_inertia_data(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_INERTIA_DATA, args);
}