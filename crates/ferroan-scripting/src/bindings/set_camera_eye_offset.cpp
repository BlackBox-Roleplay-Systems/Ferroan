// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetCameraEyeOffset (Q480d, the P4.G9.6d part-camera write row): one
// vector argument, no answer. The pin's body is `m_host.SetCameraEyeOffset`
// and nothing else (LSLSystemAPI.cs 3627-3630 at Pin10 7dbaf74dd6), and that
// setter assigns the field and nothing else (`SceneObjectPart.cs` 5509-5512,
// `m_cameraEyeOffset = v`): no group mark, no `ScheduleFullUpdate`, no
// `TriggerScriptChangedEvent` and no packet, so a viewer learns of the value
// only when it next reads it — the sit response (`ScenePresence.cs`
// 3530-3531 and 3556-3558) and the part's own columns
// (`PGSQLSimulationData.cs` 1901-1903).
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_part_camera.rs writes the stored part's
// field with no stamp and no offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48008 name=SET_CAMERA_EYE_OFFSET args=v result=void lsl=SetCameraEyeOffset cfn=ll_set_camera_eye_offset tables=ll scene=write

int ll_set_camera_eye_offset(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_CAMERA_EYE_OFFSET, args);
}