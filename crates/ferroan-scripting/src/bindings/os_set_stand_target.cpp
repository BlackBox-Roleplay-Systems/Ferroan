// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetStandTarget (Q542, the P4.G21.3 sit ranges and stand targets row): one
// vector, no answer. The pin's body is `LSLSystemAPI.cs` 12862-12868 at Pin10
// 7dbaf74dd6: `if (m_host == null) return;`, then `Vector3 old =
// m_host.StandOffset;`, then `m_host.StandOffset = v;` and only then
// `if (!old.ApproxEquals(v) && m_host.ParentGroup != null)
// m_host.ParentGroup.HasGroupChanged = true;` - so the write is unconditional
// and only the group mark reads the comparison. The field behind it is the
// plain auto-property `SceneObjectPart.StandOffset` (`SceneObjectPart.cs`
// 1470), which has no setter body, no schedule, no bound and no packet; the
// pin's own header carries no limit and the legacy engine leaves the same
// question open in a `// todo add limits ?` comment (`OSSL_Api.cs` 6140). The
// body reaches neither the gate nor a helper that does, so the marker carries
// `gate=none` and the pin's `osslDefaultEnable.ini` carries no
// `Allow_osSetStandTarget` line.
//
// This is the offset somebody stands up at, and it is not the sit target
// position and rotation this row's two `osGetSitTarget*` calls read: those
// belong to Q479's sit-target row (P4.G5, next in that lane's queue) and this
// row writes neither of them. `StandOffset` is the part of the stand this row
// does write, and the stand pose that reads it already exists in Ferroan
// (`crates/ferroan-scene/src/sit.rs`, `stand_pose`, over
// `StandPoseFacts::stand_offset`), so the field is stored, saved and used
// before this row and this row only adds the writers. The frame handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs runs the pin's
// write-then-mark shape and stores the vector on the part the call's owner
// names (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector and
// scene_invoke sit above. build.rs scans this directory and generates the enum,
// the registration and the Rust dispatch from the marker below, so no shared
// file lists this binding.

// ferroan-binding id=54204 name=SET_STAND_TARGET args=v result=void lsl=osSetStandTarget cfn=os_set_stand_target tables=ossl scene=write gate=none

int os_set_stand_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_STAND_TARGET, args);
}