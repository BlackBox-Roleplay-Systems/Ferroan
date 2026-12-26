// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osCauseDamage (Q532, P4.G18.3): a key, a float, no answer — damage to an
// avatar through the region's one door. The pin's body is
// `osCauseDamage(string avatar, float damage)` (`LSLSystemAPI.cs`
// 13277-13290 at Pin10 7dbaf74dd6): `OsslCheck(TlHigh, "osCauseDamage")`,
// then a null world, a null host or an id the `UUID.TryParse` refuses all
// return, then an avatar the region does not hold or holds as a child agent,
// then the two damage flags — `World.GetLandData(m_host.GetWorldPosition())`'s
// `ParcelFlags.AllowDamage` **or** `World.RegionInfo.RegionSettings.AllowDamage`,
// either one admitting the call — and finally
// `presence.ApplyDamage(m_host.UUID, m_host.OwnerID, m_host.LocalId, damage,
// DamageEntry.TYPE_GENERIC, true)` inside a try whose catch logs.
//
// The engine declares the parameter `key` (`ossl-builtins.txt` 295
// `void osCauseDamage( key avatar, float damage )`), so the key rides the
// scene key reader into this trampoline's own buffer and the handler parses
// it with the pin's UUID grammar, the shape `osSetSpeed`'s key argument
// (Q533, `os_set_speed.cpp`) and `llGetHealth`'s (Q474, `get_health.cpp`)
// both carry. The damage crosses unclamped: the pin hands `ApplyDamage` the
// script's own float and the clamp is the door's, on the health and not on
// the amount, so a negative amount heals and a NaN leaves the health NaN.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=53201 name=OS_CAUSE_DAMAGE args=kf result=void lsl=osCauseDamage cfn=os_cause_damage tables=ossl scene=write

int os_cause_damage(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_OS_CAUSE_DAMAGE, args);
}