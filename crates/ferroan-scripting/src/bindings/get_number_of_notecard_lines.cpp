// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetNumberOfNotecardLines (Q375, P4.F3.11): the prim's notecard named
// `name`, or the name read as an asset key (`NotecardAssetIn`,
// LSLSystemAPI.cs 5777-5785 at Pin10 7dbaf74dd6), answered as a dataserver
// query key; the `dataserver` event carries the line count (the card's lines,
// `PhloxNotecardCache.Card.LineCount`). A name that names no notecard shouts
// `Notecard '<name>' could not be found.` on DEBUG_CHANNEL, then pauses 100 ms
// (`ScriptShoutError`'s 15 replaced by `NotecardSleep`, 341-344 and
// 5799-5800) and answers NULL_KEY; a found card answers the key and pauses by
// `NotecardCountSleep` (365-371): SL's 100 ms, or with `NotecardPause =
// halcyon` Halcyon's 25 ms cached and 50 ms fetched. The frame thread answers
// this call (D39): the handler in crates/ferroan-scene/src/frame.rs runs the
// lookup, the cache, the fetch queue and the event post, and the pause and the
// shout ride the answer (`SceneAnswer::ValueDelayed`).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=37501 name=GET_NUMBER_OF_NOTECARD_LINES args=s result=key lsl=GetNumberOfNotecardLines cfn=ll_get_number_of_notecard_lines tables=ll scene=read

int ll_get_number_of_notecard_lines(lua_State *L) {
    FerroanSceneArgs args{};
    size_t name_len = 0;
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_NUMBER_OF_NOTECARD_LINES, args);
}