// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGroundRepel (Q466a, P4.G8.3a): a float, an integer and a float, no answer.
// The pin's body is `llGroundRepel(float height, int water, float tau)`
// (LSLSystemAPI.cs 2420-2429 at Pin10 7dbaf74dd6): a null host or a part
// without an actor runs nothing, else the water flag picks the hover type
// exactly as `llSetHoverHeight`'s does and `m_host.SetHoverHeight(height,
// hoverType, tau, repel: true)` runs — Halcyon's `PIDHoverFlag.Ground|Repel`
// (the hover members plus the repel flag, PhysicsActor.cs 559-563), which
// tells an engine the object is only pushed up. Under SecondLife behaviour the
// spring does not tell the two apart and the repel acts as the hover does;
// under InWorldz — the default — it only pushes (JoltPrim.Targets.cs 27-31,
// the comment the port in `crates/ferroan-physics/src/target_body.rs`
// follows). The handler in
// `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs` runs those
// rules, stores the pin's group state with the repel flag set, and forwards
// the request to the physics worker's `set_scene_prim_hover`, the seam the
// region scene's controller host takes, as `llMoveToTarget`'s comment records
// for the request itself and its hosting.

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_float and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46609 name=GROUND_REPEL args=fif result=void lsl=GroundRepel cfn=ll_ground_repel tables=ll scene=write

int ll_ground_repel(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.ints[0] = pure_int(L, 2);
    args.floats[1] = scene_float(L, 3);
    args.float_count = 2;
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GROUND_REPEL, args);
}