// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llResetAnimationOverride (Q476, P4.G9.2): one text movement state, no
// answer. The pin's body is `LSLSystemAPI.cs` 4848-4871 at Pin10
// 7dbaf74dd6: the same item, granter and PERMISSION_OVERRIDE_ANIMATIONS
// gates as llGetAnimationOverride, with this call's own refusal shout; then
// the override is cleared — the state named by the argument, or every state
// at once for "ALL" (`MovementAnimationOverrides.SetOverride` with the zero
// id). An avatar the region does not hold or holds as a child is refused
// silently. The frame thread answers this call (D39): the handler in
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

// ferroan-binding id=47606 name=RESET_ANIMATION_OVERRIDE args=s result=void lsl=ResetAnimationOverride cfn=ll_reset_animation_override tables=ll scene=write

int ll_reset_animation_override(lua_State *L) {
    FerroanSceneArgs args{};
    size_t state_len = 0;
    args.text[0] = pure_string(L, 1, &state_len);
    args.text_len[0] = state_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_RESET_ANIMATION_OVERRIDE, args);
}