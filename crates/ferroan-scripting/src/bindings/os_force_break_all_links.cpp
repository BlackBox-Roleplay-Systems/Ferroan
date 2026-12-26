// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceBreakAllLinks (Q541, P4.G21.2's forced-link write): no arguments, no
// answer. The pin declares it at `Types/Defaults.cs` 5438-5444 at Pin10
// 7dbaf74dd6 — table index 764, empty `ParamTypes` and `ParamNames` — the glue
// overload at `Glue/ISystemAPI.cs` 566 and the inline shim at
// `Glue/SyscallShim.cs` 8021-8024, which passes nothing; the engine declares
// `void osForceBreakAllLinks(  )` at `slua-patch/ossl-builtins.txt` 236 of
// secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1, and the routing
// patch sends every `os*` name to the `ossl` table.
//
// The body is `LSLSystemAPI.cs` 12645-12649 and it is two statements:
// `OsslCheck(TlVeryLow, "osForceBreakAllLinks")` and `BreakAllLinksCore()`.
// The pin's own comment at 6984 names the core — `BreakAllLinksCore`,
// 6985-6999 — as "the door osForceBreakAllLinks takes (OSSL_Api.cs:2800-2805
// calls BreakAllLinks)", and the forced call reaches it with none of
// `llBreakAllLinks`'s (6957-6983) script permission question: no inventory
// item, no `PERMISSION_CHANGE_LINKS` mask and its shout, and no granter. The
// pin's own test states the difference —
// `Tests/InWorldz.Phlox.Tests/NumbersFormattingTests.cs` 439 records that
// `osForceBreakAllLinks` needs **no** `PERMISSION_CHANGE_LINKS`, unlike
// `llBreakAllLinks`, whose header at 31 says so. The core keeps its null host,
// its attachment and its `PrimCount < 2` refusal, and delinks every child with
// the `Changed.LINK` event **inside** the loop, as 6995-6998 does; it sets no
// `HasGroupChanged`, schedules no full update and runs no `ScriptSleep`, and
// unlike YEngine's `BreakAllLinks` (`LSL_Api.cs` 5113-5129) it stands no
// sitter up, so the forced call adds no right and no pause the pin's core does
// not already leave out.
//
// The gate is the pin's and not Ferroan's invention. The marker's table gives
// the generated arm the master-switch test the body's `OsslCheck` opens with
// (`OsslGate.cs` 115-119, through `executor.rs` 10364-10373); the
// per-function test — `Allow_osForceBreakAllLinks`, whose shipped line is
// `osslDefaultEnable.ini` 98, `${OSSL|osslParcelOG}ESTATE_MANAGER,ESTATE_OWNER`
// over the empty `osslParcelOG` at 63 — is the handler's, through the region's
// `OsslGate` at ThreatLevel::VeryLow. Both run before the core and nothing
// else does.
//
// The unlink itself is scene state — every child leaves the group through the
// region's stored object graph — so the call is a scene write (D39): the frame
// thread answers and applies it, and the handler in
// crates/ferroan-scene/src/frame/scene_forced_link_counts.rs runs the gate,
// the null host, the attachment and the core's own prim-count rule, then the
// plan's commit and the events in the pin's post order. A marker with no
// argument list carries no slot, and the generated arm's count check is the
// whole of what the block must satisfy.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=54102 name=OS_FORCE_BREAK_ALL_LINKS args= result=void lsl=osForceBreakAllLinks cfn=os_force_break_all_links tables=ossl scene=write

int os_force_break_all_links(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_OS_FORCE_BREAK_ALL_LINKS, args);
}