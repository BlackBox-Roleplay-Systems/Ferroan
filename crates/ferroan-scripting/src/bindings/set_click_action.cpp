// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetClickAction (Q506, the G12.9 row's click action write): one integer
// argument, no answer. The pin's body is `PrimSetClickAction(m_host, action)`
// (LSLSystemAPI.cs 4161-4165 at Pin10 7dbaf74dd6): CLICK_ACTION_PAY reverts to
// CLICK_ACTION_NONE when neither the part nor its root has a money event in
// the scripts it holds (4176-4187), the action stores as a byte, the group is
// marked changed and the part schedules the full update the click action rides.
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules through the stored
// scene's own state. The pin's money-event check reads the part's aggregated
// script event mask, which Ferroan's script layer does not keep yet; the
// handler's answer to that gap is recorded in docs/found/Q506.md.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_arenas_drain and scene_invoke sit above. build.rs scans this directory
// and generates the enum, the registration and the Rust dispatch from the
// marker below, so no shared file lists this binding, and a scene binding's
// row edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50604 name=SET_CLICK_ACTION args=i result=void lsl=SetClickAction cfn=ll_set_click_action tables=ll scene=write

int ll_set_click_action(lua_State *L) {
    FerroanSceneArgs args{};
    // The registry's per-call clear (D181's closing guard).
    scene_arenas_drain();
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_CLICK_ACTION, args);
}