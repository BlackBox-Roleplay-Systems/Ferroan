// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAnimation (Q476, P4.G9.2): one key, a text answer — the movement
// state name the avatar's animator reports. The pin's body is
// `llGetAnimation(string id)` (LSLSystemAPI.cs 4653-4666 at Pin10
// 7dbaf74dd6): an id that does not parse is "", an avatar the region does
// not hold or holds as a child is "", and the answer is the presence's
// `CurrentMovementAnimation`, judged with the OpenMetaverse UUID.TryParse
// (the body's `using OpenMetaverse` at line 56). Both engines declare the
// parameter `key` (builtins.txt 95; Defaults.cs 1161-1167), and a string
// argument crosses the desugared `(key)` cast: a text the engine's strict
// parse accepts — the canonical spelling, whose dashes sit at 8, 13, 18
// and 23 — compresses and crosses as the key it names, and any other text
// crosses raw (ll-uuid-dash-check.patch keeps the strict parse from
// compressing a spelling with another character in a dash slot), where the
// frame handler parses it with the pin's UUID grammar, answering as the
// pin's body answers the same raw text. The frame thread answers this call
// (D39): the handler in crates/ferroan-scene/src/frame.rs runs that rule
// against the presence.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47602 name=GET_ANIMATION args=k result=text lsl=GetAnimation cfn=ll_get_animation tables=ll scene=read

int ll_get_animation(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_GET_ANIMATION, args);
}