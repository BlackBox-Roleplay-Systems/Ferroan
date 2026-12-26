// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetHealRate (Q532, P4.G18.3): a key, a float answer — an avatar's heal
// rate. The pin's body is `osGetHealRate(string avatar)`
// (`LSLSystemAPI.cs` 14109-14114 at Pin10 7dbaf74dd6): `OsslCheck(TlNone,
// "osGetHealRate")`, then an id the `UUID.TryParse` refuses answers `0f`, and
// the last line is `World?.GetScenePresence(id)?.HealRate ?? 0f` — the
// presence's own field, which is the rate `osSetHealRate` wrote through the
// pin's setter and not the per-frame product the setter forms beside it.
//
// The unresolved answer is **0**, where its sibling `osGetHealth` answers -1
// and where Q474's `llGetHealth` answers -1: a heal rate of 0 is a legal
// stored value (`ScenePresence.cs` 1035-1052 stores 0 for every rate at or
// below it), so the pin's two readers cannot be told apart from a presence it
// holds and one it does not, and this handler ports that as written. The body
// tests no `IsZero()` and no `IsChildAgent`, unlike `osGetHealth` (11865-11871)
// and `llGetHealth` (20124-20132).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53205 name=OS_GET_HEAL_RATE args=k result=float lsl=osGetHealRate cfn=os_get_heal_rate tables=ossl scene=read

int os_get_heal_rate(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_OS_GET_HEAL_RATE, args);
}