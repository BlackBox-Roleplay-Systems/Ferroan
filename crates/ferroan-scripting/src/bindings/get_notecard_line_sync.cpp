// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetNotecardLineSync (Q376, P4.F3.12): the line of the prim's notecard
// named `name`, answered as the call's own value and never cut to
// `NotecardLineReadCharsMax` (`LSLSystemAPI.cs` 5844-5859 at Pin10
// 7dbaf74dd6 — the pin cuts only the async line read). The name is looked up
// by name only, through `FindInventoryItem(name, AssetType.Notecard)`
// (19519-19527), so a name that spells a notecard's key names no card and
// answers the EOF marker `\n\n\n` with no shout; a gone host or an empty name
// does the same (5846). A name that names no notecard item shouts
// `Notecard '<name>' not found.` on DEBUG_CHANNEL — the async reads' sentence
// is `could not be found.`, and the two are not the same text — and answers
// the same marker with no 15 ms, because the body runs `ShoutError` (658-663)
// and not `ScriptShoutError` (5849). A card the asset service has no data for
// answers the marker silently (5851), and so does a line negative or past the
// end (5854).
//
// The frame thread answers this call (D39: it owns the scene state). The
// handler in crates/ferroan-scene/src/frame.rs runs the lookup and the cache;
// a card the region's notecard cache does not hold queues the fetch and parks
// the call's reply for it, which is the pin's service lane — `NeedsService`
// (157-170) defers exactly when the item exists and the asset is not cached,
// and `Defer` (`SyscallShim.cs` 1125-1152) parks the script until the lane
// answers. There is no pause on any path: the body calls none (5844-5859).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.
//
// The `lsl=` key is the name the engine's compiler looks up, and the
// default table's prefix is cut before it looks: `tables=ll` entries carry
// the stripped name (Q375's is `lsl=GetNotecardLine`), while `tables=ossl`
// entries carry the whole one. Spelling it whole here compiles, registers
// and then refuses every script that calls it.

// ferroan-binding id=37600 name=GET_NOTECARD_LINE_SYNC args=si result=text lsl=GetNotecardLineSync cfn=ll_get_notecard_line_sync tables=ll scene=read

int ll_get_notecard_line_sync(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_llGetNotecardLineSync`'s two pops (6455-6460): the name as text,
    // bounded by the engine's own memory account before the bridge copies it,
    // and the line as an integer.
    scene_text(L, 1, args, 0);
    scene_int(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_GET_NOTECARD_LINE_SYNC, args);
}