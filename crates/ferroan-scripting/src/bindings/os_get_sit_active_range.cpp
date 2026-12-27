// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSitActiveRange (Q542, the P4.G21.3 sit ranges and stand targets row): no
// arguments, a float answer. The pin's body is
// `public float osGetSitActiveRange() => m_host?.SitActiveRange ?? 0f;`
// (`LSLSystemAPI.cs` 14162 at Pin10 7dbaf74dd6) over the plain auto-property
// `SceneObjectPart.SitActiveRange` (`SceneObjectPart.cs` 1469), which has no
// initializer and so answers `0f` on a part no writer touched - and `0f` is
// not a refused sit but an unbounded one: the sit test reads the figure at
// `ScenePresence.cs` 3489-3498, refuses a negative range outright
// (`if (range < 0) return;`) and applies the distance test only under
// `if (range > 1e-5f)`, so the default compares nothing. The setter this row
// writes beside it caps at 128 and bounds nothing below (`LSLSystemAPI.cs`
// 12843-12848), so a stored range may be negative, huge, NaN or an infinity.
// The body reaches neither the gate nor a helper that does, so the marker
// carries `gate=none` and the pin's `osslDefaultEnable.ini` carries no
// `Allow_osGetSitActiveRange` line. The legacy engine's counterpart is
// `OSSL_Api.cs` 6119-6122, the same field with no null host to answer for.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs reads the part the call's
// owner names, the same stored figure the sit decision reads, so a getter run
// after a setter answers what the setter wrote and nothing is clamped on the
// way out.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.

// ferroan-binding id=54206 name=GET_SIT_ACTIVE_RANGE args= result=float lsl=osGetSitActiveRange cfn=os_get_sit_active_range tables=ossl scene=read gate=none

int os_get_sit_active_range(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_SIT_ACTIVE_RANGE, args);
}