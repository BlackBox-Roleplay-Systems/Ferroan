// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llForceMouselook (Q480d, the P4.G9.6d part-camera write row): one integer
// argument, no answer. The pin's body is `m_host.SetForceMouselook(mouselook
// != 0)` and nothing else (LSLSystemAPI.cs 3691-3694 at Pin10
// 7dbaf74dd6) — the integer becomes the flag by a comparison against zero, so
// every non-zero value, negative ones included, stores true — and that setter
// assigns the field and nothing else (`SceneObjectPart.cs` 5514-5517,
// `m_forceMouselook = force`): no group mark, no `ScheduleFullUpdate`, no
// `TriggerScriptChangedEvent` and no packet. The flag reaches a viewer through
// the sit response (`ScenePresence.cs` 3533 and 3556-3558) and the part's own
// column (`PGSQLSimulationData.cs` 1909-1912). The frame thread answers and
// applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_part_camera.rs writes the stored part's
// field with no stamp and no offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48011 name=FORCE_MOUSELOOK args=i result=void lsl=ForceMouselook cfn=ll_force_mouselook tables=ll scene=write

int ll_force_mouselook(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_FORCE_MOUSELOOK, args);
}