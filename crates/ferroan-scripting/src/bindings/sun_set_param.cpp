// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSunSetParam (Q520, P4.G15.4): the deprecated name of osSetSunParam (id
// 52004), two arguments and no answer, and a no-op at the pin for the same
// reason — `ISunModule.cs` 30-37 is the only file in the reference tree that
// names the interface and no class implements it. The body is
// `LSLSystemAPI.cs` 13597-13601 at Pin10 7dbaf74dd6, over the legacy engine's
// copy at `OSSL_Api.cs` 1660-1665; the declaration is at `ISystemAPI.cs` 659.
//
// The marker carries `gate=handler` because the body runs the full check at
// `TlNone` and not the bare master switch, so the generated test is omitted and
// the frame handler in
// crates/ferroan-scene/src/frame/scene_sun_settings.rs runs the check at the
// pin's own point.
//
// The check is the threat level alone on a Ferroan region, which ships no
// `[OSSL]` key (`ossl_gate.rs` 59-65), and `TlNone`, being 0 against the
// `VeryLow` ceiling of 2 (`OsslGate.cs` 208-212), passes: the call reaches its
// no-op. `osslDefaultEnable.ini` carries no line for this name where 88 carries
// one for its twin `osSetSunParam`, so on a region that ships that ini the two
// part company and only this one answers; Ferroan's scene gate runs against
// `NoWorld`, which grants no role token (D229), so the estate form is
// unreachable in either direction and the recording carries the `true` and
// `false` lines instead.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_float, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding.

// ferroan-binding id=52006 name=SUN_SET_PARAM args=sf result=void lsl=osSunSetParam cfn=os_sun_set_param tables=ossl scene=write gate=handler

int os_sun_set_param(lua_State *L) {
    // `ISystemAPI.cs` 659's one arity: the parameter name and the value. Neither
    // reaches an interface, so neither is used past the count check.
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SUN_SET_PARAM, args);
}