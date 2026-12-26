// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetHealth (Q532, P4.G18.3): a key, a float, no answer — an avatar's health
// set absolutely, which the pin turns into a damage when the value is a fall.
// The pin's body is `osSetHealth(string avatar, float health)`
// (`LSLSystemAPI.cs` 13306-13319 at Pin10 7dbaf74dd6): `OsslCheck(TlHigh,
// "osSetHealth")`, then a null world, a null host or an id the `UUID.TryParse`
// refuses all return, then an avatar the region does not hold or holds as a
// child agent, then `health = Math.Clamp(health, 1f, 100f)`, and then the
// split — a value below the presence's current health goes through
// `presence.ApplyDamage(m_host.UUID, m_host.OwnerID, m_host.LocalId,
// presence.Health - health, DamageEntry.TYPE_GENERIC, true)` inside a try
// whose catch logs, and a value at or above it goes through
// `presence.setHealthWithUpdate(health)`.
//
// Three differences from Q474's `llSetHealth` (`LSLSystemAPI.cs` 20157-20171,
// ported in `crates/ferroan-scene/src/frame/scene_damage_health.rs`) are the
// reason this is its own handler: the clamp is **1..100** and not 0..100, so
// setting 0 is not a death here but a rise to 1; there is **no damage flag**
// test of either kind, so a region with `AllowDamage` off still takes the
// write; and the rise half is `setHealthWithUpdate`, which tells the client and
// fires no door, where `llSetHealth` raises a negative-amount batch through it
// whatever the direction.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=53203 name=OS_SET_HEALTH args=kf result=void lsl=osSetHealth cfn=os_set_health tables=ossl scene=write

int os_set_health(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_OS_SET_HEALTH, args);
}