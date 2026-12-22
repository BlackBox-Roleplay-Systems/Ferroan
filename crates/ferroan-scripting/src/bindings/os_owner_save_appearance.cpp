// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osOwnerSaveAppearance (Q515, P4.G14.5): both forms of the one name, the
// one-argument and the two-argument. The pin declares the two overloads
// together (`ISystemAPI.cs` 627 and 628 at Pin10 7dbaf74dd6, the signatures at
// `Defaults.cs` 5838-5851, table indexes 821 and 822, and the two shim entries
// `SyscallShim.cs` 914-915 dispatch to read the leading argument with
// `ConvToString` and the trailing one with `ConvToInt`, 8389-8401); neither
// form is deferred, so both run inline as the stage-2 plan's shim column says
// (`docs/plans/PHASE4-FUNCTIONS-STAGE2.md` 1590-1591). The compiler picks the
// form by the call's argument count, so this trampoline reads the count off the
// stack — the `iw` arity dispatch's shape (`ll_substring_index`) — and answers
// with the matching id.
//
// The two forms differ in nothing the script can see. The pin's one-argument
// body is `=> osOwnerSaveAppearance(notecard, 1)` (`LSLSystemAPI.cs` 13260) and
// its two-argument comment at 13262 says "includeHuds is accepted, not applied:
// the store keeps the whole appearance", which the body confirms by never
// reading `includeHuds` (13263-13270). The integer therefore crosses the bridge
// to satisfy the marker's arity and the frame's count check, and the handler
// does not read it; both ids name one handler.
//
// The argument is the outfit's name, a string (`Defaults.cs` 5841's
// `VarType.String`, `slua-patch/ossl-builtins.txt` 293-294), bounded by the
// engine's own memory account before the bridge copies it and by the text
// reader's chunk cap here. Unlike `osAgentSaveAppearance` there is no key
// argument: the owner is the calling prim's owner, which the frame reads off the
// call, and the pin's `m_host == null` half of the same line (13266) is the
// gone host the frame's owner resolution answers.
//
// The write itself is scene state — the outfit lands in the region's bot
// session's two maps — so the call is a scene write (D39): the frame thread
// answers and applies it, the handler in crates/ferroan-scene/src/frame.rs runs
// the pin's gate test, the bot manager's absence and the gone host,
// `SaveOutfitToDatabase` (`BotManager.cs` 1594-1625) and `OutfitKey` (323-327),
// and answers the key. Both markers name the `ossl` table under the full D167
// spelling and take the generated master-switch test in front, the pin's bodies
// opening with `OsslCheck(TlHigh, "osOwnerSaveAppearance") (`LSLSystemAPI.cs`
// 13265 at Pin10); the frame handler carries the rest of the gate's check.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the markers below, so no shared file lists this binding.

// ferroan-binding id=51502 name=OWNER_SAVE_APPEARANCE args=s result=key lsl=osOwnerSaveAppearance cfn=os_owner_save_appearance tables=ossl scene=write
// ferroan-binding id=51503 name=OWNER_SAVE_APPEARANCE_HUDS args=si result=key lsl=osOwnerSaveAppearance cfn=os_owner_save_appearance tables=ossl scene=write

int os_owner_save_appearance(lua_State *L) {
    // `Defaults.cs` 5838-5851's two arities and nothing else.
    int count = lua_gettop(L);
    if (count != 1 && count != 2) {
        luaL_error(L, "osOwnerSaveAppearance takes one or two arguments");
        return 0;
    }
    FerroanSceneArgs args{};
    // `ConvToString(p0)` of both shims: the outfit's name.
    size_t name_len = 0;
    args.text[0] = pure_string(L, 1, &name_len);
    args.text_len[0] = name_len;
    args.text_count = 1;
    if (count == 2) {
        // `ConvToInt(p1)`, the `includeHuds` the body accepts and does not
        // apply (13262-13263). It rides the call so the two-argument id's count
        // check passes; the handler reads no integer.
        args.ints[0] = pure_int(L, 2);
        args.int_count = 1;
        return scene_invoke(L, FERROAN_SCENE_OWNER_SAVE_APPEARANCE_HUDS, args);
    }
    return scene_invoke(L, FERROAN_SCENE_OWNER_SAVE_APPEARANCE, args);
}