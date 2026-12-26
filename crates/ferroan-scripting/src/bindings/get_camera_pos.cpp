// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCameraPos (Q480b, P4.G9.6b's first camera getter): no arguments, a
// vector answer. The pin's body reads the granting viewer's camera
// (`LSLSystemAPI.cs` 2155-2170 at Pin10 7dbaf74dd6): `GetInventorySelf`
// answers the script's own task-inventory row or null, the row's grant
// decides — a null item or the zero granter answers `<0, 0, 0>` with no
// shout (2157-2159), a mask without `PERMISSION_TRACK_CAMERA` (1024,
// `SlConst.cs` 220) runs `ScriptShoutError("No permissions to track the
// camera")` on DEBUG_CHANNEL and answers `<0, 0, 0>` (2160-2165), and a
// granter the scene holds answers that presence's `CameraPosition`
// (`ScenePresence.cs` 638, filled by the viewer's camera updates through
// `HandleAgentCamerasUpdate` 3039-3059), the absent presence answering
// `<0, 0, 0>` (2166-2169). The frame thread answers this call (D39: it
// owns the scene state): the handler in
// `crates/ferroan-scene/src/frame/scene_camera_getters.rs` resolves the
// owner and the item against the stored scene and reads the granter's
// presence out of the frame's own presence map, and every pin answer — the
// two zeros, the shout and the camera — is the handler's, not this file's.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48004 name=GET_CAMERA_POS args= result=vector lsl=GetCameraPos cfn=ll_get_camera_pos tables=ll scene=read

int ll_get_camera_pos(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CAMERA_POS, args);
}