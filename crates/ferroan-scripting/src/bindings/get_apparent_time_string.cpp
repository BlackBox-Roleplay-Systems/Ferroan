// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetApparentTimeString (Q547, P4.G23.2 Apparent time): one integer
// argument, a text answer — the region's day as a clock reading. The pin's
// body is one line,
//     OsslCheck(); float f = OsslDayFraction();
//     return f < 0 ? (format24 != 0 ? "00:00:00" : "0:00:00 AM")
//                  : OsslTimeToString(24f * f, format24 != 0);
// (`LSLSystemAPI.cs` 14129 at Pin10 7dbaf74dd6), and the argument is the pin's
// `int format24`: **any** value but 0 asks for the 24-hour form and only 0 asks
// for the 12-hour one, because the body tests `format24 != 0` and not
// `format24 > 0` — a negative value is therefore on the 24-hour side, which is
// the one place the two readings part company. The shim pops one integer
// (`Shim_osGetApparentTimeString`, `SyscallShim.cs` 9002-9007, slot 910 of the
// table at 1003).
//
// `OsslTimeToString` (14117-14123) is the whole of the rendering and Ferroan
// carries it step for step at the C# types: `int h = (int)hours; hours -= h;
// hours *= 60;` and the same twice more, so every step truncates toward zero
// in **single** precision and nothing rounds, then the three arms —
// `"{0:00}:{1:00}:{2:00}"` for the 24-hour form, `"{0}:{1:00}:{2:00} PM"` for
// `h > 12` with `h - 12` and for `h == 12` with `h` itself, and
// `"{0}:{1:00}:{2:00} AM"` otherwise. Hour 0 therefore answers `0:mm:ss AM` and
// hour 12 answers `12:mm:ss PM`, and the 24-hour form zero-pads all three
// fields, so a full day — the clamp's own maximum, `h == 24` — answers
// `24:00:00` and `12:00:00 PM`. The three literals carry plain ASCII spaces
// (the pin's bytes, checked), not the U+202F .NET puts before an AM/PM
// designator in a `DateTime` long-time rendering.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_apparent_time.rs is
// `scene_get_apparent_time_string`, which asks for the installed module through
// Q803's door, reads the region's environment and never the calling part's
// parcel, and holds no environment state of its own; the arithmetic is
// `ferroan_scripting::apparent_time_string`. The instant has no seam on the
// pin's side, so the frame's wall instant is what a replay fixes, as Q461's
// fifteen names are.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_int, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding. The marker carries no `gate=` key: the body
// opens with the bare `OsslCheck()`, the master-switch test the generator puts
// in front of every gated `ossl` arm (Q530's shape), with no threat level
// behind it, so the handler runs no `scene_gated` of its own.

// ferroan-binding id=54701 name=GET_APPARENT_TIME_STRING args=i result=text lsl=osGetApparentTimeString cfn=os_get_apparent_time_string tables=ossl scene=read

int os_get_apparent_time_string(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_osGetApparentTimeString`'s one pop (9004): the format flag.
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_GET_APPARENT_TIME_STRING, args);
}