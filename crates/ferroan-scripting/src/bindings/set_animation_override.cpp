// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetAnimationOverride (Q476, P4.G9.2): a text movement state and a text
// animation, no answer. The pin's body is `LSLSystemAPI.cs` 4807-4847 at
// Pin10 7dbaf74dd6: the same item, granter and PERMISSION_OVERRIDE_ANIMATIONS
// gates as llGetAnimationOverride, with the pin's refusal shout; then the
// animation resolves as a parseable UUID first (any UUID, not only a
// built-in's), a built-in name second (upper-cased, then the table's UUID
// arm), the prim's inventory third, and nothing at all is refused with the
// pin's "not found" shout. The stored override is the granter presence's;
// an avatar the region does not hold or holds as a child is refused
// silently. The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs that rule against the stored part
// and the presence, and the overrides it writes are Ferroan's bounded copy
// of `MovementAnimationOverrides` (docs/LIMITS.md,
// `region.animation-overrides`).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47605 name=SET_ANIMATION_OVERRIDE args=ss result=void lsl=SetAnimationOverride cfn=ll_set_animation_override tables=ll scene=write

int ll_set_animation_override(lua_State *L) {
    FerroanSceneArgs args{};
    size_t state_len = 0;
    args.text[0] = pure_string(L, 1, &state_len);
    args.text_len[0] = state_len;
    size_t anim_len = 0;
    args.text[1] = pure_string(L, 2, &anim_len);
    args.text_len[1] = anim_len;
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_SET_ANIMATION_OVERRIDE, args);
}