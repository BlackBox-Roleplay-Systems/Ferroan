// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetLinkSitActiveRange (Q542, the P4.G21.3 sit ranges and stand targets
// row): a link number and a float, no answer. The pin's body is
// `LSLSystemAPI.cs` 12851-12859 at Pin10 7dbaf74dd6: `if (m_host == null)
// return;`, the same `if (v > 128f) v = 128f;` cap the single-part setter runs,
// then one `changed` flag over `foreach (SceneObjectPart sop in
// GetLinkParts(linkNumber))` - `if (sop.SitActiveRange != v) {
// sop.SitActiveRange = v; changed = true; }` - and finally
// `if (changed && m_host.ParentGroup != null) m_host.ParentGroup.HasGroupChanged
// = true;`, so the mark is one for the whole call and not one per prim.
// `GetLinkParts` (7050-7080) is the multi-prim resolver: `LINK_SET` every prim
// in link order, `LINK_ALL_OTHERS` every prim but `m_host`,
// `LINK_ALL_CHILDREN` every prim but the root, `LINK_THIS` `m_host`, `0` and
// `LINK_ROOT` the root, and a positive number inside `1 < n <= PrimCount` the
// part carrying it - anything else yields nothing, which is this body's no-op
// for an unknown link number. The write lands on each selected prim's own
// field, as `osSetSitActiveRange`'s lands on `m_host`'s. The body reaches
// neither the gate nor a helper that does, so the marker carries `gate=none`,
// and the pin's `osslDefaultEnable.ini` carries no
// `Allow_osSetLinkSitActiveRange` line. The legacy engine's counterpart is
// `OSSL_Api.cs` 6095-6117, the same cap, the same per-prim comparison and the
// same one mark, with `InitLSL()` in place of the null-host guard.
//
// The frame thread applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs resolves the link number
// against the stored scene, runs the cap and the comparison per prim and marks
// the group once.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_float and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=54203 name=SET_LINK_SIT_ACTIVE_RANGE args=if result=void lsl=osSetLinkSitActiveRange cfn=os_set_link_sit_active_range tables=ossl scene=write gate=none

int os_set_link_sit_active_range(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    args.floats[0] = scene_float(L, 2);
    args.float_count = 1;
    return scene_invoke(L, FERROAN_SCENE_SET_LINK_SIT_ACTIVE_RANGE, args);
}