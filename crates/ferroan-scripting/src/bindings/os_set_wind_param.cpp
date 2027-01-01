// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetWindParam (Q534, P4.G18.5): the wind module's parameter write, two
// strings and a float, no answer. The pin's body is (LSLSystemAPI.cs
// 13611-13620 at Pin10 7dbaf74dd6): `OsslCheck(TlVeryLow, "osSetWindParam")`
// (the two-argument `OsslCheck` at 11748-11749 over `OsslGate.cs`), then
// `World?.RequestModuleInterface<IWindModule>()` — the pin's null module
// returns — then the weather's own door, `if (wind.WindVolumes?.Enabled ==
// true && !WindVolumeAccess.MayChangeWind(World, m_host.OwnerID)) return;`:
// with [Weather] on, only an estate owner, an estate manager or a god may
// change the region's wind from a script, and the refusal is silent — the
// script goes on (`WindVolumeRules.cs` 144-148 is the rule, over
// `Scene.Permissions.CanIssueEstateCommand` 867-880 and `IsGod` 883-895).
// With [Weather] off the call is open to every script that passes the
// [OSSL] gate, as before. The last line is `wind.WindParamSet(plugin, param,
// value)` inside a try whose catch swallows everything, so an unknown plugin
// or a non-finite value (`WindModule.cs` 600-618: the throw for the first,
// the pin's own warning and the unchanged value for the second) writes
// nothing and stops nothing. The compiler table declares the parameters
// `string, string, float` (`slua-patch/ossl-builtins.txt` 326). The frame
// thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_ossl_wind.rs runs the gate, the
// weather's door — `Scene::may_change_wind`, folded to the frame's own
// `is_god` or to the installed estate rule, the two handlers
// `PermissionsModule` subscribes (`PermissionsModule.cs` 256-262) — and the
// write against the region's `crate::wind::WindModule`, Q463's port of the
// pin's module. The god half is `is_god` and not `permissions_is_god`, which
// keeps `NoModule` on the folded rule: both facades answer true with no
// subscriber, so the handler-less region is FIX 2's arm
// (docs/found/Q534.md).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_text, scene_float and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding; the answer is the frame's handler. The
// `ossl` table's arm runs the master-switch test the marker's table names
// (the pin's `OsslCheck` gate at the top of the body) before the block is
// decoded, as the generated dispatch does for every `ossl` scene marker; the
// VeryLow threat test and the permission lines ride with the handler, which
// carries the calling part's owner as the pin's `Test` reads `m_host.OwnerID`
// and as the weather's own door reads it too.

// ferroan-binding id=53401 name=OS_SET_WIND_PARAM args=ssf result=void lsl=osSetWindParam cfn=os_set_wind_param tables=ossl scene=write

int os_set_wind_param(lua_State *L) {
    FerroanSceneArgs args{};
    // The shim's three pops (`SyscallShim.cs` 8589-8595) in reverse: the
    // value first, then the parameter, then the plugin, so the call carries
    // them in the order the body's signature declares them.
    scene_text(L, 1, args, 0);
    scene_text(L, 2, args, 1);
    args.floats[0] = scene_float(L, 3);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_OS_SET_WIND_PARAM, args);
}