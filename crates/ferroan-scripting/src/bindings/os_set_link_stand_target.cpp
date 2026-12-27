// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osSetLinkStandTarget (Q542, the P4.G21.3 sit ranges and stand targets row): a
// link number and a vector, no answer. The pin's body is `LSLSystemAPI.cs`
// 12871-12879 at Pin10 7dbaf74dd6: `if (m_host?.ParentGroup == null) return;`,
// `SceneObjectPart target = OsslSingleLinkPart(linkNumber);`, `if (target ==
// null) return;`, then `Vector3 old = target.StandOffset; target.StandOffset =
// v;` and only then `if (!old.ApproxEquals(v)) m_host.ParentGroup.HasGroupChanged
// = true;` - the write is unconditional and only the mark reads the comparison,
// as in `osSetStandTarget`. The guard is the group's and not the host's alone:
// a host whose `ParentGroup` is null is refused here and accepted by that
// call. `OsslSingleLinkPart` (12599-12604) refuses `LINK_SET`,
// `LINK_ALL_OTHERS` and `LINK_ALL_CHILDREN` and a null or deleted group, and
// otherwise hands back the first part `GetLinkParts` (7050-7080) selects, so a
// link number that selects nothing is this call's no-op. The field behind it is
// the plain auto-property `SceneObjectPart.StandOffset` (`SceneObjectPart.cs`
// 1470) with no bound, and the pin leaves the same question open as the legacy
// engine does, in a `// todo add limits ?` comment (`OSSL_Api.cs` 6149). The
// body reaches neither the gate nor a helper that does, so the marker carries
// `gate=none` and the pin's `osslDefaultEnable.ini` carries no
// `Allow_osSetLinkStandTarget` line.
//
// The one place the two engines differ observably, recorded under D124 with
// Phlox the reference: the legacy twin at `OSSL_Api.cs` 6147-6169 resolves the
// link number inline and writes only inside `if (!newv.ApproxEquals(target.StandOffset))`,
// so a vector within the tolerance of the part's current offset is stored by
// Phlox and not by YEngine. Ferroan follows Phlox and assigns unconditionally;
// `docs/found/Q542.md` records the gap. The frame handler in
// crates/ferroan-scene/src/frame/scene_sit_ranges.rs resolves the link number
// against the stored scene and stores on the part it selects (D39).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_vector and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=54205 name=SET_LINK_STAND_TARGET args=iv result=void lsl=osSetLinkStandTarget cfn=os_set_link_stand_target tables=ossl scene=write gate=none

int os_set_link_stand_target(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    scene_vector(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_LINK_STAND_TARGET, args);
}