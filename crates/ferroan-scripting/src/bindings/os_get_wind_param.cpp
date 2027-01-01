// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetWindParam (Q534, P4.G18.5): the wind module's parameter read, two
// strings and a float answer. The pin's body is (LSLSystemAPI.cs
// 13623-13629 at Pin10 7dbaf74dd6): `OsslCheck(TlVeryLow, "osGetWindParam")`
// (the two-argument `OsslCheck` at 11748-11749 over `OsslGate.cs`), then
// `World?.RequestModuleInterface<IWindModule>()` — the pin's null module
// returns `0f` — and `wind.WindParamGet(plugin, param)` inside a try whose
// catch answers `0f`, so an unknown plugin or parameter is the zero and not
// a stop: `WindModule.WindParamGet` (`WindModule.cs` 621-632) throws
// `Could not find plugin {0}` for a name the discovery did not return and
// the plugin's own `WindParamGet` throws `Unknown {0} parameter {1}` for a
// name the model does not carry (`SimpleRandomWind.cs` 157-165, the pin's
// default model carrying the one parameter `strength`). The compiler table
// declares both parameters `string` (`slua-patch/ossl-builtins.txt` 327),
// and the scene text reader answers each as the bytes it carries. The frame
// thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_ossl_wind.rs runs the gate and the
// read against the region's `crate::wind::WindModule` — Q463's port of the
// pin's module, whose `wind_param_get` answers the same `Err` text the pin
// throws and this row's handler folds to `0f` as the body's catch does.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_text and scene_invoke sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding; the answer is the frame's handler. The `ossl`
// table's arm runs the master-switch test the marker's table names (the
// pin's `OsslCheck` gate at the top of the body) before the block is decoded,
// as the generated dispatch does for every `ossl` scene marker; the VeryLow
// threat test and the permission lines ride with the handler, which carries
// the calling part's owner as the pin's `Test` reads `m_host.OwnerID`.

// ferroan-binding id=53400 name=OS_GET_WIND_PARAM args=ss result=float lsl=osGetWindParam cfn=os_get_wind_param tables=ossl scene=read

int os_get_wind_param(lua_State *L) {
    FerroanSceneArgs args{};
    // The shim's two pops (`SyscallShim.cs` 8596-8602) in reverse: the
    // parameter first, then the plugin, so the call carries plugin and
    // parameter in the order the body's signature declares them.
    scene_text(L, 1, args, 0);
    scene_text(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_WIND_PARAM, args);
}