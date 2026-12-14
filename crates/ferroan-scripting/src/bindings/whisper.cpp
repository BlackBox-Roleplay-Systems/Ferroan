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
// recording and its implementation is P4.23 (Q275), so this call carries no
// pause here.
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