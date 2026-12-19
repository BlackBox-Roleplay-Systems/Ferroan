// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// Both `llMapBeacon` forms (Q367, P4.F3.4), one file and one trampoline the
// way `setPenColor`'s three are: the two forms' signatures differ, so the
// pin's compiler table carries both — the agent form
// `void llMapBeacon(string agent, string text, vector color)`
// (InWorldz.Phlox/Types/Defaults.cs 4596-4602 at Pin10 7dbaf74dd6,
// TableIndex 650) and the list form `void llMapBeacon(string region_name,
// vector pos, list options)` (`llMapBeacon__3`, Defaults.cs 6972-6978,
// TableIndex 981; the pinned engine's builtins.txt declares only the list
// form at its line 314, and `slua-patch/ll-builtins.txt` restores the
// agent one) — and the trampoline tells them apart at run time by the
// second argument's LSL type, as the compiler does: a string is the agent
// form's `text`, a vector the list form's `pos`.
//
// The list form's body is `ScriptSleep(1000)` and nothing else
// (`LSLSystemAPI.cs` 10548-10550; the comment above it, 10543-10547, says
// no beacon message is sent to a viewer and the call "does what the
// definition says it does where it has no effect: nothing, after its
// sleep"). The sleep is the trampoline's, as `llCloseRemoteDataChannel`'s
// is: it runs on every path — the only path — and the frame's answer for
// the entry is the established void a no-op handler gives (Q443's
// `llRemoteDataSetRegion` shape: the call exists to hold the row's entry on
// the one bridge). The recording carries the wake as 1000 ms and no packet.
//
// The agent form's body is `LSLSystemAPI.cs` 21478-21495: a null host or
// world returns (21483), a key `UUID.TryParse` refuses returns (21485), an
// absent or child agent returns (21488), and a present
// root agent takes one debug log line — `m_log.LogDebug("[PhloxAPI]:
// llMapBeacon: beacon for {0} at {1} text='{2}'", agentId, pos, text ??
// "")` (21493-21494), `pos` the part's absolute position — and no packet
// and no sleep, whatever the stale "sends an IM … as a workaround" comment
// above it says (the plan's question 2). The frame thread answers this call
// (D39): the handler in crates/ferroan-scene/src/frame.rs runs those gates
// against the session's presence and the part's pose and writes the line
// through the crate's logger; the log is not a script-observable, and the
// recording's three sections carry no packet and no wake, which is what
// tells this form from the list one.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_string, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the markers below, so no shared file lists
// this binding; the registration keeps each distinct (table, lsl, cfn) once
// at the smallest id, and the two dispatch arms carry the two forms.

// ferroan-binding id=36704 name=MAP_BEACON args=ssv result=void lsl=MapBeacon cfn=ll_map_beacon tables=ll scene=read
// ferroan-binding id=36705 name=MAP_BEACON_REGION args= result=void lsl=MapBeacon cfn=ll_map_beacon tables=ll scene=read

int ll_map_beacon(lua_State *L) {
    int top = lua_gettop(L);
    FerroanSceneArgs args{};
    if (top == 3 && lua_type(L, 2) == LUA_TSTRING) {
        // The agent form: (string agent, string text, vector color). The
        // agent key crosses as text and the handler runs the pin's parse;
        // the color rides to the count check and the body reads none of it.
        size_t len = 0;
        const uint8_t *agent = pure_string(L, 1, &len);
        args.text[0] = agent;
        args.text_len[0] = len;
        size_t text_len = 0;
        const uint8_t *text = pure_string(L, 2, &text_len);
        args.text[1] = text;
        args.text_len[1] = text_len;
        args.text_count = 2;
        scene_vector(L, 3, args, 0);
        return scene_invoke(L, FERROAN_SCENE_MAP_BEACON, args);
    }
    if (top == 3 && lua_isvector(L, 2)) {
        // The list form: (string region_name, vector pos, list options),
        // none of the three read by the pin's body. The empty block is the
        // marker's own shape; the arguments stay on the stack.
        scene_invoke(L, FERROAN_SCENE_MAP_BEACON_REGION, args);
        // The pin's ScriptSleep(1000) (10550), through the engine's own
        // sleep the llSleep binding writes: one second on the only path the
        // body has.
        Script *script = Script::fromLuaState(L);
        if (script != nullptr) {
            script->setSleep(script->getSleep() + 1.0f);
            // The trampoline's sleep is one the host glue wrote for
            // the script: the drive marks it and serves it as the
            // script's park, and drops an unmarked sleep as the
            // engine's (Q630a).
            mark_host_sleep(script);
        }
        return 0;
    }
    luaL_error(
        L,
        "llMapBeacon takes an agent, a text and a colour, or a region name, a position and a list"
    );
    return 0;
}