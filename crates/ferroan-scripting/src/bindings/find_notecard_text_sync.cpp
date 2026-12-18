// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llFindNotecardTextSync, both forms (Q376, P4.F3.12). The pin carries one
// name at two arities — `Defaults.cs` 3924-3930 for the four-argument search
// and 6916-6922 for the five-argument pattern search, the second's table key
// `llFindNotecardTextSync__5` — and the two bodies answer different things
// (`LSLSystemAPI.cs` 5860-5878 and 10397-10432 at Pin10 7dbaf74dd6).
//
// The integer form searches text: a gone host or an empty name answers -1 with
// no shout (5862), a name that names no notecard item shouts
// `Notecard '<name>' not found.` and answers -1 (5864-5865), a card with no
// data answers -1 silently (5867), and otherwise the search runs
// `String.IndexOf` from `Math.Max(0, line)` under `StringComparison.Ordinal`
// when `caseSensitive` is not 0 and `OrdinalIgnoreCase` otherwise (5870-5876),
// answering the number of the first line that holds it or -1. The lines it
// reads are the stored ones, trailing `'\r'`s included — the one reader of the
// seven that does not answer from `Card.Line`'s stripped text.
//
// The list form searches a pattern. Its card lookup is `NotecardAssetIn`
// (5777-5785), the name read as an asset key included, so a raw notecard UUID
// names a card here where the integer form's does not (10403). A missing card
// shouts `Notecard '<name>' could not be found.` and answers the one-element
// list holding `NotecardNak`, newline U+0015 newline (10333, 10404-10407); a
// pattern .NET refuses to compile shouts
// `llFindNotecardTextSync: invalid regular expression: ` plus the runtime's
// message and answers the empty list (10383-10388, 10409-10410); a card with
// embedded items yields no matches (10401-10403); `count` at or below zero
// means 64 and a larger count is capped at 64 (10420); and the answer is
// `[line, column, length, ...]` after skipping `start` matches, the column and
// the length in UTF-16 code units as `Match.Index` and `Match.Length` report
// (10369-10380). A pattern that times out shouts
// `llFindNotecardTextSync: regex timed out` and answers the empty list
// (10423-10426). The order is the body's: the card is resolved before the
// pattern is built, so a missing card with a bad pattern answers the NAK.
//
// Neither form pauses, and both run `ShoutError` rather than
// `ScriptShoutError`, so no 15 ms follows a shout. The frame thread answers
// the call (D39); a card the region's notecard cache does not hold queues the
// fetch and parks the call's reply for it, the pin's service lane
// (`NeedsService` 157-170 and `Defer`, `SyscallShim.cs` 1125-1152).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_int, scene_list, the arena helpers, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the two markers below,
// so no shared file lists this binding.
//
// The `lsl=` key is the name the engine's compiler looks up, and the
// default table's prefix is cut before it looks: `tables=ll` entries carry
// the stripped name (Q375's is `lsl=GetNotecardLine`), while `tables=ossl`
// entries carry the whole one. Spelling it whole here compiles, registers
// and then refuses every script that calls it.

// ferroan-binding id=37601 name=FIND_NOTECARD_TEXT_SYNC args=ssii result=int lsl=FindNotecardTextSync cfn=ll_find_notecard_text_sync tables=ll scene=read
// ferroan-binding id=37602 name=FIND_NOTECARD_TEXT_SYNC_LIST args=ssiil result=list lsl=FindNotecardTextSync cfn=ll_find_notecard_text_sync tables=ll scene=read

int ll_find_notecard_text_sync(lua_State *L) {
    // The two arities of `Defaults.cs` 3924-3930 and 6916-6922 and nothing
    // else: the pin's own table carries no third form, and a call the compiler
    // resolved to neither is a call the engine never imports.
    int count = lua_gettop(L);
    if (count != 4 && count != 5) {
        luaL_error(L, "llFindNotecardTextSync takes four or five arguments");
        return 0;
    }
    FerroanSceneArgs args{};
    // `Shim_llFindNotecardTextSync`'s pops (6462-6468) and
    // `Shim_llFindNotecardTextSyncList`'s (7471-7479): the name and the text
    // or the pattern, then the two integers. The list form's fifth argument is
    // the `options` list its body never reads (10397-10432), and it rides the
    // call so the list id's count check passes, as `osAgentSaveAppearance`'s
    // third argument does for the same reason.
    scene_text(L, 1, args, 0);
    scene_text(L, 2, args, 1);
    scene_int(L, 3, args, 0);
    scene_int(L, 4, args, 1);
    if (count == 5) {
        // `ConvToLSLList(p4)`: the list crosses through the scene arena's
        // charged walk, the same block every other list argument rides (Q432c).
        scene_arena_drain();
        SceneArena *arena = scene_arena_new();
        scene_list(L, 5, args, 0, *arena);
        int result = scene_invoke(L, FERROAN_SCENE_FIND_NOTECARD_TEXT_SYNC_LIST, args);
        scene_arena_free(arena);
        return result;
    }
    return scene_invoke(L, FERROAN_SCENE_FIND_NOTECARD_TEXT_SYNC, args);
}