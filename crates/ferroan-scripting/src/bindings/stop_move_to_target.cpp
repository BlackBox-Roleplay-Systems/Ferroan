// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStopMoveToTarget (Q466a, P4.G8.3a): no arguments, no answer. The pin's
// body is `llStopMoveToTarget()` (LSLSystemAPI.cs 2363-2367 at Pin10
// 7dbaf74dd6): a null host or group runs nothing, else
// `ParentGroup.StopMoveToTarget()` (SceneObjectGroup.cs 3698-3720): an
// attachment's call resets the wearer's move target, and a free group under
// its grab lock clears `m_scriptMoveActive` — before the grabbed check and the
// actor write, so the clear runs whatever the root holds — and writes the
// root's actor's `PIDActive = false` when it holds one (a held drag keeps its
// target until the drag ends). The pin then schedules the root's terse update
// — "send a stop information" (SceneObjectPart.cs 3442-3460: the pseudo-CRC
// bump, the group's changed flag, and the update check when a client is open),
// on the non-attachment path only. The handler in
// `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs` runs those
// rules, stores the clear on the stored scene's root, schedules the same terse
// update through the stored scene's own change path, and forwards the cancel
// to the physics worker's `set_scene_prim_move`, which cancels the request the
// region scene's controller host holds for the root.

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46605 name=STOP_MOVE_TO_TARGET args= result=void lsl=StopMoveToTarget cfn=ll_stop_move_to_target tables=ll scene=write

int ll_stop_move_to_target(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_STOP_MOVE_TO_TARGET, args);
}