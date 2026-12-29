// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStopHover (Q466a, P4.G8.3a): no arguments, no answer. The pin's body is
// `llStopHover()` (LSLSystemAPI.cs 2415-2419 at Pin10 7dbaf74dd6): a null host
// or a part without an actor runs nothing, else `m_host.StopHover()` — the
// part's (SceneObjectPart.cs 2778-2781) forwards to the group's
// `SetHoverHeight(0f, PIDHoverType.Ground, 0f)`, whose zero height clears the
// actor's `PIDHoverActive` and the group's `m_scriptHoverActive`
// (SceneObjectGroup.cs 3886-3908), an attachment's routing on to the wearer's
// presence (the same branch `llSetHoverHeight` takes). The remembered height,
// type, tau and repel stay as they were — the pin's D7 reading, which
// Ferroan's store mirrors. The handler in
// `crates/ferroan-scene/src/frame/scene_move_hover_buoyancy.rs` runs those
// rules and forwards the zero-height cancel to the physics worker's
// `set_scene_prim_hover`, which cancels the request the region scene's
// controller host holds for the root.

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding, and a scene binding's row edits no shared
// Rust file at all: the answer is the frame's handler.

// ferroan-binding id=46608 name=STOP_HOVER args= result=void lsl=StopHover cfn=ll_stop_hover tables=ll scene=write

int ll_stop_hover(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_STOP_HOVER, args);
}