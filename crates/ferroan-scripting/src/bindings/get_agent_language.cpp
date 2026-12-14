// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAgentLanguage (Q483, P4.G9.9 Agent information): one key, a text
// answer that is always empty. The pin's body is
// `llGetAgentLanguage(string avatar)` (LSLSystemAPI.cs 4252-4259 at Pin10
// 7dbaf74dd6), and every path through it answers `string.Empty`: an id that
// does not parse, a presence the region does not hold or holds as a child,
// and the presence's own success path — the body's comment reads "This tree
// doesn't expose AgentPreferences — return empty (caller must handle)". The
// grammar declares the parameter `key` (funcs.txt 335) even though the C#
// body takes a string, so a script's key argument crosses the desugared
// `(key)` cast. Ferroan carries no agent preferences either, so the frame
// handler answers the empty text on every path; docs/found/Q483.md records
// that the pin's own success path is empty, so the recording cannot tell the
// branches apart.
//
// The key argument rides `scene_key`'s buffer form (no arena: one key, no
// list), as the row's other key bindings do. The frame thread answers this
// call (D39): the handler in crates/ferroan-scene/src/frame.rs runs the
// pin's rule.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=48302 name=GET_AGENT_LANGUAGE args=k result=text lsl=GetAgentLanguage cfn=ll_get_agent_language tables=ll scene=read

int ll_get_agent_language(lua_State *L) {
    FerroanSceneArgs args{};
    size_t agent_len = 0;
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_AGENT_LANGUAGE, args);
}