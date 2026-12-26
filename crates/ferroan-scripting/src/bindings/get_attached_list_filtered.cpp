// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAttachedListFiltered (Q478, P4.G9.4): both forms of the one name, the
// integer form and the list form. The pin declares the two overloads together
// (ISystemAPI.cs 805 and 954 at Pin10 7dbaf74dd6, the compiler table entries
// Defaults.cs 3896-3902 TableIndex 552 — `(key avatar, integer attachmentPoint)`
// — and 6909-6915 TableIndex 972 — `(key avatar, list options)`), and the two
// shims read the second argument differently: `Shim_llGetAttachedListFiltered`
// (SyscallShim.cs 6432-6438) converts it with `ConvToInt` and
// `Shim_llGetAttachedListFilteredList` (7464-7470) with `ConvToLSLList`; both
// defer to the one LSLSystemAPI body pair. The compiler picks the form by the
// call's argument types (D167's overload rule, `ferroan_select_overload`,
// keeps the two same-arity forms apart because their signatures differ), so at
// runtime the second argument is the list when the call meant the list form and
// an integer when it meant the integer form. This trampoline reads the second
// argument's own LSL type and answers with the matching id, the shape
// `os_make_notecard` (Q537) carries for the same problem.
//
// The engine's table carries only the list form (builtins.txt 100, `list
// llGetAttachedListFiltered( key avatar, list options )`);
// `slua-patch/ll-builtins.txt` adds the integer form, so a script calling it
// compiles here as the pin compiles it. The two bodies differ observably and
// both are ported as written (LSLSystemAPI.cs 5107-5124 and 10342-10362): the
// integer form answers `["NOT FOUND"]` for a parse failure and for a missing
// or child presence, keeps every attachment at the named point — `0` keeps all
// — and does **not** skip private points; the list form answers `["NOT FOUND"]`
// for a parse failure and a missing presence but `["NOT ON REGION"]` for a
// child, skips private points, and limits the walk to the points the option
// pairs name (`[FILTER_INCLUDE, point]`, the pin's `FilterInclude` 1, pairs
// whose first element is not that integer skipped), an option list naming no
// point keeping every public attachment. Each entry is the group's
// `UUID.ToString()` — text, as the pin's lists hold strings.
//
// The frame thread answers both calls (D39): the handler in
// crates/ferroan-scene/src/frame/scene_script_attach.rs runs each body's gates
// against the presence, and the list option crosses through `scene_invoke`'s
// arena walk as every other list argument does (Q432c, D181).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// pure_int, scene_list, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the markers below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=47805 name=GET_ATTACHED_LIST_FILTERED args=ki result=list lsl=GetAttachedListFiltered cfn=ll_get_attached_list_filtered tables=ll scene=read
// ferroan-binding id=47806 name=GET_ATTACHED_LIST_FILTERED_LIST args=kl result=list lsl=GetAttachedListFiltered cfn=ll_get_attached_list_filtered tables=ll scene=read

int ll_get_attached_list_filtered(lua_State *L) {
    FerroanSceneArgs args{};
    size_t avatar_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are.
    char avatar_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &avatar_len, avatar_text, sizeof(avatar_text));
    args.text_len[0] = avatar_len;
    args.text_count = 1;
    if (luaSL_lsl_type(L, 2) == static_cast<uint8_t>(LSLIType::LST_LIST)) {
        // `Shim_llGetAttachedListFilteredList`'s `ConvToLSLList(p1)`: the
        // options cross through the scene arena's charged walk, the same block
        // every other list argument rides (Q432c).
        scene_arena_drain();
        SceneArena *arena = scene_arena_new();
        scene_list(L, 2, args, 0, *arena);
        int result = scene_invoke(L, FERROAN_SCENE_GET_ATTACHED_LIST_FILTERED_LIST, args);
        scene_arena_free(arena);
        return result;
    }
    // `Shim_llGetAttachedListFiltered`'s `ConvToInt(p1)`: the point crosses as
    // the engine's own integer read, which refuses a second argument that is
    // neither form (executor.cpp 2035-2042, the `pure_int` error) — a guard
    // the compiler's own form choice keeps off the normal path, as
    // `os_make_notecard`'s text reader's refusal is for the call that meant
    // neither of its forms.
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_ATTACHED_LIST_FILTERED, args);
}
