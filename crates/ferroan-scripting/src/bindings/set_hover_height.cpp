// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetHoverHeight (Q466a, P4.G8.3a): a float, an integer and a float, no
// answer. The pin's body is `llSetHoverHeight(float height, int water, float
// tau)` (LSLSystemAPI.cs 2406-2413 at Pin10 7dbaf74dd6): a null host or a
// part without an actor runs nothing — the guard the pin's own tests pin
// (`HoverWaterFlagTests.cs`, the actor-less part answering nothing) — else
// the water flag picks the hover type (nonzero: `PIDHoverType.
// GroundAndWater`, zero: `PIDHoverType.Ground`, the SL wiki's "whichever is
// higher" reading the comment cites) and `m_host.SetHoverHeight(height,
// hoverType, tau)` runs: the part's forwards to the group
// (SceneObjectPart.cs 2773-2776), an attachment's routes on to the wearer's
// presence and returns (SceneObjectGroup.cs 3866-3874), and a free group
// with an actor remembers the request under its grab lock
// (`m_scriptHoverActive = height != 0f`, then height, type, tau and the
// repel flag, 3886-3895) and writes the actor: a nonzero height sets
// `PIDHoverHeight/Type/Tau/Repel` and `PIDHoverActive = true`, a zero height
// only clears `PIDHoverActive` (3897-3908) — the JoltPrim fields
// (JoltPrim.Targets.cs 120-172, the height clamped to ±4096 by the setter)
// JoltScene's `_targeted` set steps through the laws Ferroan ported in Q128
// (`crates/ferroan-physics/src/target_body.rs`).
//
// The handler in `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs`
// runs the group's rules — the actor-presence guard, the water flag, the
// zero-height clear — stores the pin's group state on the stored scene's root
// and forwards the request to the physics worker's `set_scene_prim_hover`,
// which commands the controller this row hosts on the region scene's own
// bodies and points the spring at the surface the water flag picked, the
// region's water level for `GroundAndWater`. The attachment's branch waits on
// the wearer-side forces (P3.26, queue Q174), which Ferroan's avatar port
// marks as having no hover writer yet.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_float and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46607 name=SET_HOVER_HEIGHT args=fif result=void lsl=SetHoverHeight cfn=ll_set_hover_height tables=ll scene=write

int ll_set_hover_height(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.ints[0] = pure_int(L, 2);
    args.floats[1] = scene_float(L, 3);
    args.float_count = 2;
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_HOVER_HEIGHT, args);
}