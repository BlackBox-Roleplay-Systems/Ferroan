// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSitTargetRot (Q542, the P4.G21.3 sit ranges and stand targets row): no
// arguments, a rotation answer. The pin's body is
// `Quaternion osGetSitTargetRot() => m_host?.SitTargetOrientation ??
// Quaternion.Identity;` (`LSLSystemAPI.cs` 11933 at Pin10 7dbaf74dd6) over
// `SceneObjectPart.SitTargetOrientation` (`SceneObjectPart.cs` 1390-1401),
// whose getter hands back `m_sitTargetOrientation` - declared at 370 as
// `= Quaternion.Identity` and so the identity on a part no writer touched, and
// set by `SetSitTarget` (211-216) or by the property's own setter (1395-1400),
// which Q479's sit-target row writes. The body reaches neither the gate nor a
// helper that does, so the marker carries `gate=none` and the generated arm
// runs no master-switch test, as the position's does; the pin's
// `osslDefaultEnable.ini` carries no `Allow_osGetSitTargetRot` line. The legacy
// engine's counterpart is `OSSL_Api.cs` 6077-6080, the same field with no null
// host to answer for.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=54201 name=GET_SIT_TARGET_ROT args= result=rotation lsl=osGetSitTargetRot cfn=os_get_sit_target_rot tables=ossl scene=read gate=none

int os_get_sit_target_rot(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SIT_TARGET_ROT, args);
}