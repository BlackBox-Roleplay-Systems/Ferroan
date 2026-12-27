// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSitTargetPos (Q542, the P4.G21.3 sit ranges and stand targets row): no
// arguments, a vector answer. The pin's body is
// `Vector3 osGetSitTargetPos() => m_host?.SitTargetPosition ?? Vector3.Zero;`
// (`LSLSystemAPI.cs` 11930 at Pin10 7dbaf74dd6) over
// `SceneObjectPart.SitTargetPosition` (`SceneObjectPart.cs` 1403-1414), whose
// getter hands back `m_sitTargetPosition`, declared at 371 with no initializer
// and so `Vector3.Zero` on a part no writer touched, and set by `SetSitTarget`
// (211-216) or by the property's own setter (1408-1413), which Q479's row
// writes. The body reaches neither the gate nor a helper
// that does, so the marker carries `gate=none` and the generated arm runs no
// master-switch test: under `AllowOSFunctions = false` the pin answers the
// position, and the pin's `osslDefaultEnable.ini` carries no
// `Allow_osGetSitTargetPos` line for a body that never reads one. The legacy
// engine's counterpart is `OSSL_Api.cs` 6072-6075, the same field with no null
// host to answer for.
//
// The sit target itself is Q479's (the P4.G5 sit target functions, next in
// that lane's queue) and this row writes none of it: the call only reads the
// figure a sit-target writer left, and the frame's handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs answers it from the part
// the call's owner names (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.

// ferroan-binding id=54200 name=GET_SIT_TARGET_POS args= result=vector lsl=osGetSitTargetPos cfn=os_get_sit_target_pos tables=ossl scene=read gate=none

int os_get_sit_target_pos(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SIT_TARGET_POS, args);
}