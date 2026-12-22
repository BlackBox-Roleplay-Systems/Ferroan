// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestPermissions (Q809, P4.12a): a key and an integer, and no answer.
// The pin's body is `LSLSystemAPI.cs` 3324-3403 at Pin10 7dbaf74dd6, and the
// engine's own signature is the shim's `void llRequestPermissions( key agent,
// integer permissions )` (`builtins.txt` 366; the Phlox compiler's table
// agrees, `Source/InWorldz.Phlox/grammar/FuncProtoDefs.txt` 954-959 and
// `funcs.txt` 137). Every branch of it is the region's: the granter's
// presence and child-agent check, the zero-agent and zero-mask lifecycle, the
// request-time revoke of the take-controls permission, the implicit grants of
// a sitter and an attachment wearer, and the question the granter's viewer
// answers (`LLClientView.SendScriptQuestion` 12481-12499, the answer coming
// back through `HandleScriptAnswerYes` 10121-10125 into
// `handleScriptAnswer` 3301-3322). The frame thread answers this call (D39:
// it owns the scene state and the presence), and the handler in
// `crates/ferroan-scene/src/frame/scene_permissions.rs` runs the pin's order
// against the stored part, the presence and the script thread, writing the
// grant on the item in the one place `PermsChange` (3201-3221) writes it.
//
// The session's own trampoline for the same pin body is
// `ll_request_permissions_perm` in this file's executor.cpp (P4.12's
// recording session, `populate_perms`), which carries the suffix so the
// production binding takes the unsuffixed name — the convention Q475's
// `llTakeControls` established (docs/found/Q475.md, 18 December 2026).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, pure_int, scene_key, scene_invoke and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row edits
// no shared Rust file at all: the answer is the frame's handler. The id
// carries Q809's block, 80900.

// ferroan-binding id=80900 name=REQUEST_PERMISSIONS args=ki result=void lsl=RequestPermissions cfn=ll_request_permissions tables=ll scene=write

int ll_request_permissions(lua_State *L) {
    FerroanSceneArgs args{};
    size_t agent_len = 0;
    // The agent rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are — and the pin's own first test is
    // `UUID.TryParse(agent, out agentID)` (3326), which the frame runs on the
    // text the reader answers.
    char agent_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &agent_len, agent_text, sizeof(agent_text));
    args.text_len[0] = agent_len;
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_REQUEST_PERMISSIONS, args);
}