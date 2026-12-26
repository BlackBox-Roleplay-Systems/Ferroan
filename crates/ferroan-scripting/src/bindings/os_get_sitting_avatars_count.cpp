// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetSittingAvatarsCount (Q541, P4.G21.2's counts half): both forms of the
// one name, the no-argument and the one-argument. The pin declares the two
// overloads together at `Types/Defaults.cs` 6548-6554 and 6555-6561 at Pin10
// 7dbaf74dd6 — table indexes 922 and 923, the second named
// `osGetSittingAvatarsCount__1` with `ParamTypes { VarType.Key }` and
// `ParamNames { "object_id" }` — the two glue overloads at
// `Glue/ISystemAPI.cs` 735 and 736, and the two inline shims at
// `Glue/SyscallShim.cs` 9069-9073 and 9074-9079, the second popping its key
// with `ConvToString` into the body's `string object_id`; the engine declares
// `integer osGetSittingAvatarsCount(  )` and
// `integer osGetSittingAvatarsCount( key object_id )` at
// `slua-patch/ossl-builtins.txt` 394 and 395 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The compiler picks the form by the
// call's argument count, so this trampoline reads the count off the stack — the
// `osGetPrimCount` pair's shape (`os_get_prim_count.cpp`), and the shape the
// registration requires: two markers that share a table, an LSL name and a
// trampoline register that name once, while two trampolines on one name would
// silently replace each other, which `bindings_gen.rs` 800-870 refuses.
//
// Neither form is gated. The pin's bodies are `LSLSystemAPI.cs` 14193
// (`=> m_host?.ParentGroup?.GetSittingAvatarsCount() ?? 0`) and 14196-14200
// (0 for a key that does not parse, is the zero key, or names no part here,
// and otherwise the addressed part's
// `ParentGroup.GetSittingAvatarsCount()`), and the pin's own comment at 14192
// and 14195 says "ungated upstream" — there is no `OsslCheck` line in either
// body and no `Allow_osGetSittingAvatarsCount` line in the shipped
// `osslDefaultEnable.ini`, so both markers carry `gate=none` and the generated
// arm runs no master-switch test the bodies never run. The count is
// `SceneObjectGroup.GetSittingAvatarsCount` (6777-6781), the length of the
// group's sitting list under its own lock, and the remarks at 6774 say what it
// covers: "This applies to all sitting avatars whether there is a sit target
// set or not." It is the same list `llGetNumberOfPrims` adds to its prim count
// (`LSLSystemAPI.cs` 1841-1846) and the two answers therefore differ by
// exactly the seated avatars, as they do on the pin.
//
// The handler in crates/ferroan-scene/src/frame/scene_forced_link_counts.rs
// reads the count off the calling part's group and off the addressed part's
// group through the frame's own seated-presence walk. Ferroan's frame keeps no
// sit order, so the walk sorts by agent id — a recorded divergence at
// docs/found/Q495.md that answers the same as the pin's sit order for one
// sitter, which is what this row's recording seats, and a count is order-free
// besides.
//
// The reads are scene state, so both calls are scene reads (D39): the frame
// thread answers and the script thread blocks for it. The key crosses through
// the arena `scene_key` renders into, the shape Q495's `llGetObjectPrimCount`
// and Q536's `osGetLinkInventoryName` carry: a compressed key's 36 characters
// are the arena's own string, an uncompressed key's text is the VM's own for
// the call, and the block carries pointers only. The arena outlives
// `scene_invoke`, the only reader of the slots, and is freed after it.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_invoke and the
// FERROAN_SCENE_* enum sit above. build.rs scans this directory and generates
// the enum, the registration and the Rust dispatch from the markers below, so
// no shared file lists this binding.

// ferroan-binding id=54106 name=OS_GET_SITTING_AVATARS_COUNT args= result=int lsl=osGetSittingAvatarsCount cfn=os_get_sitting_avatars_count tables=ossl scene=read gate=none
// ferroan-binding id=54107 name=OS_GET_SITTING_AVATARS_COUNT_KEY args=k result=int lsl=osGetSittingAvatarsCount cfn=os_get_sitting_avatars_count tables=ossl scene=read gate=none

int os_get_sitting_avatars_count(lua_State *L) {
    // `Defaults.cs` 6548-6561's two arities and nothing else.
    int count = lua_gettop(L);
    if (count != 0 && count != 1) {
        luaL_error(L, "osGetSittingAvatarsCount takes no arguments or one key");
        return 0;
    }
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    int result;
    if (count == 1) {
        // `ConvToString(p0)` of `Shim_osGetSittingAvatarsCount1`: the
        // addressed part's key, which the body parses and refuses when it is
        // not a prim here.
        scene_key(L, 1, args, 0, *arena);
        result = scene_invoke(L, FERROAN_SCENE_OS_GET_SITTING_AVATARS_COUNT_KEY, args);
    } else {
        result = scene_invoke(L, FERROAN_SCENE_OS_GET_SITTING_AVATARS_COUNT, args);
    }
    scene_arena_free(arena);
    return result;
}