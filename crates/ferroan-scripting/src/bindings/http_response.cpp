// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llHTTPResponse (Q844b, P4.33b): the answer a script gives an inbound URL
// request. The pin's declaration is
// `llHTTPResponse(key request_id, integer status, string body)` (funcs.txt
// 347 at Pin10 7dbaf74dd6) and its body is `LSLSystemAPI.llHTTPResponse`
// (LSLSystemAPI.cs 15337-15344): a null module returns, an id that does not
// parse as a UUID returns, and the rest hands `HttpResponse(reqID, status,
// body ?? string.Empty)` to the URL module (`UrlModule.HttpResponse`,
// UrlModule.cs 393-434). The shim is inline
// (`SyscallShim.Shim_llHTTPResponse`, 4429-4437), so the module runs on the
// script thread inside the call and the answer is void.
//
// `scene=write` because the call changes the module's stored request: it sets
// the response code and body (UrlModule.cs 420-421) and the `responseSent`
// flag a second call's own test at 403 reads to refuse itself. The frame
// thread answers (D39) and the handler runs the pin's rule over the region's
// module; the trampoline below is a fragment of the shim's one translation
// unit, included by the generated ferroan_bindings.inc at the register_scene
// site in executor.cpp, where FerroanSceneArgs, scene_key, scene_text,
// scene_int and
// the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding.

// ferroan-binding id=84400 name=HTTP_RESPONSE args=kis result=void lsl=HTTPResponse cfn=ll_http_response tables=ll scene=write

int ll_http_response(lua_State *L) {
    FerroanSceneArgs args{};
    // The request id is the engine's `key` parameter and the pin parses it as
    // a UUID, so the trampoline renders the key's text and the handler parses
    // that; the buffer holds the rendered UUID, alive through the call, and
    // the cap stops a longer text before the bridge copies it.
    char request_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t request_len = 0;
    args.text[0] = scene_key(L, 1, &request_len, request_text, sizeof(request_text));
    args.text_len[0] = request_len;
    args.text_count = 1;
    scene_int(L, 2, args, 0);
    scene_text(L, 3, args, 1);
    return scene_invoke(L, FERROAN_SCENE_HTTP_RESPONSE, args);
}