// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAnimationOverride (Q476, P4.G9.2): one text movement state, a text
// answer — the animation the state is overridden to, by its built-in name
// or its UUID text. The pin's body is `LSLSystemAPI.cs` 4783-4806 at Pin10
// 7dbaf74dd6: a null script item or a zero granter answers "" silently; a
// granter without PERMISSION_OVERRIDE_ANIMATIONS (and without the
// experience permission, which Ferroan has no wiring for — docs/found/
// Q476.md records the leg) is refused with the pin's shout on
// DEBUG_CHANNEL and ""; an avatar the region does not hold or holds as a
// child answers ""; an unset state answers "", and an override the built-in
// table knows answers by its table name, anything else by its UUID text.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs that rule against the stored part
// and the presence.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47604 name=GET_ANIMATION_OVERRIDE args=s result=text lsl=GetAnimationOverride cfn=ll_get_animation_override tables=ll scene=read

int ll_get_animation_override(lua_State *L) {
    FerroanSceneArgs args{};
    size_t state_len = 0;
    args.text[0] = pure_string(L, 1, &state_len);
    args.text_len[0] = state_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_ANIMATION_OVERRIDE, args);
}