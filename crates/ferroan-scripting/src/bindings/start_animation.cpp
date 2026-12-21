// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llStartAnimation (Q476, P4.G9.2): one text animation name, no answer.
// The pin's body is `StartAnimation(m_host, anim)` (LSLSystemAPI.cs 4736
// and 4752-4766 at Pin10 7dbaf74dd6): the script's own inventory item's
// PermsGranter and PermsMask gate the call, the granter's presence answers
// it, and the name resolves against the prim's inventory first and the
// built-in table second — never a key — with the pin's shout on
// DEBUG_CHANNEL when nothing is found. The frame thread answers this call
// (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame.rs runs that rule against the stored part
// and the presence; the pin's shout and its granter-absent permission
// clearing have no counterpart in the bridge, and docs/found/Q476.md
// records each.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47600 name=START_ANIMATION args=s result=void lsl=StartAnimation cfn=ll_start_animation tables=ll scene=write

int ll_start_animation(lua_State *L) {
    FerroanSceneArgs args{};
    size_t anim_len = 0;
    args.text[0] = pure_string(L, 1, &anim_len);
    args.text_len[0] = anim_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_START_ANIMATION, args);
}