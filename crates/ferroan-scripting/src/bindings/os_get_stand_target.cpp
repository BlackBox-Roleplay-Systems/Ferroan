// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetStandTarget (Q542, the P4.G21.3 sit ranges and stand targets row): no
// arguments, a vector answer. The pin's body is
// `public Vector3 osGetStandTarget() => m_host?.StandOffset ?? Vector3.Zero;`
// (`LSLSystemAPI.cs` 14173 at Pin10 7dbaf74dd6) over the plain auto-property
// `SceneObjectPart.StandOffset` (`SceneObjectPart.cs` 1470), which has no
// initializer and so answers `Vector3.Zero` on a part no writer touched - the
// zero that means "no stand target", the figure `sit.rs`'s `stand_pose` tests
// for before it poses somebody standing. This is not the sit target position
// this row's `osGetSitTargetPos` answers: the sit target is Q479's (P4.G5, next
// in that lane's queue) and this row writes neither of the sit target's two
// figures, only the stand offset its own two setters write. The body reaches
// neither the gate nor a helper that does, so the marker carries `gate=none`
// and the pin's `osslDefaultEnable.ini` carries no `Allow_osGetStandTarget`
// line. The legacy engine's counterpart is `OSSL_Api.cs` 6171-6174, the same
// field with no null host to answer for.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs reads the part the call's
// owner names, so a getter run after `osSetStandTarget` answers what the setter
// stored and no component is bounded, replaced or snapped on the way out.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.

// ferroan-binding id=54208 name=GET_STAND_TARGET args= result=vector lsl=osGetStandTarget cfn=os_get_stand_target tables=ossl scene=read gate=none

int os_get_stand_target(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_STAND_TARGET, args);
}