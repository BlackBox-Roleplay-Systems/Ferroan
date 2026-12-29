// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llWhisper (Q364, the P4.F3.1 whisper/say/shout row): an integer channel and
// a string message, no answer. The pin's body is `LSLSystemAPI.cs` 1557-1561
// at Pin10 7dbaf74dd6: `CapChatBytes` cuts the text to 1024 UTF-8 bytes
// dropping a character the cut would split (1572-1581), `HostSimChat` speaks
// it as `ChatTypeEnum.Whisper` through `Scene.SimChat` with `fromAgent` false
// (670-683), and `ChatSleep` adds the 15 ms chat throttle pause (257-260).
// The cut, the delivery and the pause are the frame's and the region's, not
// this file's: the frame thread answers this call (D39), and the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's cut and hands the chat to
// the installed scene-chat sink, which reaches the viewers on channel 0 and
// the script listens on every channel. The 15 ms `ChatSleep` is the P4.19o
// recording and P4.23 (Q275) carries it now, on the answer the handler gives;
// this trampoline still carries no pause of its own.
//
// The message crosses the boundary as the engine holds it, and the conversion
// to the pin's encoding is the frame's. The pin's `CapUtf8Bytes` UTF-8-encodes
// the one .NET string its VM holds (`Encoding.UTF8.GetBytes`,
// `LSLSystemAPI.cs` 1577 at Pin10) before `CapChatBytes` 1570 cuts it and
// `HostSimChat` speaks it, so a supplementary character travels as its four
// bytes and an unpaired UTF-16 unit as U+FFFD's three; the engine hands an
// unpaired unit over as its three-byte UTF-8-style encoding
// `ED [A0-BF] [80-BF]`, and a high surrogate followed by a low one as the two
// units' encodings side by side. `scene_chat` in
// crates/ferroan-scene/src/frame.rs runs `ferroan_scripting::strict_utf8_text`
// — the Rust form of the `strict_utf8_text` above the include site here — over
// these two arguments and over no other scene string, before its lossy read.
// The conversion is not run in this file because a block this frame owns would
// be alive at the closure push at the head of `scene_invoke`, which that
// function documents as a longjmp crossing nothing its caller owns; the hash
// family ends every string scope before it pushes for the same reason.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and a
// scene binding's row edits no shared Rust file at all: the answer is the
// frame's handler.

// ferroan-binding id=36400 name=WHISPER args=is result=void lsl=Whisper cfn=ll_whisper tables=ll scene=write

int ll_whisper(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    size_t msg_len = 0;
    args.text[0] = pure_string(L, 2, &msg_len);
    args.text_len[0] = msg_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_WHISPER, args);
}