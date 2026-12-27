// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetRegionSunSettings (Q520, P4.G15.4): three arguments, no answer, and the
// row's one write. The pin's body is `LSLSystemAPI.cs` 13539-13551 at Pin10
// 7dbaf74dd6 — `OsslCheck(TlHigh, "osSetRegionSunSettings");`, the null-world
// return, the two wrap loops, then `rs.UseEstateSun`, `rs.SunPosition`,
// `rs.FixedSun`, `rs.Save()` and `TriggerEstateToolsSunUpdate` — over the legacy
// engine's copy at `OSSL_Api.cs` 1501-1516; the declaration is at
// `ISystemAPI.cs` 653 and the fields at `RegionSettings.cs` 362-367, 376-380,
// 396-400 and 402-406.
//
// The marker carries `gate=handler` because the body's first line is the full
// check at `TlHigh` and its refusal stops the script with the gate's text: a
// generated master-switch test in front (Q530's shape) would run before it, and
// the frame handler in
// crates/ferroan-scene/src/frame/scene_sun_settings.rs carries the test at the
// pin's own point instead. `TlHigh` is 5 against the `VeryLow` ceiling of 2 a
// Ferroan region defaults to (`ossl_gate.rs` 59-65, `OsslGate.cs` 208-212), so
// the call is refused on a stock region and the recording carries that refusal
// beside one an `Allow_… = true` line admits. The pin's own shipped line for
// this name is an estate form (`osslDefaultEnable.ini` 94), which Ferroan's
// scene gate cannot reach in either direction because it runs against `NoWorld`,
// which grants no role token (D229).
//
// Two of the body's three assignments are discarded by the pin: `SunPosition`
// and `FixedSun` are constant getters over empty setters, so the wrap and the
// `+ 6` compute and store nothing and the call's whole state change is the one
// bool. The handler assigns that bool to the frame's own model —
// `RegionInfoSettings::use_estate_sun`, the field Q803 put there for this
// caller — and admits the `RegionSettings.Save()` the body runs, on the region's
// write worker, with nobody waiting because the pin's `Save()` is an event
// invoke with no answer channel (`RegionSettings.cs` 120-123). The write is
// scene state, so the call is a scene write (D39) and the frame thread answers
// it.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52003 name=SET_REGION_SUN_SETTINGS args=iif result=void lsl=osSetRegionSunSettings cfn=os_set_region_sun_settings tables=ossl scene=write gate=handler

int os_set_region_sun_settings(lua_State *L) {
    // `ISystemAPI.cs` 653's one arity: the two `ConvToInt` flags and the
    // `ConvToFloat` hour. The hour reaches the handler and the handler runs no
    // wrap on it, for the reason the note above gives.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    args.floats[0] = scene_float(L, 3);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_REGION_SUN_SETTINGS, args);
}