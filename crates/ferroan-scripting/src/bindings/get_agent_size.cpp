// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAgentSize (Q483, P4.G9.9 Agent information): one key, a vector
// answer. The pin's body is `llGetAgentSize(string id)`
// (LSLSystemAPI.cs 4261-4268 at Pin10 7dbaf74dd6): an id that does not
// parse, a presence the region does not hold or holds as a child answers
// Vector3.Zero, and otherwise the fixed footprint `<0.45, 0.6, h>` where h
// is the presence's appearance height, `1.8` when the appearance is null.
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs reads the look's height the same way.
//
// The key argument rides `scene_key`'s buffer form (no arena: one key, no
// list): a key object answers its text — the compact bytes formatted as the
// engine's key-to-string cast writes them — and a string argument crosses the
// desugared `(key)` cast and answers as the text it carries.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48301 name=GET_AGENT_SIZE args=k result=vector lsl=GetAgentSize cfn=ll_get_agent_size tables=ll scene=read

int ll_get_agent_size(lua_State *L) {
    FerroanSceneArgs args{};
    size_t agent_len = 0;
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_AGENT_SIZE, args);
}