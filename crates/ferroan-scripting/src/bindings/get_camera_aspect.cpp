// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetCameraAspect (Q480, the P4.G9.6 Camera row): a float answer with no
// arguments. The pin's body is `return 1.7778f;` (LSLSystemAPI.cs
// 2187-2192 at Pin10 7dbaf74dd6), under the comment that the viewer never
// sends this to the server and the answer is the standard widescreen 16:9
// default: a compile-time constant that reads no scene state and no host.
//
// The route is the scene channel because the grammar offers no other: a pure
// marker's result is `int`, `str` or `outcome` only (bindings_gen.rs's
// parse_result) and Outcome carries no float variant, so a float answer
// exists only on a scene marker — the Q546 wallclock's shape exactly, its
// body reading no scene state either, so the frame relays the constant from
// `ferroan_scripting::camera_aspect` and the D181 request channel carries it
// to the script thread. The grammar gap it stands for — two compile-time
// constants on the frame's blocking path — is recorded in
// docs/found/Q480.md rather than worked around. The pin's body checks no
// host, so the handler answers the constant for a gone part alike, and the
// `ll` table carries no master switch (the `gate` key is ossl's alone).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding, and a scene binding's row edits no
// shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=48002 name=GET_CAMERA_ASPECT args= result=float lsl=GetCameraAspect cfn=ll_get_camera_aspect tables=ll scene=read

int ll_get_camera_aspect(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CAMERA_ASPECT, args);
}