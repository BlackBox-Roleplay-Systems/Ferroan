// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botGetName (Q549, P4.G26.1): the bot's key in, its display name out. The
// pin declares `string botGetName(string botID)` (`ISystemAPI.cs` 848 at
// Pin10 7dbaf74dd6) and the compiler table declares `string botGetName(key)`
// (`Defaults.cs` 3171-3177, TableIndex 449) — the table's parameter is the
// one a script passes, a key. The body (`LSLSystemAPI.cs` 18625-18634) parses
// the id with `ParseBotID` (18535-18539) and answers `string.Empty` for the
// zero id, then `IBotManager.GetBotName(id)` — `BotManager.cs` 582-588:
// `GetBot` (267-274, no permission gate) then `GetBotSP` (317-321), the
// bot's own `ScenePresence`, whose `Name` is the NPC's
// `FirstName + " " + LastName` (`NPCAvatar.cs` 597-599) — or `string.Empty`
// for a record whose presence is gone.
//
// The key crosses through the scene key reader into this trampoline's own
// buffer, alive through the call: a key object answers its text — the compact
// bytes formatted as the engine's key-to-string cast writes them, a string or
// LSL-mode key as they are — and the reader bounds the text before the block
// copies it (`script.scene-key-bytes`).
//
// The frame thread answers this read (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body
// over the session record and the seated presence (Q631, Q628). The marker is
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

// ferroan-binding id=54905 name=BOT_GET_NAME args=k result=text lsl=botGetName cfn=bot_get_name tables=bot scene=read

int bot_get_name(lua_State *L) {
    FerroanSceneArgs args{};
    size_t bot_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call (the shape os_npc_get_pos.cpp carries).
    char bot_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &bot_len, bot_text, sizeof(bot_text));
    args.text_len[0] = bot_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_BOT_GET_NAME, args);
}