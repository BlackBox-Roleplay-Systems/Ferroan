// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llHTTPRequest (Q372, the P4.F3.8 row): the url, the parameter list and the
// body, in the LSL signature's order (`key llHTTPRequest( string url, list
// parameters, string body )`, builtins.txt 242 at the pinned slua;
// LSLSystemAPI.cs 15049 at Pin10 7dbaf74dd6), and a key answer — the
// request id's text. The pin's shim entry is inline (`Shim_llHTTPRequest`,
// SyscallShim.cs 4177-4187: the three operands read, the body called, the
// string answer pushed as a key), and the body is the row's dense part: the
// queue-pressure sleep, the module's throttle buckets, the outbound filter's
// refusal, the option loop with its four refusal texts and the custom-header
// rules, the eight-header cap, the 253-character cut, the simulator's own
// nine headers, and the plugin's in-flight caps (`HttpRequest.cs`
// 179-194). The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs runs the pin's body through the installed
// HttpRequestDoor over the region's ScriptHttp module, and every refusal's
// pause and shout rides the answer as Q375's notecard reads ride
// SceneAnswer::ValueDelayed — the ShoutError form prefixed and cut to the
// chat's 1024 bytes, the YEngineError form unprefixed and cut to 1023 UTF-16
// units (LSLSystemAPI.cs 658-663, 15212-15220) — and the trampoline pushes
// the key answer as it stands: the request id's text, the all-zeros text on
// a refusal that returns NULL_KEY, and the empty text on the four refusals
// the pin answers `string.Empty` (15072, 15079, 15101, 15133, 15139,
// 15157), which the engine's string-to-key cast makes the empty-text key
// (llsl.cpp 410-412 and 1251: "(key)\"\" is distinct from NULL_KEY in LSL").
// The completed request's delivery is the `http_response` head (Q372's pump
// in the frame posts it to the prim's scripts); the event carries the
// always-empty metadata list the pin's own comment leaves unimplemented
// (HttpRequest.cs 94-100).
//
// The list argument crosses through the scene arena's charged walk
// (`scene_list`, Q432c) and the two text arguments through the text reader,
// the slots counted per kind: the list takes slot 0 and the texts slots 0
// and 1, as `llGetObjectDetails`'s key and list do. The arena stays alive
// through the call and is freed after it, the shape every list-carrying
// trampoline takes.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_list,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=37200 name=HTTP_REQUEST args=sls result=key lsl=HTTPRequest cfn=ll_http_request tables=ll scene=write

int ll_http_request(lua_State *L) {
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    // The url: the pin's `ConvToString(p0)` argument (SyscallShim.cs
    // 4181), a string the VM holds; the reader bounds it by the engine's own
    // memory account and the chunk cap here, and the bytes stay rooted on
    // the stack for the call.
    size_t url_len = 0;
    args.text[0] = pure_string(L, 1, &url_len);
    args.text_len[0] = url_len;
    args.text_count = 1;
    // The parameters: the pin's `ConvToLSLList(p1)` (4180), the list every
    // option loop reads. The charged walk bounds the entries, the nesting
    // and the text under `script.scene-list-bytes` and refuses past them.
    scene_list(L, 2, args, 0, *arena);
    // The body: the pin's `ConvToString(p2)` (4179), the request's body text
    // the module caps at the body-length bound before it copies.
    size_t body_len = 0;
    args.text[1] = pure_string(L, 3, &body_len);
    args.text_len[1] = body_len;
    args.text_count = 2;
    int result = scene_invoke(L, FERROAN_SCENE_HTTP_REQUEST, args);
    scene_arena_free(arena);
    return result;
}