// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPermissionsKey (Q475, P4.G9.1): no arguments and one key answer. The
// pin's body is `LSLSystemAPI.cs` 3406-3411 at Pin10 7dbaf74dd6: the script's
// own inventory item's `PermsGranter` — the agent the grant came from — and
// the null item's `UUID.Zero.ToString()`. The frame thread answers this call
// (D39: it owns the scene state): the handler in crates/ferroan-scene/src/
// frame.rs reads the stored item row's grant the way `llGetInventoryPermMask`
// (Q447) reads the item's five permission words, and the answer is the granter
// as the hyphenated key text every key answer carries. A rezzed drive's call
// names no item — the pin's null item answers the zero key, and so does this
// one (the `SceneCall::item` contract).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke
// and the FERROAN_SCENE_* enum sit above. build.rs scans this directory and
// generates the enum, the registration and the Rust dispatch from the marker
// below, so no shared file lists this binding, and a scene binding's row
// edits no shared Rust file at all: the answer is the frame's handler. The
// id carries Q475's block, 47502.

// ferroan-binding id=47502 name=GET_PERMISSIONS_KEY args= result=key lsl=GetPermissionsKey cfn=ll_get_permissions_key tables=ll scene=read

int ll_get_permissions_key(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PERMISSIONS_KEY, args);
}