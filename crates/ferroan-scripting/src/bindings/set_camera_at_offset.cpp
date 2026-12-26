// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetCameraAtOffset (Q480d, the P4.G9.6d part-camera write row): one vector
// argument, no answer. The pin's body is `m_host.SetCameraAtOffset` and
// nothing else (LSLSystemAPI.cs 3632-3635 at Pin10 7dbaf74dd6), and that
// setter assigns the field and nothing else (`SceneObjectPart.cs`
// 5504-5507, `m_cameraAtOffset = v`): no group mark, no `ScheduleFullUpdate`,
// no `TriggerScriptChangedEvent` and no packet, so a viewer learns of the
// value only when it next reads it — the sit response (`ScenePresence.cs`
// 3530-3560) and the part's own columns (`PGSQLSimulationData.cs`
// 1905-1907). The frame thread answers and applies this call (D39): the
// handler in crates/ferroan-scene/src/frame/scene_part_camera.rs writes the
// stored part's field with no stamp and no offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48009 name=SET_CAMERA_AT_OFFSET args=v result=void lsl=SetCameraAtOffset cfn=ll_set_camera_at_offset tables=ll scene=write

int ll_set_camera_at_offset(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_CAMERA_AT_OFFSET, args);
}