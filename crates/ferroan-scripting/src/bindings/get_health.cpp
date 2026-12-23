// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetHealth (Q474, P4.G8.11): one key, a float answer — the avatar's health.
// The pin's body is `llGetHealth(string id)` (LSLSystemAPI.cs 20124-20132 at
// Pin10 7dbaf74dd6): an id that does not parse answers -1.0f, an avatar the
// region does not hold or holds as a child agent also answers -1.0f, and the
// answer is the presence's `Health` — the field Q572's door writes. The body
// checks no damage flag and no invulnerable state: the read is the presence's
// own value whatever the region's settings, which is why the recording's
// disabled-region section still reads health back. The pin declares the
// parameter `string` (`ISystemAPI.cs` 1017, `Defaults.cs` 4250-4256 TableIndex
// 603) while the pinned engine declares it `key` (`builtins.txt` 129), so a
// string argument crosses the desugared `(key)` cast: a text the engine's
// strict parse accepts — the canonical spelling, whose dashes sit at 8, 13, 18
// and 23 — compresses and crosses as the key it names, and any other text
// crosses raw (ll-uuid-dash-check.patch keeps the strict parse from
// compressing a spelling with another character in a dash slot), where the
// frame handler parses it with the pin's UUID grammar, answering -1.0 as the
// pin's body answers the same raw text. The frame thread answers this call
// (D39): the handler in crates/ferroan-scene/src/frame/scene_damage_health.rs
// runs that rule against the presence.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47401 name=GET_HEALTH args=k result=float lsl=GetHealth cfn=ll_get_health tables=ll scene=read

int ll_get_health(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_GET_HEALTH, args);
}