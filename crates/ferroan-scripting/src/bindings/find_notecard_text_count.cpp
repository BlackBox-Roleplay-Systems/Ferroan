// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llFindNotecardTextCount (Q376, P4.F3.12): the number of matches of a
// pattern in a notecard, asked for asynchronously (`LSLSystemAPI.cs`
// 10435-10457 at Pin10 7dbaf74dd6). The call answers a dataserver query key
// and the count arrives as a `dataserver` event, so this is the one of the
// seven whose shim is not `Defer` (`SyscallShim.cs` 7480-7487 calls the body
// and pushes its answer directly) and the one that needs no service lane: the
// card the region's notecard cache holds answers the event inline, and a card
// it does not hold queues the fetch and posts the event when it lands, exactly
// as Q375's six readers do.
//
// The order is the body's and it is the reverse of the list find's: the
// pattern is built first (10439), so a bad pattern on a missing card shouts
// `llFindNotecardTextCount: invalid regular expression: ` plus the runtime's
// message and answers NULL_KEY without ever resolving the card, where the list
// find answers its NAK. A missing card shouts
// `Notecard '<name>' could not be found.` and answers NULL_KEY with no event
// (10441-10444). The card lookup is `NotecardAssetIn` (5777-5785), the name
// read as an asset key included. The event's data is the match count as text —
// the pin computes it as `NotecardMatches(rx, card, 0, int.MaxValue).Count / 3`
// and every match contributes three entries (10448) — and a pattern that times
// out shouts `llFindNotecardTextCount: regex timed out` and answers "0" inside
// the answer closure (10450-10454). There is no pause on any path (10437), and
// the body runs `ShoutError`, not `ScriptShoutError`, so no 15 ms follows.
//
// The frame thread answers the call (D39: it owns the scene state); the
// handler in crates/ferroan-scene/src/frame.rs runs the pattern test, the
// lookup, the cache and the event post, and shares Q375's `notecard_read`
// queue, slot bound (`region.notecard-fetch-jobs`) and fan-out.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_list, the arena helpers, scene_invoke and the FERROAN_SCENE_* enum sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.
//
// The `lsl=` key is the name the engine's compiler looks up, and the
// default table's prefix is cut before it looks: `tables=ll` entries carry
// the stripped name (Q375's is `lsl=GetNotecardLine`), while `tables=ossl`
// entries carry the whole one. Spelling it whole here compiles, registers
// and then refuses every script that calls it.

// ferroan-binding id=37603 name=FIND_NOTECARD_TEXT_COUNT args=ssl result=key lsl=FindNotecardTextCount cfn=ll_find_notecard_text_count tables=ll scene=read

int ll_find_notecard_text_count(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_llFindNotecardTextCount`'s three pops (7480-7486): the name and
    // the pattern as text, then the `options` list the body never reads
    // (10435-10457), which rides the call so this id's count check passes.
    scene_text(L, 1, args, 0);
    scene_text(L, 2, args, 1);
    scene_arena_drain();
    SceneArena *arena = scene_arena_new();
    scene_list(L, 3, args, 0, *arena);
    int result = scene_invoke(L, FERROAN_SCENE_FIND_NOTECARD_TEXT_COUNT, args);
    scene_arena_free(arena);
    return result;
}