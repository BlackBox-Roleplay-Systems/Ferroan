// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botGetAllBotsInRegion (Q549, P4.G26.1): no arguments, the region's bots out.
// The pin declares `LSLList botGetAllBotsInRegion()` (`ISystemAPI.cs` 853 at
// Pin10 7dbaf74dd6) and the compiler table declares `list
// botGetAllBotsInRegion()` (`Defaults.cs` 3206-3212, TableIndex 454). The body
// (`LSLSystemAPI.cs` 18639-18646) asks `IBotManager.GetAllBots()` —
// `BotManager.cs` 601-605, `m_bots.Keys.ToList()` under the session's lock:
// every record the region holds, no permission filter — and wraps each id in
// its `ToString()`, so the list the script reads holds the ids as strings.
// The no-manager answer is the empty list.
//
// The order the pin's dictionary answers is its own: a .NET `Dictionary`
// enumerates in insertion order while nothing is removed, and Ferroan's
// session is a hash map, so the handler answers the ids sorted — the
// deterministic order Q631's outfit listing chose for the same undefined pin
// order, and the recording's seeds are drawn so the pin's insertion order and
// the sorted order coincide. docs/found/Q549.md records the choice.
//
// The frame thread answers this read (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the pin's body
// over the session record (Q631), and the answer's list rides the scene
// codec's charging (`script.scene-list-bytes`, `script.scene-list-depth`).
// The marker is on the `bot` table under the full name the patched compiler
// imports (Q548, D167); none of the pin's 58 `bot*` bodies calls `OsslCheck`
// (LSLSystemAPI.cs 18558-22470), so the marker carries no gate key and the
// generated arm runs no master-switch test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=54907 name=BOT_GET_ALL_BOTS_IN_REGION args= result=list lsl=botGetAllBotsInRegion cfn=bot_get_all_bots_in_region tables=bot scene=read

int bot_get_all_bots_in_region(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_BOT_GET_ALL_BOTS_IN_REGION, args);
}