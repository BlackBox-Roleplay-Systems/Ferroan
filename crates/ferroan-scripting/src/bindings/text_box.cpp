// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llTextBox (Q367, P4.F3.4): a key, a string and an integer, no answer. The
// pin's signature is `void llTextBox(key avatar, string message, integer
// chat_channel)` (InWorldz.Phlox/Types/Defaults.cs 2351-2356 at Pin10
// 7dbaf74dd6, TableIndex 332); the body is `LSLSystemAPI.cs` 1777-1788: the
// dialog module lookup first — a missing `IDialogModule` returns with no
// sleep and no shout, before the key is even read (1779-1780) — then a key
// `UUID.TryParse` refuses shouts `LSL Runtime Error: First parameter to
// llDialog needs to be a key` and returns (1782; the text names
// `llDialog`, Halcyon's own wording, the plan's question 5), the zero key
// sends nothing and takes `ScriptSleep(1000)` (1784), a message over 1024
// characters is cut to 1024 (1785), and the send is
// `dm.SendTextBoxToUser(av, message, chat_channel, m_host.Name,
// m_host.UUID, m_host.OwnerID)` (IDialogModule.cs 201-202's six-argument
// overload) with `ScriptSleep(1000)` after it (1786-1787).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs those rules in the pin's order and
// hands the send to the installed
// [`DialogDoor`](ferroan_scene::dialog::DialogDoor), which is the region's
// dialog module once a row mounts one. Nothing installs one in this row:
// the viewer packets are P4.F3.4a (Q368), so a shipped region runs the
// pin's null-module case — the first return, on every call — and the
// recording's no-module section is that case, not a test stance.
//
// The second is the handler's and not the trampoline's, unlike
// `llInstantMessage`'s and `llCloseRemoteDataChannel`'s: the pin's sleep is
// conditional here — the no-module and bad-key paths take none, the zero
// key and the send take 1000 — so it rides the answer's
// [`SceneAnswer::ValueDelayed`](ferroan_scripting::scene::SceneAnswer)
// pause, the shape Q375's notecard reads carry, and the engine sets the
// sleep the way the answer path sets it (executor.cpp `scene_answer_pause`).
// The message crosses the boundary as the engine holds it and the cut
// runs over the pin's own encoding in the handler: `message.Length` counts
// UTF-16 code units and `Substring(0, 1024)` cuts at units, so the handler
// converts with `strict_utf8_text` (the Q364 conversion, over this argument
// and no other scene string) and cuts at 1024 units, the shape the pin's
// .NET string takes.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// pure_string, pure_int, scene_invoke and the FERROAN_SCENE_* enum sit
// above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared
// file lists this binding, and a scene binding's row edits no shared Rust
// file at all: the answer is the frame's handler.

// ferroan-binding id=36701 name=TEXT_BOX args=ksi result=void lsl=TextBox cfn=ll_text_box tables=ll scene=write

int ll_text_box(lua_State *L) {
    FerroanSceneArgs args{};
    size_t len = 0;
    // The avatar rides the scene key reader into this trampoline's own
    // buffer, alive through the call: a key object answers its text — the
    // compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is. The pin's body parses it
    // itself (1782), so the text crosses whole and the handler runs the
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
    args.text_count = 2;
    args.ints[0] = pure_int(L, 3);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_TEXT_BOX, args);
}