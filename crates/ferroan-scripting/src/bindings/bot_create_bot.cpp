// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botCreateBot (Q549, P4.G26.1): three strings, a vector and an integer in,
// the created bot's key out after the call's two-second return. The pin
// declares `void botCreateBot(string FirstName, string LastName, string
// outfitName, Vector3 startPos, int options)` (`ISystemAPI.cs` 827 at Pin10
// 7dbaf74dd6, the trailing "//Returns string via async return" comment) and
// the compiler table declares `key botCreateBot(string, string, string,
// vector, integer)` (`Defaults.cs` 3024-3030, TableIndex 428) — the table's
// return type is the one a script sees, and it is the deferred one: the body
// (`LSLSystemAPI.cs` 18558-18582) answers through `m_itemID` and
// `m_host.OwnerID` into `IBotManager.CreateBot` and posts the value with
// `SysReturn(m_itemID, retVal, 2000)`, so the script parks, wakes two seconds
// later and reads the bot's key — or the all-zeros key with the refusal's
// shout when the manager gave one (`ShoutError(reason)`, 658-663).
//
// The `options` integer crosses to the frame's count check and the handler
// reads nothing of it, exactly as the pin's body never reads it: the six-door
// `CreateBot` takes no options (423-431), and the argument is the row's arity
// and nothing more — the shape `os_owner_save_appearance.cpp`'s `includeHuds`
// rides. The three strings cross through the text reader's chunk cap and the
// vector through the scene reader's slot guard; the key is bounded by the
// reader's own cap before the block copies it (`script.scene-key-bytes` does
// not apply here — the answer crosses the key push, and the frame bounds what
// it answers).
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body —
// the create door, the reason's shout and the two-second return — and the
// create itself is the frame's `BotManager.CreateBot` port (Q631). The marker
// is on the `bot` table under the full name the patched compiler imports
// (Q548, D167); none of the pin's 58 `bot*` bodies calls `OsslCheck`
// (LSLSystemAPI.cs 18558-22470), so the marker carries no gate key and the
// generated arm runs no master-switch test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_vector, scene_int, scene_invoke and the FERROAN_SCENE_* enum sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.

// ferroan-binding id=54900 name=BOT_CREATE_BOT args=sssvi result=key lsl=botCreateBot cfn=bot_create_bot tables=bot scene=write

int bot_create_bot(lua_State *L) {
    FerroanSceneArgs args{};
    // The pin's body reads all three strings and hands them to the create
    // door (18569): the first name, the last name and the outfit name. Each
    // crosses through the text reader's chunk cap before the block copies it.
    scene_text(L, 1, args, 0);
    scene_text(L, 2, args, 1);
    scene_text(L, 3, args, 2);
    // `ConvToVector(p3)`: the start position the door seats the bot at.
    scene_vector(L, 4, args, 0);
    // `ConvToInt(p4)`: the `options` the body accepts and never reads
    // (18558-18582). It rides the call so the marker's count check passes.
    scene_int(L, 5, args, 0);
    return scene_invoke(L, FERROAN_SCENE_BOT_CREATE_BOT, args);
}