// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetCurrentSunHour (Q520, P4.G15.4): no arguments, a float answer. The pin's
// body is `LSLSystemAPI.cs` 13560-13565 at Pin10 7dbaf74dd6 — the bare
// `OsslCheck()`, then `World?.RequestModuleInterface<IEnvironmentModule>()` and
// `env == null ? 0f : 24f * env.GetRegionDayFractionTime()` — over the legacy
// engine's copy at `OSSL_Api.cs` 1548-1555, and the declaration is at
// `ISystemAPI.cs` 655. Q803 installed the door this reads through
// (`ferroan_scene::environment_door`), so the region's module is the frame's
// `Scene::environment` and the read runs on the frame thread (D39).
//
// The marker carries no `gate=` key for the reason Q547's four do: the body
// opens with the bare `OsslCheck()`, the master switch alone
// (`OsslGate.cs` 115-119), which is the test the generator's gated `ossl` arm
// runs in front of the call (Q530's shape), and no threat level follows it.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and the answer is the frame's
// handler in crates/ferroan-scene/src/frame/scene_sun_settings.rs. Q520's id
// block is 52000-52099.

// ferroan-binding id=52000 name=GET_CURRENT_SUN_HOUR args= result=float lsl=osGetCurrentSunHour cfn=os_get_current_sun_hour tables=ossl scene=read

int os_get_current_sun_hour(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_CURRENT_SUN_HOUR, args);
}