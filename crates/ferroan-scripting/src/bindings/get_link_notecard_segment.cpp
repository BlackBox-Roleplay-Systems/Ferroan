// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetLinkNotecardSegment (Q375, P4.F3.11): a segment of one line of the
// notecard named `name` in the link `linknumber` selects (`GetLinkParts`,
// LSLSystemAPI.cs 7050-7080 at Pin10 7dbaf74dd6), read from the first prim of
// the selection that holds one, else the name read as an asset key
// (`LinkNotecardAssets`, 6387-6399) — `[startOffset, startOffset+maxLength)`
// in UTF-16 code units (`NotecardSegmentAnswer`, 509-525), answered as a
// dataserver query key. An empty name answers NULL_KEY with no shout (6364);
// a selection that holds no such notecard shouts `iwGetLinkNotecardSegment:
// Notecard '<name>' not found in link N.` (6377) — `ShoutError`, whose pause
// is not the shout's — and the 15 ms `ChatSleep` follows only when the
// selection names at least one prim (6378); a found card answers the key and
// pauses by the cached-line rule when the region's cache held the card — 1 ms
// on every 16th line read from offset 0 (`NotecardLineCachedSleep`,
// 389-393) — and 25 ms when the fetch will run (6372-6373), the segments
// taking Halcyon's numbers whatever `NotecardPause` says. The frame thread
// answers this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs the link walk, the cache, the fetch queue and the event post, and the
// pause and the shout ride the answer (`SceneAnswer::ValueDelayed`).
//
// The entry goes on the `iw` table under both keys the table carries (D124):
// the full name the patched LSL compiler imports, bound by the generated
// `register_scene(L, "iw")`, and the cut name SLua scripts call, bound beside
// the other `iw` entries in `register_iw`.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file for its answer: the answer is
// the frame's handler.

// ferroan-binding id=37505 name=GET_LINK_NOTECARD_SEGMENT args=isiii result=key lsl=iwGetLinkNotecardSegment cfn=iw_get_link_notecard_segment tables=iw scene=read

int iw_get_link_notecard_segment(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    size_t name_len = 0;
    args.text[0] = pure_string(L, 2, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    args.ints[1] = pure_int(L, 3);
    args.ints[2] = pure_int(L, 4);
    args.ints[3] = pure_int(L, 5);
    args.int_count = 4;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_NOTECARD_SEGMENT, args);
}