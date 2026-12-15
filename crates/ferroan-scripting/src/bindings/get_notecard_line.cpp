// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetNotecardLine (Q375, P4.F3.11): the prim's notecard named `name`, or
// the name read as an asset key (`NotecardAssetIn`, LSLSystemAPI.cs 5777-5785
// at Pin10 7dbaf74dd6), answered as a dataserver query key; the `dataserver`
// event carries the line — cut to `NotecardLineReadCharsMax` (458-485,
// default SL's 1024 bytes), the EOF marker past the end and `""` for a
// negative line (`NotecardLineAnswer`, 498-507). A name that names no notecard
// shouts `Notecard '<name>' could not be found.` on DEBUG_CHANNEL with the
// 15 ms `ChatSleep` (`ScriptShoutError`, 269-273) and answers NULL_KEY; a
// found card answers the key, posts the event from the region's notecard cache
// when it holds the asset and otherwise fetches it (`AnswerNotecardRead`,
// 395-442), and pauses by `NotecardLineSleep` (377-386): SL's 100 ms, or with
// `NotecardPause = halcyon` the cached-line rule (389-393) and 25 ms fetched.
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs runs the lookup, the cache, the
// fetch queue and the event post, and the pause and the shout ride the answer
// (`SceneAnswer::ValueDelayed`).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=37500 name=GET_NOTECARD_LINE args=si result=key lsl=GetNotecardLine cfn=ll_get_notecard_line tables=ll scene=read

int ll_get_notecard_line(lua_State *L) {
    FerroanSceneArgs args{};
    size_t name_len = 0;
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_NOTECARD_LINE, args);
}