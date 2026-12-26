// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSitTarget (Q479, P4.G9.5 sit targets and unsit): a vector and a
// rotation, no answer. The engine declares `void llSitTarget( vector offset,
// rotation rot )` at builtins.txt 478 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1; the pin's body is
// `LSLSystemAPI.cs` 4038-4042 at Pin10 7dbaf74dd6 — a null host returns,
// otherwise `PrimSetSitTarget(m_host, offset != Vector3.Zero, offset, rot)`.
// `PrimSetSitTarget` (4058-4068) sets the part's sit target active for a
// non-zero offset, holding each offset axis to SL's [-300, 300] m and
// normalising the rotation (`NormalizedRot`, 2028-2032: its own test at
// 2031 reads a length under 1e-6 — zero included — or a NaN one as
// identity), and removes it for a zero offset — zero offset, identity
// rotation. The group is marked changed and the part's full
// update scheduled. The state is the part's own (`SceneObjectPart.SetSitTarget`)
// and the region stores do not save it: after a region restart the target is
// off (the 4044-4057 comment). The frame thread answers and applies this call
// (D39): the handler in crates/ferroan-scene/src/frame/scene_sit_target.rs runs
// those rules through the stored scene's own change path, and there is no
// second sit path — sitting itself is Q198/Q199a/Q199b's.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_rotation, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=47900 name=SIT_TARGET args=vr result=void lsl=SitTarget cfn=ll_sit_target tables=ll scene=write

int ll_sit_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    scene_rotation(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SIT_TARGET, args);
}