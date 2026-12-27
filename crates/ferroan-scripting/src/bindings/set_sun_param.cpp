// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetSunParam (Q520, P4.G15.4): two arguments, no answer, and a no-op at the
// pin. The body is `LSLSystemAPI.cs` 13590-13594 at Pin10 7dbaf74dd6 —
// `OsslCheck(TlNone, "osSetSunParam"); World?.RequestModuleInterface<ISunModule>()
// ?.SetSunParameter(param, value);` — over the legacy engine's copy at
// `OSSL_Api.cs` 1667-1671; the declaration is at `ISystemAPI.cs` 658.
// `ISunModule.cs` 30-37 is the only file in the reference tree that names the
// interface and no class implements it, so the null-conditional answers nothing
// on every region and the gate is the whole of the call.
//
// The marker carries `gate=handler` because the body runs the full check and
// not the bare master switch: the generated test is omitted and the frame
// handler in crates/ferroan-scene/src/frame/scene_sun_settings.rs runs the check
// at the pin's own point. On a Ferroan region that check is the threat test
// alone — the crate ships no `[OSSL]` key (`ossl_gate.rs` 59-65) — and `TlNone`,
// being 0 against the `VeryLow` ceiling of 2 (`OsslGate.cs` 208-212), passes, so
// the call reaches its no-op. The two twins therefore agree here and part on a
// region that ships the pin's `osslDefaultEnable.ini`, whose line 88 carries
// `Allow_osSetSunParam = ESTATE_MANAGER,ESTATE_OWNER` and refuses this name
// where the deprecated twin, which carries no line, still answers; Ferroan's
// scene gate runs against `NoWorld`, which grants no role token (D229), so the
// estate form is unreachable in either direction and the recording carries the
// `true` and `false` lines instead.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52004 name=SET_SUN_PARAM args=sf result=void lsl=osSetSunParam cfn=os_set_sun_param tables=ossl scene=write gate=handler

int os_set_sun_param(lua_State *L) {
    // `ISystemAPI.cs` 658's one arity: the parameter name and the value. Neither
    // reaches an interface, so neither is used past the count check.
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_SUN_PARAM, args);
}