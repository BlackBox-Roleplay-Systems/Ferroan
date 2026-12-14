// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStopAnimation (Q476, P4.G9.2): one text animation name, no answer. The
// pin's body is `StopAnimation(m_host, anim)` (LSLSystemAPI.cs 4738 and
// 4768-4782 at Pin10 7dbaf74dd6): the same permission gates as
// llStartAnimation, and the stop form keeps accepting a key — a parseable
// UUID is the animation as given, before any name lookup — with no shout
// when nothing is found. The frame thread answers this call (D39): the
// handler in crates/ferroan-scene/src/frame.rs runs that rule against the
// stored part and the presence.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47601 name=STOP_ANIMATION args=s result=void lsl=StopAnimation cfn=ll_stop_animation tables=ll scene=write

int ll_stop_animation(lua_State *L) {
    FerroanSceneArgs args{};
    size_t anim_len = 0;
    args.text[0] = pure_string(L, 1, &anim_len);
    args.text_len[0] = anim_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_STOP_ANIMATION, args);
}