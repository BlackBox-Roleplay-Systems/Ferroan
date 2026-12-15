// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetSpeed (Q533, P4.G18.4): a key and a float, no answer. The pin's body
// is `osSetSpeed(string ID, float SpeedModifier)` (LSLSystemAPI.cs
// 12663-12669 at Pin10 7dbaf74dd6): the `OsslCheck(TlModerate, "osSetSpeed")`
// threat gate (OsslGate.cs 121-128, the frame handler runs it and a denial
// stops the script with the pin's text), then an id `UUID.TryParse` refuses
// returns with nothing run, then the presence `World.GetScenePresence(avid)`
// finds — none is also nothing — takes `avatar.SpeedModifier = SpeedModifier`
// (`ScenePresence.cs` 1149-1153, a plain field with no guard and no cap:
// osSetOwnerSpeed's 4 cap is the sibling call's, and this one stores any
// value the script hands it, negative and large alike). The compiler table
// declares the parameter `key` (ossl-builtins.txt 179, from the pin's
// Defaults.cs), so a canonical UUID text crosses compressed and any other
// text crosses raw, and the scene key reader answers both as the text the
// frame's `UUID.TryParse` port reads — the same crossing `llGetAnimation`
// rides. The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules against the presence's
// `Motion::speed_modifier`, the field Q574 left without a writer and this row
// writes; the scaled walk and run intent is `AddNewMovement`'s product
// (ScenePresence.cs 4022), which the frame's motion port already scales.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_float and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// `ossl` table's arm runs the master-switch test the marker's table names
// (the pin's `OsslCheck` gate at the top of the body) before the block is
// decoded, as the generated dispatch does for every `ossl` scene marker; the
// Moderate threat test rides with the handler, which carries the calling
// part's owner as the pin's `Test` reads `m_host.OwnerID`.

// ferroan-binding id=53300 name=SET_SPEED args=kf result=void lsl=osSetSpeed cfn=os_set_speed tables=ossl scene=write

int os_set_speed(lua_State *L) {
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
    return scene_invoke(L, FERROAN_SCENE_SET_SPEED, args);
}