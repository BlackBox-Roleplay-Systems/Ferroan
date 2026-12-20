// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetNotecard (Q376, P4.F3.12): a whole notecard as one text
// (`LSLSystemAPI.cs` 13981-13990 at Pin10 7dbaf74dd6, upstream
// `OSSL_Api.cs` 2451-2461). Threat level VeryHigh, the shipped line the estate
// form (`osslDefaultEnable.ini` 213, `Allow_osGetNotecard =
// ${OSSL|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER`), so the marker carries no
// `gate=` key and the generated arm runs the master-switch test in front of
// this one, the two-level test the pin's `OsslCheck(TlVeryHigh, ...)` runs.
// The frame handler runs the per-function test and answers the pin's
// `{function} permission denied` as a stop.
//
// The card's lines come from `OsslNotecardLines` (13958-13969), as
// `osGetNotecardLine`'s do, and the answer is every one of them joined with a
// newline **after** each (13985-13987), so the text ends with a newline and an
// empty card answers the empty string rather than a lone one. No 1024-byte cut
// and no pause; a name that names no card shouts
// `Notecard '<name>' could not be found.` and answers `ERROR!` (13983-13984),
// an empty name included, for the reason `os_get_notecard_line.cpp` gives.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=37605 name=OS_GET_NOTECARD args=s result=text lsl=osGetNotecard cfn=os_get_notecard tables=ossl scene=read

int os_get_notecard(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_osGetNotecard`'s one pop (8927-8930): the name as text, a name or
    // an item id as the body reads it.
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_NOTECARD, args);
}