// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osForceCreateLink (Q541, P4.G21.2's forced-link write): a key and an
// integer, no answer. The pin declares it at `Types/Defaults.cs` 5424-5430 at
// Pin10 7dbaf74dd6 — table index 762, `ParamTypes { VarType.Key,
// VarType.Integer }`, `ParamNames { "target", "parent" }` — the glue overload
// at `Glue/ISystemAPI.cs` 564 and the inline shim at `Glue/SyscallShim.cs`
// 8010-8015, which pops the integer and then the string; the engine declares
// `void osForceCreateLink( key target, integer parent )` at
// `slua-patch/ossl-builtins.txt` 234 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1, and the routing patch sends every
// `os*` name to the `ossl` table.
//
// The body is `LSLSystemAPI.cs` 12631-12635 and it is two statements:
// `OsslCheck(TlVeryLow, "osForceCreateLink")` and
// `CreateLinkCore(target, parent)`. The pin's own comment over the core
// (6839-6846) names that core — `CreateLinkCore`, 6847-6878 — as "the door
// osForceCreateLink takes", and the forced call reaches it with none of
// `llCreateLink`'s (6797-6837) script permission question: no inventory item,
// no `PERMISSION_CHANGE_LINKS` mask, no granter, no region edit right on
// either object, and no shout, because the core **returns** why it did not
// link and `osForceCreateLink` drops the string — 6844-6845: "llCreateLink
// shouts it, as SL does; osForceCreateLink stays silent, as YEngine's
// CreateLink". The core keeps its own owner and modify checks and the pin's
// no-target text, and this file decodes the block and names the id; nothing
// else is the trampoline's to do.
//
// The gate is the pin's and not Ferroan's invention. The marker's table gives
// the generated arm the master-switch test the body's `OsslCheck` opens with
// (`OsslGate.cs` 115-119, through `executor.rs` 10364-10373); the
// per-function test — `Allow_osForceCreateLink`, whose shipped line is
// `osslDefaultEnable.ini` 159, `${OSSL|osslParcelO}ESTATE_MANAGER,ESTATE_OWNER`
// over the empty `osslParcelO` at 62 — is the handler's, through the region's
// `OsslGate` at ThreatLevel::VeryLow. Both run before the core and nothing
// else does.
//
// The write itself is scene state — the two groups merge through the region's
// stored object graph — so the call is a scene write (D39): the frame thread
// answers and applies it, and the handler in
// crates/ferroan-scene/src/frame/scene_forced_link_counts.rs runs the gate,
// the null host, the attachment and the core's own checks, then the plan's
// commit. The key crosses through the arena `scene_key` renders into, the
// shape Q536's `osGetLinkInventoryName` carries: a compressed key's 36
// characters are the arena's own string, an uncompressed key's text is the VM's
// own for the call, and the block carries pointers only. The core parses it as
// a UUID and answers the pin's no-target text for anything else.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_int, scene_arena_drain, scene_arena_new, scene_arena_free,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54100 name=OS_FORCE_CREATE_LINK args=ki result=void lsl=osForceCreateLink cfn=os_force_create_link tables=ossl scene=write

int os_force_create_link(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_key(L, 1, args, 0, *arena);
    scene_int(L, 2, args, 0);
    int result = scene_invoke(L, FERROAN_SCENE_OS_FORCE_CREATE_LINK, args);
    scene_arena_free(arena);
    return result;
}