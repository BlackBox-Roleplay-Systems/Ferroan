// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetAttachedList (Q478, P4.G9.4): one key, a list answer — the worn
// groups' keys, in the order they were attached. The pin's body is
// `llGetAttachedList(string avatar)` (LSLSystemAPI.cs 5090-5106 at Pin10
// 7dbaf74dd6): an id that does not parse answers `["NOT FOUND"]`, and so does
// an avatar the region does not hold or holds as a child agent (5093-5095,
// `World?.GetScenePresence`); the walk itself (5097-5104) takes
// `sp.GetAttachments()` in its insertion order and appends each group's
// `UUID.ToString()` — text entries, the pin's list holds strings — skipping
// every private-point attachment (5092's comment: as Halcyon's
// `CollectVisibleAttachmentIds` and the SL wiki, HUDs are left out). Ferroan's
// counterpart of the walk is `Scene::attachments_of` (frame.rs), the presence
// list's own attachment order, and of the private test
// `crate::attachments::is_private_attachment_point` (attachments.rs 388, the
// pin's `HasPrivateAttachmentPoint` at `SceneObjectGroup.cs` 467-473, over the
// eight private points 31-38). Both engines declare the parameter
// `key` (builtins.txt 99), and a string argument crosses the desugared
// `(key)` cast exactly as Q476's list read does: a text the engine's strict
// parse accepts compresses and crosses as the key it names, and any other text
// crosses raw (ll-uuid-dash-check.patch), where the frame handler parses it
// with the pin's UUID grammar, answering as the pin's body answers the same
// raw text — `["NOT FOUND"]`, the parse's own failure answer. The frame thread
// answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_script_attach.rs runs that rule against
// the presence.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47804 name=GET_ATTACHED_LIST args=k result=list lsl=GetAttachedList cfn=ll_get_attached_list tables=ll scene=read

int ll_get_attached_list(lua_State *L) {
    FerroanSceneArgs args{};
    size_t avatar_len = 0;
    // The key rides the scene key reader into this trampoline's own buffer,
    // alive through the call: a key object answers its text — the compact
    // bytes formatted as the engine's key-to-string cast writes them, a
    // string or LSL-mode key as they are.
    char avatar_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &avatar_len, avatar_text, sizeof(avatar_text));
    args.text_len[0] = avatar_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_ATTACHED_LIST, args);
}
