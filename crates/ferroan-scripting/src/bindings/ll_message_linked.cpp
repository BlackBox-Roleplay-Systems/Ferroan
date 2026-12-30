// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llMessageLinked (Q371, P4.F3.7): two integers, a string and a key, no
// answer. The engine declares it `void llMessageLinked( integer link, integer
// num, string str, key id )` (builtins.txt 316 at SLua a02d459a), so the id
// crosses the scene key reader as its text and the str the text reader as it
// is; both bounds ride their own readers (`script.scene-key-bytes` on the
// key, the chunk bound the text reader enforces on the str). The pin's body
// is `LSLSystemAPI.cs` 3076-3089 at Pin10 7dbaf74dd6: a null host or a
// deleted group returns, the params are `m_host.LinkNum`, `num`,
// `str ?? string.Empty` and `id ?? UUID.Zero.ToString()` with the empty
// detect array, `GetLinkParts(linknum)` (7050-7079) resolves the link number
// to the targeted prims and each one goes to `PostObjectEvent`
// (`PhloxEngine.cs` 1968-2016), which answers before the prim's lane
// delivers. The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_link_object_message.rs runs the pin's
// rules — the host and group reads, the params build and the
// `GetLinkParts` port the stored scene already carries
// (`StoredScene::link_parts`) — and posts each targeted prim's LSL items
// through the region's half of the pin's post, `TerrainFrame::post_link_message`'s
// walk (Q243's seam).
//
// The 50 ms back-pressure the call can raise after its posts
// (`LinkMessageBackPressure`, LSLSystemAPI.cs 305-323) is P4.23/Q275's and is
// carried now: the handler walks the receivers under
// `[InWorldz.Phlox] LinkMessageThrottle` and answers with the pause when one
// of their event queues has 20% or less free — the first depth at 52 of the 64
// — the recording's own link section driving that figure beside its control.
// YEngine's single-prim link number 0 (`LSL_Api.cs` 5815-5817, 5836) is the
// divergence docs/found/Q371.md records: Phlox sends `m_host.LinkNum` as it
// is, and this row reproduces the Phlox reference (D124).
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// pure_string, pure_int and scene_invoke sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=37100 name=MESSAGE_LINKED args=iisk result=void lsl=MessageLinked cfn=ll_message_linked tables=ll scene=write

int ll_message_linked(lua_State *L) {
    FerroanSceneArgs args{};
    // The link number and the num ride the pure path's own integer reader,
    // in the call's order.
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    // The str keeps the wire's own length; the text reader's bound is the
    // chunk bound every script-supplied text already answers to.
    size_t str_len = 0;
    args.text[0] = pure_string(L, 3, &str_len);
    args.text_len[0] = str_len;
    // The id rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as it is. The pin's body takes the argument as
    // a `string` and coalesces only a null (3082), so the text crosses whole
    // and the handler carries it into the post; the delivery's push is the
    // engine's string-to-key cast, which compresses the canonical spelling
    // and keeps every other text as the pin delivers it (Q371's fix — the
    // zero-key substitution an earlier rule made of a refused spelling is
    // the divergence docs/found/Q371.md records as corrected).
    char key_text[FERROAN_SCENE_KEY_BYTES + 1];
    size_t key_len = 0;
    args.text[1] = scene_key(L, 4, &key_len, key_text, sizeof(key_text));
    args.text_len[1] = key_len;
    args.text_count = 2;
    return scene_invoke(L, FERROAN_SCENE_MESSAGE_LINKED, args);
}