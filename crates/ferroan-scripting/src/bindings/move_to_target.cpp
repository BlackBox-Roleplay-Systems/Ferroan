// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llMoveToTarget (Q466a, P4.G8.3a): a vector and a float, no answer. The
// pin's body is `llMoveToTarget(Vector3 target, float tau)` (LSLSystemAPI.cs
// 2350-2361 at Pin10 7dbaf74dd6, with the Halcyon edge clamp at 2346-2349):
// a null host or group runs nothing; a target outside the region with no
// region there is clamped back inside it; then
// `ParentGroup.MoveToTarget(target, tau)` (SceneObjectGroup.cs 3663-3696):
// a tau at or under zero silently fails and leaves an earlier target as it
// is, an attachment's call goes to the wearer's presence, and a free group
// under its grab lock remembers the request (`m_scriptMoveActive/Target/Tau`)
// and writes the root's actor only when it holds one — `pa.PIDTarget`,
// `pa.PIDTau`, `pa.PIDActive`, the JoltPrim fields (JoltPrim.Targets.cs
// 89-118) that JoltScene's `_targeted` set steps before every backend step
// (JoltScene.cs 2740-2775) through the laws Ferroan ported in Q128
// (`crates/ferroan-physics/src/target_body.rs`, proved against the pin's
// recordings in `fixtures/jolt-record/targets.txt` on the placed-body host).
//
// The handler in `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs`
// runs the group's rules — the tau gate, the attachment branch, the
// actor-presence guard — stores the pin's group state on the stored scene's
// root and forwards the request to the physics worker's `set_scene_prim_move`,
// which commands the controller this row hosts on the region scene's own
// bodies: the host registers the prim in the step hub, and the Update-rate
// walk runs the pin's `StepTargets` decision while the collision slices run
// the spring, as `_targeted` does. The forwarding record and the stored group
// state are what the replay compares; the refusal the worker answers is logged
// as the float-on-water and inertia hand-offs log theirs.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// scene_float and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46604 name=MOVE_TO_TARGET args=vf result=void lsl=MoveToTarget cfn=ll_move_to_target tables=ll scene=write

int ll_move_to_target(lua_State *L) {
    FerroanSceneArgs args{};
    scene_vector(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_MOVE_TO_TARGET, args);
}