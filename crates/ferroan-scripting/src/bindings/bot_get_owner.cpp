// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botGetOwner (Q549, P4.G26.1): the bot's id in, the owner's key out. The pin
// declares `string botGetOwner(string botID)` (`ISystemAPI.cs` 843 at Pin10
// 7dbaf74dd6) and the compiler table declares `key botGetOwner(string)`
// (`Defaults.cs` 3136-3142, TableIndex 444) — the table's parameter is a
// string and the table's return is the one a script sees, a key. The body
// (`LSLSystemAPI.cs` 18603-18612) parses the id with `ParseBotID`
// (18535-18539) and answers `string.Empty` for the zero id, then
// `IBotManager.GetBotOwner(id).ToString()` — the session record's owner, or
// the all-zeros id's text for an id the session does not hold
// (`BotManager.cs` 590-594, `GetBot` 267-274: no permission gate on this
// read). The engine delivers the body's string as the declared key, so the
// script reads the owner's key text — or the empty key for the unparseable
// id, which is a different answer from the all-zeros key text the unknown id
// carries; the recording keeps the two apart.
//
// The string crosses through the text reader's chunk cap before the block
// copies it. The frame thread answers this read (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body
// over the session record (Q631). The marker is on the `bot` table under the
// full name the patched compiler imports (Q548, D167); none of the pin's 58
// `bot*` bodies calls `OsslCheck` (LSLSystemAPI.cs 18558-22470), so the
// marker carries no gate key and the generated arm runs no master-switch
// test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54902 name=BOT_GET_OWNER args=s result=key lsl=botGetOwner cfn=bot_get_owner tables=bot scene=read

int bot_get_owner(lua_State *L) {
    FerroanSceneArgs args{};
    // `ConvToString(p0)`: the bot's id as text, which the body parses.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_BOT_GET_OWNER, args);
}