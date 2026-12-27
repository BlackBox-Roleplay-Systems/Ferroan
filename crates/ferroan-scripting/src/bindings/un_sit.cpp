// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llUnSit (Q479, P4.G9.5): a key, no answer. The engine declares
// `void llUnSit( key id )` at builtins.txt 513 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1; the pin's body is
// `LSLSystemAPI.cs` 4075-4095 at Pin10 7dbaf74dd6. A null host or an empty id
// returns, and an id that does not parse as a UUID returns. Otherwise the
// presence the id names is looked up; a presence that is not there or is not
// seated (`ParentID == 0`) returns. The avatar stands when it is seated on this
// object — the seat part's group is the host's group — or, failing that, when
// the host's owner holds parcel powers over the parcel the avatar sits on
// (`HasParcelPowers`, 11149-11164: the land's owner, a group-owned parcel's
// group, an estate manager or owner, a god; no group role qualifies). There is
// no owner case (the 4088 comment: Halcyon and YEngine have none either), so a
// refusal is the pin's silence. The key crosses through `scene_key`'s buffer
// form (one key, no list). The frame thread answers and applies this call
// (D39): the handler in crates/ferroan-scene/src/frame/scene_sit_target.rs runs
// those rules and stands the avatar up through the region's own stand path — no
// second stand path.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_key,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=47904 name=UN_SIT args=k result=void lsl=UnSit cfn=ll_un_sit tables=ll scene=write

int ll_un_sit(lua_State *L) {
    FerroanSceneArgs args{};
    size_t id_len = 0;
    char id_text[FERROAN_SCENE_KEY_BYTES + 1];
    args.text[0] = scene_key(L, 1, &id_len, id_text, sizeof(id_text));
    args.text_len[0] = id_len;
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_UN_SIT, args);
}