// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCameraFOV (Q480, the P4.G9.6 Camera row): a float answer with no
// arguments, the twin of llGetCameraAspect's binding. The pin's body is
// `return 1.0472f;` (LSLSystemAPI.cs 2193-2198 at Pin10 7dbaf74dd6), under
// the comment that the viewer never sends this to the server and the answer
// is the Firestorm default vertical FOV in radians: a compile-time constant
// that reads no scene state and no host.
//
// The route is the scene channel for the same grammar reason the aspect's is:
// a float answer exists only on a scene marker (bindings_gen.rs's
// parse_result), so the frame relays the constant from
// `ferroan_scripting::camera_fov` over the D181 request channel, the Q546
// wallclock's shape. The recording's `fov` line carries the constant's exact
// bits through the script's own formatter, so an answer one ulp off — or the
// aspect's value in this slot — fails the compare.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48003 name=GET_CAMERA_FOV args= result=float lsl=GetCameraFOV cfn=ll_get_camera_fov tables=ll scene=read

int ll_get_camera_fov(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CAMERA_FOV, args);
}