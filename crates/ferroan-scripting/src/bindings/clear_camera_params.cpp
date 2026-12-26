// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llClearCameraParams (Q480c, P4.G9.6c's second call): no arguments, no
// answer. The pin's body is `LSLSystemAPI.cs` 3669-3679 at Pin10
// 7dbaf74dd6, and the whole of it after the gate is one send (3678): the
// granter's viewer gets one `ClearFollowCamProperties` for the object's
// root UUID. The gate is the script's own item's grant and, unlike the
// camera getters, every refused leg returns silently — a null item
// (3672), a zero granter or a mask without `PERMISSION_CONTROL_CAMERA`
// (2048, `SlConst.cs` 213) tested together (3675), and a granter the
// scene does not hold or holds as a child agent (3676-3677). The pin's own
// comment at 3673-3674 names the divergence it keeps: SL shouts an error
// there and Halcyon, which is what the pin is, does not. The setter above
// is silent on every refused leg too, so neither call shouts and neither
// carries a delay.
//
// The frame thread answers and sends this call (D39: it owns the scene
// state, and the script thread blocks for the answer while the frame
// answers its own request loop): the handler in
// `crates/ferroan-scene/src/frame/scene_camera_params.rs` runs the gate
// and the send, the packet reaching the granter's own circuit through the
// frame's single-viewer send.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48007 name=CLEAR_CAMERA_PARAMS args= result=void lsl=ClearCameraParams cfn=ll_clear_camera_params tables=ll scene=write

int ll_clear_camera_params(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_CLEAR_CAMERA_PARAMS, args);
}
