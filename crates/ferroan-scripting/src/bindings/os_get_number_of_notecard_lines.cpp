// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetNumberOfNotecardLines (Q376, P4.F3.12): how many lines a notecard has,
// read synchronously (`LSLSystemAPI.cs` 13994-14000 at Pin10 7dbaf74dd6,
// upstream `OSSL_Api.cs` 2480-2492). Threat level VeryHigh, the shipped line
// the estate form (`osslDefaultEnable.ini` 215,
// `Allow_osGetNumberOfNotecardLines = ${OSSL|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER`),
// so the marker carries no `gate=` key and the generated arm runs the
// master-switch test in front of this one, the two-level test the pin's
// `OsslCheck(TlVeryHigh, ...)` runs. The frame handler runs the per-function
// test and answers the pin's `{function} permission denied` as a stop.
//
// The count is the number of lines `OsslNotecardLines` (13958-13969) split the
// header-stripped text into, so it is the async `llGetNumberOfNotecardLines`'s
// count for a card with no embedded items and differs for one that has them:
// the async reader's card is empty there (`Card`'s embedded-items rule) and
// this one reads the raw text. No 1024-byte cut, no pause, and a name that
// names no card shouts `Notecard '<name>' could not be found.` and answers -1
// (13998-13999), an empty name included.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=37606 name=OS_GET_NUMBER_OF_NOTECARD_LINES args=s result=int lsl=osGetNumberOfNotecardLines cfn=os_get_number_of_notecard_lines tables=ossl scene=read

int os_get_number_of_notecard_lines(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_osGetNumberOfNotecardLines`'s one pop (8932-8935): the name as
    // text, a name or an item id as the body reads it.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_NUMBER_OF_NOTECARD_LINES, args);
}