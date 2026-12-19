// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llMapDestination (Q367, P4.F3.4): a string and two vectors, no answer.
// The pin's signature is `void llMapDestination(string simname, vector pos,
// vector look_at)` (InWorldz.Phlox/Types/Defaults.cs 2169-2174 at Pin10
// 7dbaf74dd6, TableIndex 306); the body is `LSLSystemAPI.cs` 17500-17537:
// the touching avatar comes from the running event's detect record —
// `m_thisScript?.ScriptState?.GetDetectVariables(0)` (17505), which answers
// null outside an event or past the array's end (VM/RuntimeState.cs
// 540-549) — and a parse that fails leaves the target at the zero key; with
// no detect record an attached prim targets its wearer (`m_host.ParentGroup
// .IsAttachment` -> `m_host.OwnerID`, 17510-17514); a non-zero
// target with a presence takes
// `avatar.ControllingClient.SendScriptTeleportRequest(m_host.Name, simname,
// pos, 0)` (17519-17526; IClientAPI.cs 1426, the overload whose comment is
// "lookat does nothing" — the body drops `look_at`), and a
// `NullReferenceException` from that call is swallowed (17528-17533, the
// port source's packet-construction bug the pin guards).
// `ScriptSleep(1000)` runs unconditionally (17537).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the session's running detect
// array through the same `SharedRuntime` publication the ten `llDetected*`
// handlers answer from (frame.rs `running_detect`, Q494) — the array the
// object event's delivery publishes while the script thread is blocked
// inside the call — and the part's attachment fact through its pose, then
// hands the send to the installed [`DialogDoor`](ferroan_scene::dialog::DialogDoor).
// Nothing installs one in this row: the viewer packets are P4.F3.4a
// (Q368), so a shipped region runs the pin's no-send case — the gate passes,
// nothing leaves, and the second still rides — and the recording's sections
// are that gate proved with a spy door. The pin's swallowed
// `NullReferenceException` guards a packet bug in its own client view; the
// door carries no such fault, and a refusal from one is Ferroan's own bound
// answered the frame's established way (Q369's `llInstantMessage`).
//
// The sleep is the trampoline's and not the handler's, as
// `llCloseRemoteDataChannel`'s is: the pin's `ScriptSleep(1000)` is the
// body's last statement and runs on every path, and a frame refusal never
// returns here — it stops the script — so the sleep belongs to the paths
// the pin survives, which are all of them. The recording carries the wake
// as 1000 ms on all three sections, which is what tells a handler that
// sleeps after the send, or only on the send, from this one.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_vector,
// pure_string, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=36703 name=MAP_DESTINATION args=svv result=void lsl=MapDestination cfn=ll_map_destination tables=ll scene=write

int ll_map_destination(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    const uint8_t *simname = pure_string(L, 1, &len);
    args.text[0] = simname;
    args.text_len[0] = len;
    args.text_count = 1;
    // The position rides and the look-at rides with it: the pin's body
    // drops the third argument (17526's call takes four fields and no
    // look-at), and the handler reads the first vector slot only.
    scene_vector(L, 2, args, 0);
    scene_vector(L, 3, args, 1);
    scene_invoke(L, FERROAN_SCENE_MAP_DESTINATION, args);
    // The pin's ScriptSleep(1000) (17537), through the engine's own sleep
    // the llSleep binding writes: one second on every path the body
    // survives.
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