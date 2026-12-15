// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osMakeNotecard (Q537, P4.G19.3): both forms of the one name, the text form
// and the list form. The pin declares the two overloads together
// (ISystemAPI.cs 491 and 493 at Pin10 7dbaf74dd6, the signatures at
// Defaults.cs 6870-6885, table indexes 967 and 968) and the two shim entries
// read the second argument differently: `Shim_osMakeNotecard` (SyscallShim.cs
// 7429-7434) converts it with `ConvToString` and `Shim_osMakeNotecardList`
// (7435-7440) with `ConvToLSLList`; both then defer the call to the service
// lane (the pin's `Defer`, whose comment at 7427-7428 names the asset write
// as the reason). The compiler picks the form by the call's argument types
// (D167's overload rule, `ferroan_select_overload`), so at runtime the second
// argument is the list when the call meant the list form and a string — or a
// key or a number coerced to one — when it meant the text form. This trampoline
// reads the second argument's own LSL type and answers with the matching id:
// `LST_LIST` for the list form, the text form for everything else, where the
// text reader's own refusal is the shape a call that meant neither function
// dies in, as `ll_substring_index`'s arity refusal is for its wrong counts.
//
// The write itself is scene state — the notecard lands in the script's prim's
// task inventory — so the call is a scene write (D39): the frame thread
// answers and applies it, the handler in crates/ferroan-scene/src/frame.rs
// runs the pin's gate test, its null-host rule, `OsslSaveNotecard`'s asset and
// item (`LSLSystemAPI.cs` 12235-12281 at Pin10) and the inventory's
// next-free-name rule (`SceneObjectPartInventory.cs` 1011-1024 and
// 1072-1108), and the
// asset's store hands off to the region's worker as the frame thread does no
// I/O (D6). Both markers name the `ossl` table under the full D167 spelling
// (`slua-patch/ossl-builtins.txt` 380-381) and take the generated
// master-switch test in front, the pin's bodies opening with
// `OsslCheck(TlHigh, "osMakeNotecard")` (LSLSystemAPI.cs 12215 and 12222);
// the frame handler carries the rest of the gate's check.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans
// this directory and generates the enum, the registration and the Rust
// dispatch from the markers below, so no shared file lists this binding.

// ferroan-binding id=53700 name=MAKE_NOTECARD args=ss result=void lsl=osMakeNotecard cfn=os_make_notecard tables=ossl scene=write
// ferroan-binding id=53701 name=MAKE_NOTECARD_LIST args=sl result=void lsl=osMakeNotecard cfn=os_make_notecard tables=ossl scene=write

int os_make_notecard(lua_State *L) {
    // The name is the pin's `ConvToString(p0)` argument of both shims: a
    // string, and a key or a number reads as the text the VM coerced it to.
    size_t name_len = 0;
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    if (luaSL_lsl_type(L, 2) == static_cast<uint8_t>(LSLIType::LST_LIST)) {
        // `Shim_osMakeNotecardList`'s `ConvToLSLList(p1)`: the list crosses
        // through the scene arena's charged walk, the same block every other
        // list argument rides (Q432c).
        scene_arena_drain();
        SceneArena *arena = scene_arena_new();
        scene_list(L, 2, args, 0, *arena);
        int result = scene_invoke(L, FERROAN_SCENE_MAKE_NOTECARD_LIST, args);
        scene_arena_free(arena);
        return result;
    }
    // `Shim_osMakeNotecard`'s `ConvToString(p1)`: the text form's contents,
    // bounded by the engine's own memory account before the bridge copies it
    // and by the text reader's chunk cap here.
    size_t contents_len = 0;
    args.text[1] = pure_string(L, 2, &contents_len);
    args.text_len[1] = contents_len;
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_MAKE_NOTECARD, args);
}