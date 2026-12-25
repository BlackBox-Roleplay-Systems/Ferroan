// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRotTargetRemove (Q466, the P4.G8.3 targets row): one integer handle, no
// answer. The pin's body (`LSLSystemAPI.cs` 11198-11202 at Pin10
// `7dbaf74dd6`) returns on the null host and otherwise runs
// `SceneObjectGroup.UnRegisterRotTargetWaypoint` (6297-6314): a handle the
// rotation registry does not hold removes nothing and answers nothing — the
// position registry is never consulted except in the trailing emptiness test —
// the script's entry leaves the shared handle list, and the group leaves the
// scene's walk only once both registries are empty (6311-6313).
//
// The frame thread applies this call (D39): the handler in
// `crates/ferroan-scene/src/frame.rs` runs those rules over the stored
// scene's own registries.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated `ferroan_bindings.inc` includes it at the `register_pure` and
// `register_scene` site in `executor.cpp`, where `FerroanSceneArgs`,
// `pure_int` and `scene_invoke` sit above. `build.rs` scans this directory
// and generates the enum, the registration and the Rust dispatch from the
// marker below, so no shared file lists this binding, and a scene binding's
// row edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46603 name=ROT_TARGET_REMOVE args=i result=void lsl=RotTargetRemove cfn=ll_rot_target_remove tables=ll scene=write

int ll_rot_target_remove(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_ROT_TARGET_REMOVE, args);
}