// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetPrimCount (Q541, P4.G21.2's counts half): both forms of the one name,
// the no-argument and the one-argument. The pin declares the two overloads
// together at `Types/Defaults.cs` 6534-6540 and 6541-6547 at Pin10
// 7dbaf74dd6 — table indexes 920 and 921, the second named
// `osGetPrimCount__1` with `ParamTypes { VarType.Key }` and
// `ParamNames { "object_id" }` — the two glue overloads at
// `Glue/ISystemAPI.cs` 733 and 734, and the two inline shims at
// `Glue/SyscallShim.cs` 9058-9062 and 9063-9068, the second popping its key
// with `ConvToString` into the body's `string object_id`; the engine declares
// `integer osGetPrimCount(  )` and `integer osGetPrimCount( key object_id )`
// at `slua-patch/ossl-builtins.txt` 392 and 393 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The compiler picks the form by the
// call's argument count, so this trampoline reads the count off the stack — the
// `osOwnerSaveAppearance` pair's shape (`os_owner_save_appearance.cpp`) — and
// answers with the matching id: two markers that share a table, an LSL name
// and a trampoline register that name once, while two trampolines on one name
// would silently replace each other, which `bindings_gen.rs` 800-870 refuses.
//
// Neither form is gated. The pin's bodies are `LSLSystemAPI.cs` 14183
// (`=> m_host?.ParentGroup?.PrimCount ?? 0`) and 14186-14190 (0 for a key that
// does not parse, is the zero key, or names no part here, and otherwise the
// addressed part's `ParentGroup.PrimCount`), and the pin's own comment at
// 14182 and 14185 says "ungated upstream" — there is no `OsslCheck` line in
// either body and no `Allow_osGetPrimCount` line in the shipped
// `osslDefaultEnable.ini`, so both markers carry `gate=none` and the generated
// arm runs no master-switch test the bodies never run (Q530's `osClearInertia`
// is the opposite case, its body opening with the bare `OsslCheck()`). The
// handler in crates/ferroan-scene/src/frame/scene_forced_link_counts.rs reads
// `PrimCount` (`SceneObjectGroup.cs` 620-624, `m_parts.Count`) off the
// calling part's group and off the addressed part's group; seated avatars are
// **not** added, which is the difference from `llGetNumberOfPrims` and not
// from `llGetObjectPrimCount`, whose body (11369-11374) this key form matches
// statement for statement.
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

// ferroan-binding id=54104 name=OS_GET_PRIM_COUNT args= result=int lsl=osGetPrimCount cfn=os_get_prim_count tables=ossl scene=read gate=none
// ferroan-binding id=54105 name=OS_GET_PRIM_COUNT_KEY args=k result=int lsl=osGetPrimCount cfn=os_get_prim_count tables=ossl scene=read gate=none

int os_get_prim_count(lua_State *L) {
    // `Defaults.cs` 6534-6547's two arities and nothing else.
    int count = lua_gettop(L);
    if (count != 0 && count != 1) {
        luaL_error(L, "osGetPrimCount takes no arguments or one key");
        return 0;
    }
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    int result;
    if (count == 1) {
        // `ConvToString(p0)` of `Shim_osGetPrimCount1`: the addressed part's
        // key, which the body parses and refuses when it is not a prim here.
        scene_key(L, 1, args, 0, *arena);
        result = scene_invoke(L, FERROAN_SCENE_OS_GET_PRIM_COUNT_KEY, args);
    } else {
        result = scene_invoke(L, FERROAN_SCENE_OS_GET_PRIM_COUNT, args);
    }
    scene_arena_free(arena);
    return result;
}