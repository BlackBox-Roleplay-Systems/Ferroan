// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTakeControls (Q475, P4.G9.1): three integers and no answer. The pin's
// body is `LSLSystemAPI.cs` 3420-3443 at Pin10 7dbaf74dd6: the script's own
// inventory item's PermsMask gates the call — the empty mask refuses with the
// pin's shout on DEBUG_CHANNEL — and with the take-controls bit set the call
// proceeds into the region's registration, `ScenePresence.
// RegisterControlEventsToScript` (`ScenePresence.cs` 6455-6512), behind the
// granter's presence and child-agent check (3433-3434), and leaves the
// Control record the pin notes in the script's state (3439-3440). The frame
// thread answers this call (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame.rs runs the grant check, the shout and the
// registration against the stored part, the presence and the script thread,
// and the Control record's Ferroan home is `Scene::control_records`, the
// per-item three words Q799's review round gave it beside the registration the
// frame holds per presence, the registration alone not standing as the record
// because `ControlState::register` collapses out-of-domain pairs to one
// ambiguous `(0, 0)` and drops the `pass_on == 1 && accept == 0` row. The
// engine-side note as a whole (MiscAttributes, the save's reader) is the
// permission-lifecycle wiring a later row carries, as docs/found/Q476.md
// carries the animation rows' gaps. The session's own
// trampoline for the same pin body is `ll_take_controls_perm` in this file's
// executor.cpp (P4.12's recording session), which carries the suffix so the
// production binding takes the unsuffixed name.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler. The id carries Q475's block, 47500.

// ferroan-binding id=47500 name=TAKE_CONTROLS args=iii result=void lsl=TakeControls cfn=ll_take_controls tables=ll scene=write

int ll_take_controls(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.ints[2] = pure_int(L, 3);
    args.int_count = 3;
    return scene_invoke(L, FERROAN_SCENE_TAKE_CONTROLS, args);
}