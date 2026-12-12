// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetGeometricCenter (Q496, the G12.2 object-details row's read): no
// arguments, a vector answer. The pin's body is `LSLSystemAPI.cs`
// 2150-2154 at Pin10 7dbaf74dd6 — a null host answers <0, 0, 0>, else
// `m_host.GetGeometricCenter()` — which is
// `SceneObjectPart.GetGeometricCenter` (`SceneObjectPart.cs` 2703-2710), a
// deleted group answering <0, 0, 0> there, and then
// `SceneObjectGroup.GetGeometricCenter` (`SceneObjectGroup.cs`
// 6481-6502): the average of every non-root part's `OffsetPosition`, the
// root contributing nothing to the sum and still counting in the divisor,
// and <0, 0, 0> below two parts. The average is root-relative and
// unrotated, which is the `getCenterOffset` half of what Ferroan already
// computes in `bounds_radius_and_center` (stored_scene.rs 970) before that
// function rotates it and adds the root position; the frame thread answers
// this call (D39) through the handler in crates/ferroan-scene/src/frame.rs.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file for its answer: the answer is the frame's
// handler.

// ferroan-binding id=49601 name=GET_GEOMETRIC_CENTER args= result=vector lsl=GetGeometricCenter cfn=ll_get_geometric_center tables=ll scene=read

int ll_get_geometric_center(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_GEOMETRIC_CENTER, args);
}