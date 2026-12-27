// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkStandTarget (Q542, the P4.G21.3 sit ranges and stand targets row): a
// link number, a vector answer. The pin's body is `LSLSystemAPI.cs`
// 14176-14180 at Pin10 7dbaf74dd6: `if (m_host?.ParentGroup == null) return
// Vector3.Zero;` and `return OsslSingleLinkPart(linkNumber)?.StandOffset ??
// Vector3.Zero;`. So one answer covers three cases: no group, a link number
// that selects no part, and a part whose stored offset is the origin.
// `OsslSingleLinkPart` (12599-12604) selects nothing for `LINK_SET`,
// `LINK_ALL_OTHERS`, `LINK_ALL_CHILDREN`, a negative number that is not
// `LINK_THIS`, one past the last prim, and a null or deleted group;
// `GetLinkParts` (7050-7080) is what refuses them. The body reaches neither the
// gate nor a helper that does, so the marker carries `gate=none` and the pin's
// `osslDefaultEnable.ini` carries no `Allow_osGetLinkStandTarget` line.
//
// The asymmetry its sibling creates, which this row's brief asks about:
// `osGetLinkSitActiveRange` (14165-14170) answers `int.MinValue`, widened into
// its declared float as `-2147483648.0f`, for the same cases where this call
// answers `Vector3.Zero`. A script can therefore detect "no part here" on the
// range and not on the stand target, and `docs/found/Q542.md` records the pair
// so the two are not later "fixed" into agreement. The legacy twins agree with
// Phlox on both (`OSSL_Api.cs` 6124-6136 and 6176-6188), each resolving the
// link number inline. The frame handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs answers the origin from the
// stored scene when the link number selects no part (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the marker below, so no shared file lists this binding.

// ferroan-binding id=54209 name=GET_LINK_STAND_TARGET args=i result=vector lsl=osGetLinkStandTarget cfn=os_get_link_stand_target tables=ossl scene=read gate=none

int os_get_link_stand_target(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_STAND_TARGET, args);
}