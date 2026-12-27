// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetSitActiveRange (Q542, the P4.G21.3 sit ranges and stand targets row):
// one float, no answer. The pin's body is `LSLSystemAPI.cs` 12843-12848 at
// Pin10 7dbaf74dd6: `if (m_host == null) return;`, then `if (v > 128f) v =
// 128f;` - the row's one bound, and an upper one alone, so a negative range
// stores and bounds no sit - then `if (m_host.SitActiveRange != v) {
// m_host.SitActiveRange = v; if (m_host.ParentGroup != null)
// m_host.ParentGroup.HasGroupChanged = true; }` over the plain auto-property
// `SceneObjectPart.SitActiveRange` (`SceneObjectPart.cs` 1469), which has no
// setter body, no schedule and no update behind it. The write lands on `m_host`
// and not on the group root: the sit test reads the seat's own figure
// (`ScenePresence.cs` 3489-3498). The body reaches neither the gate nor a
// helper that does, so the marker carries `gate=none` and the pin's
// `osslDefaultEnable.ini` carries no `Allow_osSetSitActiveRange` line. The
// legacy engine's counterpart is `OSSL_Api.cs` 6082-6093, the same cap and the
// same `!=` comparison with no null-host guard for `InitLSL` to have filled.
//
// The frame thread applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs runs the cap and the
// comparison and stores the value on the part through the stored scene's own
// path, marking the group the way the pin's `HasGroupChanged` does.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_float and
// scene_invoke sit above. build.rs scans this directory and generates the enum,
// the registration and the Rust dispatch from the marker below, so no shared
// file lists this binding.

// ferroan-binding id=54202 name=SET_SIT_ACTIVE_RANGE args=f result=void lsl=osSetSitActiveRange cfn=os_set_sit_active_range tables=ossl scene=write gate=none

int os_set_sit_active_range(lua_State *L) {
    FerroanSceneArgs args{};
    args.floats[0] = scene_float(L, 1);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_SIT_ACTIVE_RANGE, args);
}