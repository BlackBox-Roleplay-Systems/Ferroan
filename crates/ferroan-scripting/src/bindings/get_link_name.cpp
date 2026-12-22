// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetLinkName (Q495): one integer, a text answer. The pin's body is
// `LSLSystemAPI.cs` 9441-9466 at Pin10 7dbaf74dd6, with the rule its
// 9433-9440 comment states: a gone host or a gone group, a number past the
// group's prim count with no seated avatar at it, and every branch that
// selects no part answer `UUID.Zero.ToString()` — the **zero key's text**,
// not the empty string, because the pin's `nullKey` is that literal (9443).
// A number past the prim count names the seated avatar at it, by the
// avatar's own name (`ScenePresence.Name`, "firstname lastname",
// ScenePresence.cs 1202). Inside the count the part is chosen by the
// prim-count and caller branches at 9454-9464, which are not
// `GetLinkParts`: an unlinked prim names only 0 and LINK_THIS, the root
// answers LINK_THIS and LINK_ROOT with itself and every other negative
// number with link 2, and a child answers LINK_THIS with itself and 0,
// LINK_ROOT and the other numbers with the root or the addressed part. The
// engine declares `string llGetLinkName( integer link )` at `builtins.txt`
// 142 of secondlife/slua a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The
// frame thread answers this call (D39).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// pure_string, scene_text, scene_key, scene_arena_drain, scene_arena_new,
// scene_arena_free, scene_invoke and the FERROAN_SCENE_* enum sit above.
// build.rs scans this directory and generates the enum, the registration and
// the Rust dispatch from the marker below, so no shared file lists this
// binding, and a scene binding's row edits no shared Rust file for its
// answer: the answer is the frame's handler in
// crates/ferroan-scene/src/frame/scene_identity_getters.rs (D39: the frame
// owns the scene state, and the script thread blocks for the answer).

// ferroan-binding id=49503 name=GET_LINK_NAME args=i result=text lsl=GetLinkName cfn=ll_get_link_name tables=ll scene=read

int ll_get_link_name(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_GET_LINK_NAME, args);
}
