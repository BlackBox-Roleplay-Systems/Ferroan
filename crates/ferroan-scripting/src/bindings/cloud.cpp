// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llCloud (Q463, the G7.11 wind, cloud and agent environment row's cloud
// half): one vector argument, a float answer. The pin's whole body is
// `return 0f;` under the comment "Cloud density not tracked in OpenSim —
// return 0 (clear sky)" (`LSLSystemAPI.cs` 10137-10141 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a). It tests neither `World` nor
// `m_host` and never reads the offset, so the answer is the constant at every
// position, past every edge and for a gone part alike, and the row's oracle
// clause "cloud at the same offsets" is that one number three times.
//
// The argument is carried because the LSL signature takes one and the marker's
// `args=v` is that signature; the frame's handler reads neither it nor any
// scene state, and takes no call, so the answer is one number at every
// position. A float result has no pure form — the generated pure results are
// `int`, `str` and `outcome` — so, as `llGround` before it (`ground.cpp` id
// 45700, also `args=v result=float`), this is a scene binding.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46300 name=CLOUD args=v result=float lsl=Cloud cfn=ll_cloud tables=ll scene=read

int ll_cloud(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_CLOUD, args);
}