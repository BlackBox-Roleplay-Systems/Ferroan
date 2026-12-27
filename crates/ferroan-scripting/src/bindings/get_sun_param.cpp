// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSunParam (Q520, P4.G15.4): one string argument, a float answer. The pin's
// body is `LSLSystemAPI.cs` 13584 at Pin10 7dbaf74dd6 — `OsslCheck(); return
// OsslSunParam(param);` — over the shared private `OsslSunParam` at
// 13568-13582 and the legacy engine's copy at `OSSL_Api.cs` 1633-1637 and
// `GetSunParam` 1639-1657; the declaration is at `ISystemAPI.cs` 656.
//
// The marker carries no `gate=` key for the reason Q547's four do: the body
// opens with the bare `OsslCheck()`, the master switch alone
// (`OsslGate.cs` 115-119), which is the test the generator's gated `ossl` arm
// runs in front of the call (Q530's shape), and no threat level follows it. Its
// deprecated twin `osSunGetParam` (id 52005) carries `gate=handler` instead,
// because the pin's body there runs the full check at `TlNone`.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the marker below, so no shared file lists this binding, and the answer is the
// frame's handler in crates/ferroan-scene/src/frame/scene_sun_settings.rs.

// ferroan-binding id=52001 name=GET_SUN_PARAM args=s result=float lsl=osGetSunParam cfn=os_get_sun_param tables=ossl scene=read

int os_get_sun_param(lua_State *L) {
    // `ISystemAPI.cs` 656's one arity: the parameter name, read with
    // `ConvToString` and deferring the call.
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_GET_SUN_PARAM, args);
}