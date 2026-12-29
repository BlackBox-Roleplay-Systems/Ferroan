// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkSitActiveRange (Q542, the P4.G21.3 sit ranges and stand targets
// row): a link number, a float answer. The pin's body is `LSLSystemAPI.cs`
// 14165-14170 at Pin10 7dbaf74dd6, whose own header reads "int.MinValue for a
// negative link or an unknown one, as upstream": `if (m_host?.ParentGroup ==
// null) return 0f;`, then `SceneObjectPart t = OsslSingleLinkPart(linkNumber);`
// and `return t == null ? int.MinValue : t.SitActiveRange;`. The `int.MinValue`
// branch is an `int` widening into the body's declared `float`, so the answer
// for a link number that selects nothing is `-2147483648.0f` and not `0f`, not
// a NaN and not a refusal: the sentinel is exact in binary32 and a script can
// compare against it. `OsslSingleLinkPart` (12599-12604) selects nothing for
// `LINK_SET`, `LINK_ALL_OTHERS`, `LINK_ALL_CHILDREN`, a negative number that is
// not `LINK_THIS`, one past the last prim, and a null or deleted group;
// `GetLinkParts` (7050-7080) is what refuses them. The body reaches neither the
// gate nor a helper that does, so the marker carries `gate=none` and the pin's
// `osslDefaultEnable.ini` carries no `Allow_osGetLinkSitActiveRange` line.
//
// The asymmetry this row's brief asks about, and the reason the two link-form
// getters are not interchangeable: `osGetLinkStandTarget` answers
// `Vector3.Zero` for the same cases, and Phlox's own body at 14176-14180 says
// so, so a script cannot tell "no part here" from "a part whose stand offset is
// the origin" on that call while it can on this one. The legacy twins agree
// with Phlox on both (`OSSL_Api.cs` 6124-6136 and 6176-6188), each resolving
// the link number inline; `docs/found/Q542.md` records the pair. The frame
// handler in crates/ferroan-scene/src/frame/scene_sit_ranges.rs answers the
// sentinel from the stored scene when the link number selects no part (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the marker below, so no shared file lists this binding.

// ferroan-binding id=54207 name=GET_LINK_SIT_ACTIVE_RANGE args=i result=float lsl=osGetLinkSitActiveRange cfn=os_get_link_sit_active_range tables=ossl scene=read gate=none

int os_get_link_sit_active_range(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_SIT_ACTIVE_RANGE, args);
}