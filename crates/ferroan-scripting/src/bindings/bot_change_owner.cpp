// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// botChangeOwner (Q549, P4.G26.1): two keys in, nothing out, and a shout. The
// pin declares `void botChangeOwner(string botID, string newOwnerID)`
// (`ISystemAPI.cs` 852 at Pin10 7dbaf74dd6) and the compiler table declares
// `void botChangeOwner(key, key)` (`Defaults.cs` 3199-3205, TableIndex 453).
// The body is one line (`LSLSystemAPI.cs` 18637):
// `NotImplemented("botChangeOwner")` — "NotImplemented in Halcyon - kept as
// no-op" — which is `ScriptShoutError("Command not implemented:
// botChangeOwner")` (278 over 269-273): `ShoutError` (658-663) speaks
// `Script error: Command not implemented: botChangeOwner` on DEBUG_CHANNEL,
// then `ChatSleep` (258-261), the 15 ms the engine's chat throttle leaves.
// Neither argument is read and no `SysReturn` follows: the call answers void.
//
// This is the one name of the row whose pinned behaviour is the refusal text,
// and the refusal is the same text the shim's unported placeholder speaks for
// an unbound name (executor.cpp's `ossl_unported`): the binding makes it the
// frame's answer rather than the placeholder's, on the pin's `ShoutError`
// path, with the pin's own cut. The 15 ms `ChatSleep` is the frame handler's to
// carry, as `notecard_chat_throttle` reads it: the pin's wrapper is a
// `ScriptShoutError` (278 over 269-273), and the handlers whose pin wrapper is
// that one carry the pause while the plain `ShoutError` ones carry none. The
// recording's config turns the throttle off, as the oracle's own does, so its
// `change-owner` section carries no wake.
//
// Both keys cross through the scene key reader into this trampoline's own
// buffers, alive through the call: a key object answers its text — the
// compact bytes formatted as the engine's key-to-string cast writes them, a
// string or LSL-mode key as they are — and the reader bounds each text before
// the block copies it (`script.scene-key-bytes`). The marker is `read`: the
// call reads no scene state and changes none, and the kind is the marker's
// documentation only.
//
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_bot_identity.rs runs the shout. The
// marker is on the `bot` table under the full name the patched compiler
// imports (Q548, D167); none of the pin's 58 `bot*` bodies calls `OsslCheck`
// (LSLSystemAPI.cs 18558-22470), so the marker carries no gate key and the
// generated arm runs no master-switch test.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding.

// ferroan-binding id=54906 name=BOT_CHANGE_OWNER args=kk result=void lsl=botChangeOwner cfn=bot_change_owner tables=bot scene=read

int bot_change_owner(lua_State *L) {
    FerroanSceneArgs args{};
    size_t bot_len = 0;
    size_t new_owner_len = 0;
    // The two keys ride the scene key reader into this trampoline's own
    // buffers, alive through the call. The body reads neither (18637), and
    // the keys cross so the marker's count check passes, the shape
    // os_owner_save_appearance.cpp's unread `includeHuds` rides.
    char bot_text[FERROAN_SCENE_KEY_BYTES + 1];
    char new_owner_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &bot_len, bot_text, sizeof(bot_text));
    args.text_len[0] = bot_len;
    args.text[1] = scene_key(L, 2, &new_owner_len, new_owner_text, sizeof(new_owner_text));
    args.text_len[1] = new_owner_len;
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_BOT_CHANGE_OWNER, args);
}