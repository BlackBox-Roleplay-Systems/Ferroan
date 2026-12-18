// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetNotecardLine (Q376, P4.F3.12): one line of a notecard, read
// synchronously (`LSLSystemAPI.cs` 13971-13977 at Pin10 7dbaf74dd6, upstream
// `OSSL_Api.cs` 2424-2434). Threat level VeryHigh, the shipped line the estate
// form (`osslDefaultEnable.ini` 214, `Allow_osGetNotecardLine =
// ${OSSL|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER`), so the marker carries no
// `gate=` key and the generated arm runs the master-switch test in front of
// this one, the two-level test the pin's `OsslCheck(TlVeryHigh, ...)` runs.
// The frame handler runs the per-function test and answers the pin's
// `{function} permission denied` as a stop, which is what a denied call does
// (`OsslGate.cs` 121-128 and 240-241).
//
// The card's lines come from `OsslNotecardLines` (13958-13969): the name read
// as an item id answers the item that carries it whatever its type, any other
// name answers the first **notecard** item of that name, and a gone host or an
// empty name answers no item at all. Every line is answered with its trailing
// `'\r'`s stripped. A line in range is that line and nothing else — no 1024-byte
// cut, the cap being the async line read's (`NotecardLineAnswer`); an
// out-of-range line is the EOF marker `\n\n\n` (13976); and no item is the
// shout `Notecard '<name>' could not be found.` with `ERROR!` (13974-13975).
// An empty name reaches that shout too, because `OsslNotecardLines` answers
// null for it and the body cannot tell the two apart.
//
// There is no pause, and the body runs `ShoutError` rather than
// `ScriptShoutError`, so no 15 ms follows a shout. The frame thread answers
// the call (D39); a card the region's notecard cache does not hold queues the
// fetch and parks the call's reply for it, the pin's service lane
// (`NeedsService` 163-170 and `Defer`, `SyscallShim.cs` 1125-1152, whose
// failure value is the same `ERROR!`, 8921-8926).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=37604 name=OS_GET_NOTECARD_LINE args=si result=text lsl=osGetNotecardLine cfn=os_get_notecard_line tables=ossl scene=read

int os_get_notecard_line(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_osGetNotecardLine`'s two pops (8921-8925): the name as text and
    // the line as an integer.
    scene_text(L, 1, args, 0);
    scene_int(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_NOTECARD_LINE, args);
}