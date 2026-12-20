// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llScaleByFactor (Q498, the G12 Scale row's group write): one float
// argument, an integer answer — 1 when every part of the host's group was
// scaled, 0 when nothing was. The pin's body (LSLSystemAPI.cs 2049-2076 at
// Pin10 7dbaf74dd6) answers 0 on the null host, a deleted group and a factor
// at or below zero, then checks every part of `m_host.ParentGroup.Parts`:
// any axis of `part.Scale * factor` outside [0.01, 64] — the comparisons are
// strict, so a product exactly at a bound passes — answers 0 with nothing
// written. Otherwise every part resizes (`SceneObjectPart.Resize`, 3304,
// which clamps again to the scene's limits and schedules the part's full
// update), every non-root part's `OffsetPosition` scales by the factor, the
// group is marked changed and scheduled for a full update, and the call
// answers 1. The body checks no physics flag — a physical group scales like
// any other — and checks no permission. The frame thread answers and applies
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs runs
// those rules through the stored scene's own change path, and the change
// reaches the viewers with the frame's next offer, in frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=49800 name=SCALE_BY_FACTOR args=f result=int lsl=ScaleByFactor cfn=ll_scale_by_factor tables=ll scene=write

int ll_scale_by_factor(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SCALE_BY_FACTOR, args);
}
