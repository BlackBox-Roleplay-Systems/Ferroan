// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetObjectName (Q495): one string, no answer. The pin's body is
// `LSLSystemAPI.cs` 1798-1804 at Pin10 7dbaf74dd6: a gone host returns; else
// `m_host.Name = CapPrimName(name)`, `ParentGroup.HasGroupChanged = true`
// when there is a group, and `m_host.SendPropertiesToAllClients()` — the
// comment at 1796-1797 says why the push is there, the name rides the full
// ObjectProperties reply (`LLClientView.cs` 6381) so a viewer that is not
// pushed keeps what it had at its last select. `CapPrimName` (1821-1825)
// cuts at 63 **.NET characters**, `name.Length <= 63 ? name :
// name.Substring(0, 63)`, and `SceneObjectPart.Name`'s setter
// (SceneObjectPart.cs 699-718) then stores that value uncapped in
// `osUTF8LargeName` and capped in `osUTF8Name`. The engine declares `void
// llSetObjectName( string name )` at `builtins.txt` 442 of secondlife/slua
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1. The frame thread applies this
// write in frame order (D39).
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

// ferroan-binding id=49507 name=SET_OBJECT_NAME args=s result=void lsl=SetObjectName cfn=ll_set_object_name tables=ll scene=write

int ll_set_object_name(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_SET_OBJECT_NAME, args);
}
