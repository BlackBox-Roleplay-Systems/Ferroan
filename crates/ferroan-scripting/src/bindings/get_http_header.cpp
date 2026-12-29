// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetHTTPHeader (Q844b, P4.33b): one header of an inbound URL request. The
// pin's declaration is `string llGetHTTPHeader(key request_id, string header)`
// (funcs.txt 348 at Pin10 7dbaf74dd6) and its body is
// `LSLSystemAPI.llGetHTTPHeader` (LSLSystemAPI.cs 15346-15352): a null module
// answers the empty text, an id that does not parse as a UUID answers the
// empty text, and the rest answers `urlMod.GetHttpHeader(reqID, header) ??
// string.Empty` (`UrlModule.GetHttpHeader`, UrlModule.cs 436-451). The shim is
// inline (`SyscallShim.Shim_llGetHTTPHeader`, 4439-4447), so the module runs on
// the script thread inside the call.
//
// `scene=read`: the call reads the module's stored request and changes
// nothing, so it is the frame's read side and not its write side (D39). The
// read has a case quirk the recording has to tell apart. The module stores
// each request header under the name the request sent
// (`UrlModule.HttpRequestHandler`, UrlModule.cs 751-757:
// `requestData.headers[name] = headers[i]`), and the lookup lowercases the
// name it was asked for (442: `header.ToLowerInvariant()`), so a request that
// sent `Content-Type` is unreadable under either spelling and answers the
// empty text like a header that was never sent, while one that sent
// `content-type` reads back under both. The recording holds one case of each,
// and its `ct` and `ct-sent` lines are the four answers. The handler
// reproduces the lookup, not the storage.
//
// The trampoline is a fragment of the shim's one translation unit, included by
// the generated ferroan_bindings.inc at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_key, scene_text and
// scene_invoke sit above. build.rs scans this directory and generates the
// enum, the registration and the Rust dispatch from the marker below, so no
// shared file lists this binding.

// ferroan-binding id=84401 name=GET_HTTP_HEADER args=ks result=text lsl=GetHTTPHeader cfn=ll_get_http_header tables=ll scene=read

int ll_get_http_header(lua_State *L) {
    FerroanSceneArgs args{};
    char request_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t request_len = 0;
    args.text[0] = scene_key(L, 1, &request_len, request_text, sizeof(request_text));
    args.text_len[0] = request_len;
    args.text_count = 1;
    scene_text(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_GET_HTTP_HEADER, args);
}