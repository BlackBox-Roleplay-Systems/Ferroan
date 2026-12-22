// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCameraRot (Q480b, P4.G9.6b's second camera getter): no arguments, a
// rotation answer. The pin's body is `llGetCameraPos`'s over the quaternion
// (`LSLSystemAPI.cs` 2171-2186 at Pin10 7dbaf74dd6): the same three gates on
// the script's own item's grant — a null item or the zero granter answers
// `Quaternion.Identity` with no shout (2173-2175), a mask without
// `PERMISSION_TRACK_CAMERA` (1024, `SlConst.cs` 220) runs
// `ScriptShoutError("No permissions to track the camera")` on DEBUG_CHANNEL
// and answers `Quaternion.Identity` (2176-2181) — and the granting presence's
// `CameraRotation` (`ScenePresence.cs` 639, private setter, filled only by
// `HandleAgentCamerasUpdate` 3039-3059 through `Util.Axes2Rot`), the absent
// presence answering `Quaternion.Identity` (2182-2185). The frame thread
// answers this call (D39: it owns the scene state): the handler in
// `crates/ferroan-scene/src/frame/scene_camera_getters.rs` reads the granter's
// presence's stored camera rotation — Ferroan's own port of the pin's
// axes-to-rotation (`crates/ferroan-scene/src/motion.rs`'s
// `axes_to_rotation`, `Util.cs` 337-388) — and every pin answer is the
// handler's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48005 name=GET_CAMERA_ROT args= result=rotation lsl=GetCameraRot cfn=ll_get_camera_rot tables=ll scene=read

int ll_get_camera_rot(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CAMERA_ROT, args);
}