// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetHealRate (Q532, P4.G18.3): a key, a float, no answer — an avatar's heal
// rate. The pin's body is `osSetHealRate(string avatar, float healrate)`
// (`LSLSystemAPI.cs` 13322-13328 at Pin10 7dbaf74dd6): `OsslCheck(TlHigh,
// "osSetHealRate")`, then an id the `UUID.TryParse` refuses returns, then
// `World?.GetScenePresence(avatarId)` and, for a presence the region holds,
// `presence.HealRate = healrate`.
//
// The bounds are the setter's and not the body's. `ScenePresence.HealRate`
// (`ScenePresence.cs` 1035-1052) is `> 100f -> 100f`, `<= 0f -> 0f`, else the
// value, and then it forms `m_healRatePerFrame = m_healRate * Scene.FrameTime`
// or `0.05f` where the scene is null. So a rate above 100 stores 100, zero and
// every negative store 0, and a NaN — for which both comparisons are false —
// stores NaN and multiplies into a NaN per-frame rate; [`crate::health`]'s
// `AvatarHealth::set_heal_rate` is that setter and Q572 records the NaN as the
// field's own behaviour. No child test and no damage flag: the pin's body
// reads neither.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=53204 name=OS_SET_HEAL_RATE args=kf result=void lsl=osSetHealRate cfn=os_set_heal_rate tables=ossl scene=write

int os_set_heal_rate(lua_State *L) {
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
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_OS_SET_HEAL_RATE, args);
}