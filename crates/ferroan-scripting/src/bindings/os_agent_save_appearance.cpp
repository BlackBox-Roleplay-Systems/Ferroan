// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osAgentSaveAppearance (Q515, P4.G14.5): both forms of the one name, the
// two-argument and the three-argument. The pin declares the two overloads
// together (`ISystemAPI.cs` 487 and 489 at Pin10 7dbaf74dd6, the signatures at
// `Defaults.cs` 6856-6869, table indexes 965 and 966, and the two shim entries
// `SyscallShim.cs` 1058-1059 dispatch to read both leading arguments with
// `ConvToString` and the trailing one with `ConvToInt`, 7412-7426); neither
// form is deferred, so both run inline on the calling thread as the stage-2
// plan's shim column says (`docs/plans/PHASE4-FUNCTIONS-STAGE2.md` 1588-1589).
// The compiler picks the form by the call's argument count, so this trampoline
// reads the count off the stack — the `iw` arity dispatch's shape
// (`ll_substring_index`) — and answers with the matching id.
//
// The two forms differ in nothing the script can see. The pin's two-argument
// body is `=> osAgentSaveAppearance(avatarKey, notecard, 1)`
// (`LSLSystemAPI.cs` 12195) and its three-argument comment at 12197 says
// "includeHuds is accepted, not applied: the store keeps the whole appearance",
// which the body confirms by never reading `includeHuds` (12198-12210). The
// integer therefore crosses the bridge to satisfy the marker's arity and the
// frame's count check, and the handler does not read it; both ids name one
// handler.
//
// The first argument is the pin's `key avatarKey` (`Defaults.cs` 6859's
// `VarType.Key`, `slua-patch/ossl-builtins.txt` 437-438) and rides the scene
// key reader, so a key object answers its text and a string or an LSL-mode key
// answers as it is — which is what `ConvToString` gives the pin's body, and
// what `UUID.TryParse` at `LSLSystemAPI.cs` 12201 then reads. The second is the
// outfit's name, a string, bounded by the engine's own memory account before the
// bridge copies it and by the text reader's chunk cap here.
//
// The write itself is scene state — the outfit lands in the region's bot
// session's two maps — so the call is a scene write (D39): the frame thread
// answers and applies it, the handler in crates/ferroan-scene/src/frame.rs runs
// the pin's gate test, its unparseable-and-zero-key refusal, its
// presence-and-child-agent test with the shout, the bot manager's absence,
// `SaveOutfitToDatabase` (`BotManager.cs` 1594-1625) and
// `OutfitKey` (323-327), and answers the key. Both markers name the `ossl`
// table under the full D167 spelling and take the generated master-switch test
// in front, the pin's bodies opening with `OsslCheck(TlVeryHigh,
// "osAgentSaveAppearance")` (`LSLSystemAPI.cs` 12200 at Pin10); the frame
// handler carries the rest of the gate's check.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// the scene readers and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch from
// the markers below, so no shared file lists this binding.

// ferroan-binding id=51500 name=AGENT_SAVE_APPEARANCE args=ks result=key lsl=osAgentSaveAppearance cfn=os_agent_save_appearance tables=ossl scene=write
// ferroan-binding id=51501 name=AGENT_SAVE_APPEARANCE_HUDS args=ksi result=key lsl=osAgentSaveAppearance cfn=os_agent_save_appearance tables=ossl scene=write

int os_agent_save_appearance(lua_State *L) {
    // `Defaults.cs` 6856-6869's two arities and nothing else: the pin's own
    // overload table carries no third form, and a call the compiler resolved to
    // neither is a call the engine never imports.
    int count = lua_gettop(L);
    if (count != 2 && count != 3) {
        luaL_error(L, "osAgentSaveAppearance takes two or three arguments");
        return 0;
    }
    FerroanSceneArgs args{};
    size_t len = 0;
    // The avatar key: the scene key reader, whose buffer is this trampoline's
    // own and stays alive through the call, as `ll_send_remote_data`'s channel
    // text does.
    char key_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *avatar = scene_key(L, 1, &len, key_text, sizeof(key_text));
    args.text[0] = avatar;
    args.text_len[0] = len;
    // The outfit's name: `ConvToString(p1)` of both shims.
    size_t name_len = 0;
    args.text[1] = pure_string(L, 2, &name_len);
    args.text_len[1] = name_len;
    args.text_count = 2;
    if (count == 3) {
        // `ConvToInt(p2)`, the `includeHuds` the body accepts and does not
        // apply (12197-12198). It rides the call so the three-argument id's
        // count check passes; the handler reads no integer.
        args.ints[0] = pure_int(L, 3);
        args.int_count = 1;
        return scene_invoke(L, FERROAN_SCENE_AGENT_SAVE_APPEARANCE_HUDS, args);
    }
    return scene_invoke(L, FERROAN_SCENE_AGENT_SAVE_APPEARANCE, args);
}