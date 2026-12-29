// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetContentType (Q844b, P4.33b): the content type a script answers an
// inbound URL request with. The pin's declaration is
// `llSetContentType(key request_id, integer content_type)` (funcs.txt 408 at
// Pin10 7dbaf74dd6) and its body is `LSLSystemAPI.llSetContentType`
// (LSLSystemAPI.cs 15354-15374): a null module returns, an id that does not
// parse as a UUID or that is the zero UUID returns, and the rest maps the
// constant to its mime string with a `switch` whose default arm is
// `text/plain` — `CONTENT_TYPE_TEXT` (0) and every constant the switch does
// not name — stores it with `UrlModule.HttpContentType` (UrlModule.cs
// 378-391), and then, for `CONTENT_TYPE_HTML` only and only when
// `IsFromOwnersViewerInRegion` (15381-15391) says the request came from the
// owner's own viewer in this region, stores `text/html` over it.
//
// Two stores on the HTML path, not one: the first is the `text/plain` the
// default arm produced and the second is the override, so a request that
// fails the owner check keeps `text/plain` and a body answered under it goes
// through the module's MSIE wrapping (`UrlModule.HttpResponse`, 407-415)
// where a passing check's `text/html` does not. The recording tells the two
// apart by the body the module stored, which is what
// `llHTTPResponse` then answers.
//
// `scene=write` because the call changes the module's stored request. The
// owner check reads the scene — the region's presence for the host part's
// group owner, whether it is a child or deleted, and the viewer's own circuit
// address Q374a carries (`crates/ferroan-scene/src/frame/inbound.rs`,
// `Avatar.viewer_address`) — so the frame thread answers it (D39) and not the
// script thread.
//
// The trampoline is a fragment of the shim's one translation unit, included by
// the generated ferroan_bindings.inc at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_key, scene_int and scene_invoke
// sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding.

// ferroan-binding id=84402 name=SET_CONTENT_TYPE args=ki result=void lsl=SetContentType cfn=ll_set_content_type tables=ll scene=write

int ll_set_content_type(lua_State *L) {
    FerroanSceneArgs args{};
    char request_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t request_len = 0;
    args.text[0] = scene_key(L, 1, &request_len, request_text, sizeof(request_text));
    args.text_len[0] = request_len;
    args.text_count = 1;
    scene_int(L, 2, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_CONTENT_TYPE, args);
}