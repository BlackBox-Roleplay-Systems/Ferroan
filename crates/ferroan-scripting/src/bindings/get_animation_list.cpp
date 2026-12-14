// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAnimationList (Q476, P4.G9.2): one key, a list answer — every
// animation the avatar's animator holds, the default first. The pin's body
// is `llGetAnimationList(string id)` (LSLSystemAPI.cs 4668-4686 at Pin10
// 7dbaf74dd6): an id that does not parse or an avatar the region does not
// hold or holds as a child answers the empty list, and each animation
// crosses as its UUID text — the pin's list holds strings, and the
// recording's entry-type lines tell a text answer from a key one. Both
// engines declare the parameter `key` (builtins.txt 96; Defaults.cs
// 1868-1874), and a string argument crosses the desugared `(key)` cast: a
// text the engine's strict parse accepts — the canonical spelling —
// compresses and crosses as the key it names, and any other text crosses
// raw (ll-uuid-dash-check.patch), where the frame handler parses it with
// the pin's UUID grammar, answering as the pin's body answers the same raw
// text. The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs that rule against the presence.
// This is the second scene binding to answer a list, after Q505's
// `llGetLinkGLTFOverrides`: the codec's list marshalling (D181) crosses it
// through `scene_invoke`'s result encoder as the other row's does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47603 name=GET_ANIMATION_LIST args=k result=list lsl=GetAnimationList cfn=ll_get_animation_list tables=ll scene=read

int ll_get_animation_list(lua_State *L) {
    FerroanSceneArgs args{};
    size_t avatar_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are.
    char avatar_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &avatar_len, avatar_text, sizeof(avatar_text));
    args.text_len[0] = avatar_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_ANIMATION_LIST, args);
}