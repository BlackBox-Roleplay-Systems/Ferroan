// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osWindActiveModelPluginName (Q534, P4.G18.5): no arguments, a text answer
// — the active wind model's name, or the empty string. The pin's body is one
// line over the gate (LSLSystemAPI.cs 13604-13608 at Pin10 7dbaf74dd6):
// `OsslCheck(TlNone, "osWindActiveModelPluginName")` (the two-argument
// `OsslCheck` at 11748-11749 over `OsslGate.cs` — `TlNone`, the level the
// default ceiling always admits), then
// `World?.RequestModuleInterface<IWindModule>()?.WindActiveModelPluginName
// ?? string.Empty` — the property (`WindModule.cs` 639-651) is the active
// plugin's `Name`, or `String.Empty` for the module the region did not take,
// which is the pin's null-interface arm and not a stop. The compiler table
// declares the call without parameters and a `string` answer
// (`slua-patch/ossl-builtins.txt` 325). The frame thread answers this call
// (D39): the handler in crates/ferroan-scene/src/frame/scene_ossl_wind.rs
// runs the gate and reads the name from the region's `crate::wind::WindModule`
// — Q463's port of the pin's module, whose `wind_active_model_plugin_name`
// answers the same empty string for a module that took no region, the state
// this row's recording witnesses from both sides.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site
// in executor.cpp, where FerroanSceneArgs, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the marker below, so
// no shared file lists this binding; the answer is the frame's handler. The
// `ossl` table's arm runs the master-switch test the marker's table names
// (the pin's `OsslCheck` gate at the top of the body) before the block is
// decoded, as the generated dispatch does for every `ossl` scene marker; the
// `TlNone` threat test — which the default ceiling always admits and a
// lowered one still does — rides with the handler, which carries the calling
// part's owner as the pin's `Test` reads `m_host.OwnerID`.

// ferroan-binding id=53402 name=OS_WIND_ACTIVE_MODEL_PLUGIN_NAME args= result=text lsl=osWindActiveModelPluginName cfn=os_wind_active_model_plugin_name tables=ossl scene=read

int os_wind_active_model_plugin_name(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_OS_WIND_ACTIVE_MODEL_PLUGIN_NAME, args);
}