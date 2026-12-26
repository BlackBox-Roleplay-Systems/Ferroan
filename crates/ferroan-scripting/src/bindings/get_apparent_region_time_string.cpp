// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetApparentRegionTimeString (Q547, P4.G23.2 Apparent time): one integer
// argument, a text answer. The pin's body is the same line as
// `osGetApparentTimeString`'s,
//     OsslCheck(); float f = OsslDayFraction();
//     return f < 0 ? (format24 != 0 ? "00:00:00" : "0:00:00 AM")
//                  : OsslTimeToString(24f * f, format24 != 0);
// (`LSLSystemAPI.cs` 14133 at Pin10 7dbaf74dd6), over the same `OsslDayFraction`
// (14116) and `OsslTimeToString` (14117-14123), the same bare master-switch
// gate (11747) and the same legacy-engine copy (`OSSL_Api.cs` 1613-1623, gating
// on `CheckThreatLevel()` 301-305). The
// shim pops one integer (`Shim_osGetApparentRegionTimeString`,
// `SyscallShim.cs` 9013-9018, slot 912 of the table at 1005), and the argument
// is the pin's `int format24`: any value but 0 asks for the 24-hour form and
// only 0 asks for the 12-hour one, a negative value included on the 24-hour
// side.
//
// As with the float pair, "Region" names no distinction the code makes: this
// reads `GetRegionDayFractionTime` (`EnvironmentModule.cs` 1021-1024) →
// `GetRegionEnvironment` (1007-1010) → `m_scene.RegionEnvironment ??
// m_DefaultEnv`, and neither of this row's string names reaches either
// parcel-lookup form (987-994, 997-1004). A script on a parcel with its own
// environment is rendered from the region's day here. `docs/found/Q547.md`
// carries the reading.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_apparent_time.rs is
// `scene_get_apparent_region_time_string`, which asks for the installed module
// through Q803's door and holds no environment state of its own; the arithmetic
// is `ferroan_scripting::apparent_time_string`, the same function the
// non-region name reaches, because the pin's two bodies are the same line. The
// rendering's own steps — truncation toward zero at each of the three fields,
// single precision throughout, hour 0 as `0:mm:ss AM` and hour 12 as
// `12:mm:ss PM` — are `get_apparent_time_string.cpp`'s note, and this row's
// recording covers both names at the same instants.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_int, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding. The marker carries no `gate=` key, for the
// reason `get_apparent_time.cpp` gives.

// ferroan-binding id=54703 name=GET_APPARENT_REGION_TIME_STRING args=i result=text lsl=osGetApparentRegionTimeString cfn=os_get_apparent_region_time_string tables=ossl scene=read

int os_get_apparent_region_time_string(lua_State *L) {
    FerroanSceneArgs args{};
    // `Shim_osGetApparentRegionTimeString`'s one pop (9015): the format flag.
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_GET_APPARENT_REGION_TIME_STRING, args);
}