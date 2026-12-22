// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llVolumeDetect (Q469, P4.G8.6): one integer argument, no answer. The
// pin's body (`LSLSystemAPI.cs` 11359-11365 at Pin10 7dbaf74dd6) returns on a
// null host group or a deleted group, runs `m_host.ParentGroup.
// RootPart.ScriptSetVolumeDetect(detect != 0)` - the ROOT part whatever the
// host is, so a child prim's call is the whole object's (`SceneObjectPart.cs`
// 5957-5978: the root's own call goes to the group's `ScriptSetVolumeDetect`,
// 3621, which takes every part under the group's current physics, temporary
// and phantom flags, and a child's would be refused once the group already
// holds volume detect - a refusal this call never meets, because it never
// addresses the child) - and then writes the argument into the script's
// `MiscAttributes` under `MiscAttr.VolumeDetect`. Nothing reads that entry
// back: the two readers are the script-injection crossing seam
// (`LSLSystemAPI.cs` 924) and the scheduler's validator
// (`PhloxExecutionScheduler.cs` 3357), so the observable state is the flag,
// and `UpdatePrimFlags` (4930-4948) forces phantom on with volume detect and
// forces it off when volume detect goes off.
//
// This is not the `ossl` table's `osVolumeDetect` (Q531, id 53103): that
// body runs the gate's master switch and addresses the HOST part, so its
// child call is the child's own and is refused under a group that already
// holds volume detect. The two names are the two bodies, and the scan refuses
// a repeated name, so this marker carries the `LL_` prefix.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=46904 name=LL_VOLUME_DETECT args=i result=void lsl=VolumeDetect cfn=ll_volume_detect tables=ll scene=write

int ll_volume_detect(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_LL_VOLUME_DETECT, args);
}