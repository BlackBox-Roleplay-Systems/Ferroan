// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAgentInfo (Q483, P4.G9.9 Agent information): one key, an integer
// answer — the flag word the pin assembles from the presence. The pin's body
// is `llGetAgentInfo(string id)` (LSLSystemAPI.cs 4188-4251 at Pin10
// 7dbaf74dd6): an id that does not parse, a presence the region does not
// hold or holds as a child answers 0, and otherwise the flags are the
// always-run and attachment bits, the typing bit from the viewer's state
// byte, the busy bit from the animator's BUSY animation, the crouching and
// walking bits from the movement animation, the sitting bits from the
// implicit ground-sit default or a seat on an object, and the flying and
// in-air bits from the flight state or the physics actor's collision.
//
// Two of the pin's control-flag tests carry literals that disagree with the
// enum its own comment names: `0x00400000` beside a comment claiming
// AGENT_CONTROL_AWAY (the enum's AWAY is 0x08000000; 0x00400000 is
// NUDGE_LEFT_NEG) and `0x00020000` beside a comment claiming
// AGENT_CONTROL_MOUSELOOK (the enum's MOUSELOOK is 0x00040000; 0x00020000 is
// SIT_ON_GROUND). The frame handler reads the pin's literals, not the enum's
// values, so a viewer's real control word answers what the pin answers for
// the same word; docs/found/Q483.md records the measurement and
// TRANQUILLITY_BUGS.md the divergence.
//
// The key argument rides `scene_key`'s buffer form (no arena: one key, no
// list): a key object answers its text — the compact bytes formatted as the
// engine's key-to-string cast writes them — and a string argument crosses the
// desugared `(key)` cast and answers as the text it carries. The frame thread
// answers this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// runs the pin's rule against the presence, and the flag constants and their
// values live there beside the handler.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48300 name=GET_AGENT_INFO args=k result=int lsl=GetAgentInfo cfn=ll_get_agent_info tables=ll scene=read

int ll_get_agent_info(lua_State *L) {
    FerroanSceneArgs args{};
    size_t agent_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are.
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_AGENT_INFO, args);
}