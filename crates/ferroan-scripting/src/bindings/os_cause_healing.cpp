// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osCauseHealing (Q532, P4.G18.3): a key, a float, no answer — health added
// to an avatar outside the damage door. The pin's body is
// `osCauseHealing(string avatar, float healing)` (`LSLSystemAPI.cs`
// 13293-13300 at Pin10 7dbaf74dd6): `OsslCheck(TlHigh, "osCauseHealing")`,
// then an id the `UUID.TryParse` refuses returns, then `World?.GetScenePresence
// (avatarId)` answers null and returns, and the last line is
// `presence.setHealthWithUpdate(Math.Min(100f, presence.Health + healing))`.
//
// Four things this body does **not** do, and which its neighbours do, are the
// reason it is a separate handler and not a second entry on `osSetHealth` or
// on Q474's `llSetHealth`: no `IsChildAgent` test, no damage flag of either
// kind, no `ApplyDamage` — so no `on_damage`, no `final_damage`, no death and
// no `TriggerAvatarKill` — and **no floor**. The pin clamps only the top, with
// `Math.Min(100f, …)`, so a negative healing drives the health below zero and
// nothing notices: `ScenePresence.Health` is a plain field
// (`ScenePresence.cs` 1029-1033) and `setHealthWithUpdate` (5799-5803) writes
// it and tells the client. The handler ports that as written and
// `docs/found/Q532.md` records what the pin leaves open there.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=53202 name=OS_CAUSE_HEALING args=kf result=void lsl=osCauseHealing cfn=os_cause_healing tables=ossl scene=write

int os_cause_healing(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_OS_CAUSE_HEALING, args);
}