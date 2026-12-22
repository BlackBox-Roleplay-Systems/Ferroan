// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botRemoveBot (Q549, P4.G26.1): the bot's key in, nothing out, after the
// call's one-second return. The pin declares `void botRemoveBot(string
// botID)` (`ISystemAPI.cs` 832 at Pin10 7dbaf74dd6) and the compiler table
// declares `void botRemoveBot(key)` (`Defaults.cs` 3059-3065, TableIndex 433)
// — the table's parameter type is the one a script passes, a key. The body
// (`LSLSystemAPI.cs` 18584-18601) parses the key with `ParseBotID`
// (18535-18539: `UUID.TryParse` and not the zero id, or the zero id), hands
// `IBotManager.RemoveBot(id, m_host.OwnerID)` the calling prim's owner as its
// caller — the session's permission gate reads it (276-282 over
// `NPCModule.cs` 451-467 and 482-486) — and posts the return with
// `SysReturn(m_itemID, null, 1000)` in the `finally`, so the script parks one
// second and wakes with no value on every path, the zero id's included (the
// early return still runs the `finally`).
//
// The key crosses through the scene key reader into this trampoline's own
// buffer, alive through the call: a key object answers its text — the compact
// bytes formatted as the engine's key-to-string cast writes them, a string or
// LSL-mode key as they are — and the reader bounds the text before the block
// copies it (`script.scene-key-bytes`).
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body and
// the remove is the frame's `BotManager.RemoveBot` port (Q631). The marker is
// on the `bot` table under the full name the patched compiler imports (Q548,
// D167); none of the pin's 58 `bot*` bodies calls `OsslCheck`
// (LSLSystemAPI.cs 18558-22470), so the marker carries no gate key and the
// generated arm runs no master-switch test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54901 name=BOT_REMOVE_BOT args=k result=void lsl=botRemoveBot cfn=bot_remove_bot tables=bot scene=write

int bot_remove_bot(lua_State *L) {
    FerroanSceneArgs args{};
    size_t bot_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call (the shape os_npc_get_pos.cpp carries).
    char bot_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &bot_len, bot_text, sizeof(bot_text));
    args.text_len[0] = bot_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_BOT_REMOVE_BOT, args);
}