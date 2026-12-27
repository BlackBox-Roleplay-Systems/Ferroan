// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetEstateSunSettings (Q520, P4.G15.4): two arguments, no answer. The pin's
// body is `LSLSystemAPI.cs` 13554-13557 at Pin10 7dbaf74dd6 and its whole
// extent is one line — `OsslCheck(TlHigh, "osSetEstateSunSettings");` — over the
// legacy engine's copy at `OSSL_Api.cs` 1524-1542, where the entire method, the
// `CheckThreatLevel` included, sits inside a block comment. The pin's own doc
// comment over the Phlox body says why: "High upstream, and its whole body is
// commented out since EEP: a gated no-op, kept so the call compiles." The
// declaration is at `ISystemAPI.cs` 654.
//
// The two engines disagree on whether the gate runs at all, and this row follows
// the Phlox one, which is the engine the region runs: the marker carries
// `gate=handler`, the generated master-switch test is omitted, and the frame
// handler in crates/ferroan-scene/src/frame/scene_sun_settings.rs runs the full
// check at `ThreatLevel::High` at the pin's own point. `TlHigh` is 5 against
// the `VeryLow` ceiling of 2 a Ferroan region defaults to (`ossl_gate.rs` 59-65,
// `OsslGate.cs` 208-212), so the call is refused on a stock region and the
// recording carries that refusal beside one an `Allow_… = true` line admits.
// The pin's own shipped line for this name is an estate form
// (`osslDefaultEnable.ini` 93), which Ferroan's scene gate cannot reach in
// either direction because it runs against `NoWorld`, which grants no role
// token (D229).
//
// Both arguments are unread by the body and by the handler, and the estate row
// the name suggests is not touched: neither engine's body reaches
// `EstateSettings`, which has no sun field.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52002 name=SET_ESTATE_SUN_SETTINGS args=if result=void lsl=osSetEstateSunSettings cfn=os_set_estate_sun_settings tables=ossl scene=write gate=handler

int os_set_estate_sun_settings(lua_State *L) {
    // `ISystemAPI.cs` 654's one arity: the integer sun-fixed flag and the float
    // hour, both read and neither used.
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_ESTATE_SUN_SETTINGS, args);
}