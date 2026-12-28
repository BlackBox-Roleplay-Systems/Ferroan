// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSunGetParam (Q520, P4.G15.4): the deprecated name of osGetSunParam (id
// 52001), one string argument and a float answer. The pin's body is
// `LSLSystemAPI.cs` 13587 at Pin10 7dbaf74dd6 — `OsslCheck(TlNone,
// "osSunGetParam"); return OsslSunParam(param);` — over the same shared private
// `OsslSunParam` at 13568-13581 and the legacy engine's copy at `OSSL_Api.cs`
// 1626-1631, which also carries the `OSSLDeprecated` attribute; the declaration
// is at `ISystemAPI.cs` 657.
//
// The marker carries `gate=handler` because the body runs the full check at
// `TlNone` and not the bare master switch, so the generated test is omitted and
// the frame handler in
// crates/ferroan-scene/src/frame/scene_sun_settings.rs runs the check at the
// pin's own point. On a Ferroan region that check is the threat level alone —
// the crate ships no `[OSSL]` key (`ossl_gate.rs` 59-65) — and `TlNone`, being 0
// against the `VeryLow` ceiling of 2 (`OsslGate.cs` 208-212), passes: this name
// answers on a stock region, where the two `TlHigh` writes do not.
// `osslDefaultEnable.ini` carries no `Allow_osSunGetParam` line — the one at 86
// belongs to the other name and is commented out — so the twins agree on a
// region that ships it too.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the marker below, so no shared file lists this binding.

// ferroan-binding id=52005 name=SUN_GET_PARAM args=s result=float lsl=osSunGetParam cfn=os_sun_get_param tables=ossl scene=read gate=handler

int os_sun_get_param(lua_State *L) {
    // `ISystemAPI.cs` 657's one arity: the parameter name, read with
    // `ConvToString`.
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SUN_GET_PARAM, args);
}