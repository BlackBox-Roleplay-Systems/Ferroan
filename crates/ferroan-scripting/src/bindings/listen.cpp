// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llListen (Q366, P4.F3.3): an integer channel, a name, a key and a message,
// and the handle the registration got. The pin's body
// (LSLSystemAPI.cs 5324-5330 at Pin10 7dbaf74dd6) parses the key filter and
// hands the registration to the engine's listen manager: `UUID.TryParse(id,
// out filterKey)` with `filterKey` already `UUID.Zero`, so a key that does not
// parse leaves the zero key, which is the wildcard (5327-5328); a null
// listen manager answers -1 with the stub log and no shout (5326); and
// `AddSavedListen` (5337-5353) calls `PhloxListenManager.Add` with bitfield 0
// and keeps the returned record on the script state when the handle is
// positive. The engine declares the call `integer llListen( integer channel,
// string name, key id, string msg )` (builtins.txt 298), so the key crosses as
// text through the scene reader and the manager does the parse.
//
// Ferroan's frame thread answers the call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_listen.rs owns the region's
// `ListenManager`, which
// the pin's script API reaches as `m_ScriptEngine.ListenManager`, and it is
// the handler that parses the key and takes the handle `Add` gives. The saved
// record is P4.13c (Q249) — Ferroan holds no `RuntimeState.ActiveListens`
// store yet — so the manager's own state is what a control or a removal reads.
// The key argument is a `k` because the engine declares it a key and the
// reader bounds it at `script.scene-key-bytes`; the text itself crosses as the
// engine gives it, so a key that does not parse reaches the handler as text
// and the handler leaves the zero key, as the pin's `TryParse` does.
//
// This binding replaces the P4.6 (Q240) placeholder `ll.Listen`, which counted
// the session's handles and answered them so `timers.lsl` could run before the
// manager existed (docs/found/Q240.md 8 names Q366 as the row that owns the
// `llListen` route). The placeholder is retired with this file: the counter
// handed out 1, 2, 3 in call order and never refused, so it would have
// answered a 65th handle where the shipped cap refuses, and the region-start
// environment registered it after `register_scene` and would have kept it over
// this entry.
//
// The session's live listen count (Q245's `SessionState.listens`) is fed by
// the answer this binding got, not by the call: P4.6's counting seam handed
// out a handle per call and never refused, and Q366 retired it, so the count
// now reads the registrations the region frame's manager answered. A positive
// handle is one the script holds and the -1 a cap, a text bound or a refused
// pattern answers counts for nothing; `scene_invoke` returns 1 only for the
// integer this marker names, so the read below is that status' value and
// nothing else. `ferroan_session_listen_armed` is defined below this include
// site in executor.cpp, after `StartRecord`, and the signature is its own.
void ferroan_session_listen_armed(lua_State *L);

// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding. Q366's id block is 36600-36699.

// ferroan-binding id=36600 name=LISTEN args=isks result=int lsl=Listen cfn=ll_listen tables=ll scene=write

int ll_listen(lua_State *L) {
    FerroanSceneArgs args{};
    // The LSL order is channel, name, id, msg: the integer takes the first
    // slot and the three text and key arguments take the text slots in that
    // order, as the generated arm's count check reads them.
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    size_t len = 0;
    const uint8_t *name = pure_string(L, 2, &len);
    args.text[0] = name;
    args.text_len[0] = len;
    args.text_count = 1;
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *id = scene_key(L, 3, &len, id_text, sizeof(id_text));
    args.text[1] = id;
    args.text_len[1] = len;
    args.text_count = 2;
    const uint8_t *msg = pure_string(L, 4, &len);
    args.text[2] = msg;
    args.text_len[2] = len;
    args.text_count = 3;
    int pushed = scene_invoke(L, FERROAN_SCENE_LISTEN, args);
    if (pushed == 1 && lua_tonumberx(L, -1, nullptr) > 0.0) {
        ferroan_session_listen_armed(L);
    }
    return pushed;
}