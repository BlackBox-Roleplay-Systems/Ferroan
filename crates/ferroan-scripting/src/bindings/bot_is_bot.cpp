// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botIsBot (Q549, P4.G26.1): the id in, one or zero out. The pin declares
// `int botIsBot(string userID)` (`ISystemAPI.cs` 844 at Pin10
// 7dbaf74dd6) and the compiler table declares `integer botIsBot(key)`
// (`Defaults.cs` 3143-3149, TableIndex 445) — the table's parameter is the
// one a script passes, a key. The body (`LSLSystemAPI.cs` 18614-18623) parses
// the id with `ParseBotID` (18535-18539) and answers 0 for the zero id, then
// `IBotManager.IsBot(id) ? 1 : 0` — whether the session holds a record under
// the id (`BotManager.cs` 576-580, `m_bots.ContainsKey`: no permission gate
// and no NPC-membership test on this read; a bot the NPC door deleted keeps
// its record and still answers 1, Q631's session fixture records it).
//
// The key crosses through the scene key reader into this trampoline's own
// buffer, alive through the call: a key object answers its text — the compact
// bytes formatted as the engine's key-to-string cast writes them, a string or
// LSL-mode key as they are — and the reader bounds the text before the block
// copies it (`script.scene-key-bytes`).
//
// The frame thread answers this read (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body
// over the session record (Q631). The marker is on the `bot` table under the
// full name the patched compiler imports (Q548, D167); none of the pin's 58
// `bot*` bodies calls `OsslCheck` (LSLSystemAPI.cs 18558-22470), so the
// marker carries no gate key and the generated arm runs no master-switch
// test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54903 name=BOT_IS_BOT args=k result=int lsl=botIsBot cfn=bot_is_bot tables=bot scene=read

int bot_is_bot(lua_State *L) {
    FerroanSceneArgs args{};
    size_t user_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call (the shape os_npc_get_pos.cpp carries).
    char user_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &user_len, user_text, sizeof(user_text));
    args.text_len[0] = user_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_BOT_IS_BOT, args);
}