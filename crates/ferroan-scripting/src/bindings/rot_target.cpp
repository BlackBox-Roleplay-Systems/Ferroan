// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRotTarget (Q466, the P4.G8.3 targets row): a rotation and a float, and
// the integer handle the registration answers. The pin's body
// (`LSLSystemAPI.cs` 11190-11196 at Pin10 `7dbaf74dd6`) answers -1 on the null
// host and otherwise runs `WhileOurs` over
// `SceneObjectGroup.RegisterRotTargetWaypoint` (6264-6295): the handle comes
// from `SceneBase.AllocateIntId` (`SceneBase.cs` 295-298), the tolerance is
// stored **raw in radians** (6270) — the position kind's is squared (6322), so
// the two kinds' negative tolerances do not mirror each other — the script's
// handle list holds at most eight entries shared between the two kinds and the
// oldest is evicted silently at the ninth (6279-6286, the rotation registry
// tried first and the position registry behind it), and the group joins the
// scene's `m_groupsWithTargets` walk (6292, `Scene.cs` 2048-2052).
//
// Phlox stores the rotation the VM holds and coerces nothing; YEngine's wrapper
// (`LSL_Api.cs` 2853-2871 through `LSL_Types.cs` 722-731) normalizes it and
// maps the all-zero rotation to the identity. D124 makes the Phlox body the
// reference, so this row stores the raw four components and the recording runs
// on Phlox.
//
// The frame thread answers and applies this call (D39): the handler in
// `crates/ferroan-scene/src/frame.rs` runs those rules over the stored
// scene's own registries, and the two rotation events the check raises
// (`at_rot_target` and `not_at_rot_target`, the engine's `LSLEvent` 22 and 23)
// are posted from the frame's per-frame walk, the counterpart of
// `Scene.Update`'s `CheckAtTargets()` (`Scene.cs` 1832, 2060-2082).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated `ferroan_bindings.inc` includes it at the `register_pure` and
// `register_scene` site in `executor.cpp`, where `FerroanSceneArgs`,
// `scene_rotation`, `scene_float` and `scene_invoke` sit above. `build.rs`
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=46602 name=ROT_TARGET args=rf result=int lsl=RotTarget cfn=ll_rot_target tables=ll scene=write

int ll_rot_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_rotation(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_ROT_TARGET, args);
}