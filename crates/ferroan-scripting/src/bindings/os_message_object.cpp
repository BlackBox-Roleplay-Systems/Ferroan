// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osMessageObject (Q371, P4.F3.7): a key and a string, no answer. The
// compiler table declares it `void osMessageObject( key objectUUID, string
// message )` (ossl-builtins.txt 275, generated from the pin's Defaults.cs),
// so the target rides the scene key reader as its text and the message the
// text reader as it is. The pin's body is `LSLSystemAPI.cs` 13047-13058 at
// Pin10 7dbaf74dd6 (OSSL_Api.cs:2099-2124, threat Low): the
// `OsslCheck(TlLow, "osMessageObject")` gate first — the shipped `Allow_`
// line is the estate form at osslDefaultEnable.ini 122, and the frame handler
// runs the pin's full check, a denial stopping the script with the pin's
// thrown text — then a key `UUID.TryParse` refuses shouts `osMessageObject()
// cannot send messages to objects with invalid UUIDs` and returns (13050), a
// missing object shouts the not-found line naming the parsed key and returns
// (13052); `ShoutError` does not sleep, so the script goes on through both.
// A found prim gets `PostObjectEvent` (PhloxEngine.cs 1968-2016) with
// `dataserver`, the sender prim's key and the message, the empty detect
// array — on that prim only; it is not a link message (13053-13057).
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_link_object_message.rs runs the gate,
// the two refusals as the call's own shout (the `SceneAnswer` shout the pin's
// `ShoutError` runs inside the call) and the post, through the script thread's
// `post_dataserver` — the never-wait post Q375's notecard fan-out rides, and
// the same walk `TerrainFrame::post_link_message`'s makes: every LSL item of
// the targeted prim, in stored order, unmarked as the pin's
// `PostObjectEvent` path posts it.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// pure_string and scene_invoke sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// `ossl` table's arm runs the master-switch test the marker's table names
// (the pin's `OsslCheck` gate at the top of the body) before the block is
// decoded, as the generated dispatch does for every `ossl` scene marker; the
// Low threat test and the `Allow_` line ride with the handler.

// ferroan-binding id=37101 name=MESSAGE_OBJECT args=ks result=void lsl=osMessageObject cfn=os_message_object tables=ossl scene=write

int os_message_object(lua_State *L) {
    FerroanSceneArgs args{};
    // The target rides the scene key reader into this trampoline's own
    // buffer, alive through the call: a key object answers its text — the
    // compact bytes formatted as the engine's key-to-string cast writes
    // them, a string or LSL-mode key as it is. The pin's body takes the
    // argument as a `string` and parses it itself (13050), so the text
    // crosses whole and the handler runs the parse.
    char object_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t object_len = 0;
    args.text[0] = scene_key(L, 1, &object_len, object_text, sizeof(object_text));
    args.text_len[0] = object_len;
    // The message keeps the wire's own length; the text reader's bound is the
    // chunk bound every script-supplied text already answers to.
    size_t message_len = 0;
    args.text[1] = pure_string(L, 2, &message_len);
    args.text_len[1] = message_len;
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_MESSAGE_OBJECT, args);
}