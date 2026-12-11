// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetTouchText (Q506, the G12.9 row's touch label write): one text
// argument, no answer. The pin's body (LSLSystemAPI.cs 4140-4159 at Pin10
// 7dbaf74dd6) returns on the null host, stores the text on the part — the
// part's setter cuts it to 36 bytes of UTF-8, a character that would be split
// dropped whole (`SceneObjectPart.cs` `TouchName` 1196-1201) — marks the group
// changed, schedules the full update the object update carries and pushes the
// full ObjectProperties the viewer's context menu reads. The frame thread
// answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules through the stored
// scene's own state.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_arenas_drain and scene_invoke sit above. build.rs scans this directory
// and generates the enum, the registration and the Rust dispatch from the
// marker below, so no shared file lists this binding, and a scene binding's
// row edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=50602 name=SET_TOUCH_TEXT args=s result=void lsl=SetTouchText cfn=ll_set_touch_text tables=ll scene=write

int ll_set_touch_text(lua_State *L) {
    FerroanSceneArgs args{};
    // The registry's per-call clear (D181's closing guard).
    scene_arenas_drain();
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_TOUCH_TEXT, args);
}