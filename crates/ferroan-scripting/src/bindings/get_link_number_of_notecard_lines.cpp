// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// iwGetLinkNumberOfNotecardLines (Q375, P4.F3.11): the line count of the
// notecard named `name` in the link `linknumber` selects (`GetLinkParts`,
// LSLSystemAPI.cs 7050-7080 at Pin10 7dbaf74dd6), read from the first prim of
// the selection that holds one, else the name read as an asset key
// (`LinkNotecardAssets`, 6387-6399) — answered as a dataserver query key. An
// empty name answers NULL_KEY with no shout (6327); a selection that holds no
// such notecard shouts `iwGetLinkNumberOfNotecardLines: Link number N does
// not contain notecard '<name>'.` (6336) and pauses 100 ms only when the
// selection is one prim (`Take(2).Count() == 1`, 6339 — Halcyon slept for the
// one-prim link and refused the multi-prim link before any read); a found card
// answers the key and pauses by `NotecardCountSleep` (365-371): SL's 100 ms,
// or with `NotecardPause = halcyon` Halcyon's 25 ms cached and 50 ms fetched.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the link walk, the cache, the fetch
// queue and the event post, and the pause and the shout ride the answer
// (`SceneAnswer::ValueDelayed`).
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

// ferroan-binding id=37503 name=GET_LINK_NUMBER_OF_NOTECARD_LINES args=is result=key lsl=iwGetLinkNumberOfNotecardLines cfn=iw_get_link_number_of_notecard_lines tables=iw scene=read

int iw_get_link_number_of_notecard_lines(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    size_t name_len = 0;
    args.text[0] = pure_string(L, 2, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_NUMBER_OF_NOTECARD_LINES, args);
}