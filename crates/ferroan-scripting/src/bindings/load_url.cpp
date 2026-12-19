// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llLoadURL (Q367, P4.F3.4): a key and two strings, no answer. The pin's
// signature is `void llLoadURL(key avatar_id, string message, string url)`
// (InWorldz.Phlox/Types/Defaults.cs 2085-2090 at Pin10 7dbaf74dd6,
// TableIndex 294); the body is `LSLSystemAPI.cs` 17539-17547: the dialog
// module lookup and the key parse gate the send only — `IDialogModule`
// present and `avatar_id` parsing, then
// `dm.SendUrlToUser(avatar, m_host.Name, m_host.UUID, m_host.OwnerID,
// false, message, url)` (IDialogModule.cs 165-166, the body's `false` the
// `groupOwned` flag) — and `ScriptSleep(100)` runs on every path, the
// missing module and the bad key alike (17547).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those two gates and hands the send
// to the installed [`DialogDoor`](ferroan_scene::dialog::DialogDoor), which
// is the region's dialog module once a row mounts one. Nothing installs one
// in this row: the viewer packets are P4.F3.4a (Q368), so a shipped region
// runs the pin's null-module case on every call — no send, and the tenth of
// a second all the same — and the recording's no-module section is that
// case, not a test stance.
//
// The sleep is the trampoline's and not the handler's, as
// `llInstantMessage`'s and `llCloseRemoteDataChannel`'s are: the pin's
// `ScriptSleep(100)` is the body's last statement and runs on every path
// the body survives, and a frame refusal never returns here — it stops the
// script — so the sleep belongs to the paths the pin survives, which are
// all of them. The engine's own sleep is what the llSleep binding writes:
// the drive reads it at the slice boundary and parks the session, and the
// recording carries the wake as 100 ms on all three sections, which is what
// tells a handler that sleeps after the send, or only on the send, from
// this one.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// pure_string, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration
// and the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file at all: the
// answer is the frame's handler.

// ferroan-binding id=36702 name=LOAD_URL args=kss result=void lsl=LoadURL cfn=ll_load_url tables=ll scene=write

int ll_load_url(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    // The avatar rides the scene key reader into this trampoline's own
    // buffer, alive through the call: a key object answers its text — the
    // compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is. The pin's body parses it
    // itself (17542), so the text crosses whole and the handler runs the
    // parse.
    char avatar_text[FERROAN_SCENE_KEY_BYTES + 1];
    const uint8_t *avatar = scene_key(L, 1, &len, avatar_text, sizeof(avatar_text));
    args.text[0] = avatar;
    args.text_len[0] = len;
    args.text_count = 1;
    size_t message_len = 0;
    const uint8_t *message = pure_string(L, 2, &message_len);
    args.text[1] = message;
    args.text_len[1] = message_len;
    size_t url_len = 0;
    const uint8_t *url = pure_string(L, 3, &url_len);
    args.text[2] = url;
    args.text_len[2] = url_len;
    args.text_count = 3;
    scene_invoke(L, FERROAN_SCENE_LOAD_URL, args);
    // The pin's ScriptSleep(100) (17547), through the engine's own sleep
    // the llSleep binding writes: a tenth of a second on every path the
    // body survives.
    Script *script = Script::fromLuaState(L);
    if (script != nullptr) {
        script->setSleep(script->getSleep() + 0.1f);
        // The trampoline's sleep is one the host glue wrote for
        // the script: the drive marks it and serves it as the
        // script's park, and drops an unmarked sleep as the
        // engine's (Q630a).
        mark_host_sleep(script);
    }
    return 0;
}