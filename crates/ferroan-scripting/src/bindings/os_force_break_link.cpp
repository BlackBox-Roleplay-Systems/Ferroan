// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceBreakLink (Q541, P4.G21.2's forced-link write): one integer, no
// answer. The pin declares it at `Types/Defaults.cs` 5431-5437 at Pin10
// 7dbaf74dd6 — table index 763, `ParamTypes { VarType.Integer }`,
// `ParamNames { "linknum" }` — the glue overload at `Glue/ISystemAPI.cs` 565
// and the inline shim at `Glue/SyscallShim.cs` 8016-8020; the engine declares
// `void osForceBreakLink( integer linknum )` at
// `slua-patch/ossl-builtins.txt` 235 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1, and the routing patch sends every
// `os*` name to the `ossl` table.
//
// The body is `LSLSystemAPI.cs` 12638-12642 and it is two statements:
// `OsslCheck(TlVeryLow, "osForceBreakLink")` and `BreakLinkCore(linknum)`.
// The pin's own comment at 6898 names the core — `BreakLinkCore`,
// 6899-6955 — as "the door osForceBreakLink takes (OSSL_Api.cs:2792-2797)",
// and the forced call reaches it with none of `llBreakLink`'s (6880-6897)
// script permission question: no inventory item, no
// `PERMISSION_CHANGE_LINKS` mask and its shout-and-sleep, and no granter. The
// core keeps its null host, its attachment, the `LINK_ROOT` path that delinks
// every child and re-links the rest under the first, the three set shapes,
// `LINK_THIS`, the group's own link-number resolution, the null part and the
// root-it-cannot-break-this-way refusal — and, unlike YEngine's `BreakLink`
// (`LSL_Api.cs` 5013-5097), it carries neither an `OwnerMask` modify check
// nor a stand-up of the group's sitters, so the forced call adds no right the
// pin's core does not already leave out.
//
// The gate is the pin's and not Ferroan's invention. The marker's table gives
// the generated arm the master-switch test the body's `OsslCheck` opens with
// (`OsslGate.cs` 115-119, through `executor.rs` 10364-10373); the
// per-function test — `Allow_osForceBreakLink`, whose shipped line is
// `osslDefaultEnable.ini` 99, `${OSSL|osslParcelOG}ESTATE_MANAGER,ESTATE_OWNER`
// over the empty `osslParcelOG` at 63 — is the handler's, through the region's
// `OsslGate` at ThreatLevel::VeryLow. Both run before the core and nothing
// else does.
//
// The unlink itself is scene state — the group splits through the region's
// stored object graph — so the call is a scene write (D39): the frame thread
// answers and applies it, and the handler in
// crates/ferroan-scene/src/frame/scene_forced_link_counts.rs runs the gate,
// the null host, the attachment and the core's own link-number rules, then the
// plan's commit and the `Changed.LINK` events in the pin's post order. The
// number crosses as the marker's one integer slot, bounded by the block's own
// integer count; the core reads the SL constants off it and refuses the ones
// that name no single prim.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54101 name=OS_FORCE_BREAK_LINK args=i result=void lsl=osForceBreakLink cfn=os_force_break_link tables=ossl scene=write

int os_force_break_link(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_FORCE_BREAK_LINK, args);
}