// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetRegionFlags (Q459, the P4.G7.7 region identity and flags row's read):
// no arguments, an integer answer. The pin's body is LSLSystemAPI.cs
// 1867-1881 at Pin10 7dbaf74dd6, under the comment at 1863-1866: a region
// that registered an `IEstateModule` answers that module's
// `GetRegionFlags()` — the full word, `EstateManagementModule.cs` 134-191 —
// and a region without one answers the six bits `RegionSettings` holds,
// ORing REGION_FLAG_ALLOW_DAMAGE (0x1), REGION_FLAG_BLOCK_FLY (0x80000),
// REGION_FLAG_RESTRICT_PUSHOBJECT (0x400000), REGION_FLAG_DISABLE_COLLISIONS
// (0x1000), REGION_FLAG_DISABLE_PHYSICS (0x4000) and REGION_FLAG_SANDBOX
// (0x100) for AllowDamage, BlockFly, RestrictPushing, DisableCollisions,
// DisablePhysics and Sandbox, and 0 when the region info or its settings are
// absent.
//
// The frame thread answers this call (D39: it owns the scene state): the
// handler in crates/ferroan-scene/src/frame.rs ORs those six bits from the
// installed `RegionInfoModel`'s region settings. Ferroan's region registers no
// estate module — its estate word feeds the SimStats report only
// (`estate_region_flags`) — so the settings fold is the rule this binding
// follows, which is also the half the row's oracle names and the half the
// pin's harness records, a harness that registers no estate module either.
// The estate branch and the six bit positions it shares with the estate word
// are recorded in docs/found/Q459.md.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler.

// ferroan-binding id=45904 name=GET_REGION_FLAGS args= result=int lsl=GetRegionFlags cfn=ll_get_region_flags tables=ll scene=read

int ll_get_region_flags(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_REGION_FLAGS, args);
}