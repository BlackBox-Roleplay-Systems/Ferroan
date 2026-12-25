// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llGetPermissions (Q809, P4.12a): no arguments and one integer answer. The
// pin's body is `LSLSystemAPI.cs` 3413-3419 at Pin10 7dbaf74dd6: the script's
// own inventory item's `PermsMask`, and the null item's 0 — the same two words
// `llGetPermissionsKey` (47502) reads beside it, so the grant Q809's
// `llRequestPermissions` writes on the item is the grant both names answer.
// The pin's third term, `AutomaticLinkPermission ? PermsMask |
// PERMISSION_CHANGE_LINKS`, is the `[YEngine] AutomaticLinkPermission` config
// (6795, default false at `PhloxEngine.cs` 299); Ferroan carries no such
// config and answers the false branch, the divergence Q507 already recorded
// for the take's gate (docs/found/Q507.md). The frame thread answers this call
// (D39: it owns the scene state): the handler in
// crates/ferroan-scene/src/frame/scene_permissions.rs reads the stored item
// row's mask the way `scene_get_permissions_key` reads its granter. A rezzed
// drive's call names no item — the pin's null item answers 0, and so does this
// one (the `SceneCall::item` contract).
//
// The region start installs this name through Q475's reconciled wrapper, as it
// does `llGetPermissionsKey` and `llTakeControls`
// (docs/decisions/D-Q475-host-less-controls-answer-from-the-session-record.md):
// a session the frame drives answers from here, and a host-less one — a
// restore outside a region, since Q802 wires a region restart's routing —
// answers from its own
// record. The P4.12 recording session's trampoline for the same name carries
// the `_perm` suffix (`ll_get_permissions_perm` in this file's executor.cpp)
// so the two are not one redefinition, the convention Q475's `llTakeControls`
// established and Q809's `llRequestPermissions` follows
// (docs/found/Q475.md, 18 December 2026).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_scene site in
// executor.cpp, where FerroanSceneArgs, scene_invoke and the FERROAN_SCENE_*
// enum sit above. build.rs scans this directory and generates the enum, the
// registration and the Rust dispatch from the marker below, so no shared file
// lists this binding, and a scene binding's row edits no shared Rust file at
// all: the answer is the frame's handler. The id carries Q809's block, 80901.

// ferroan-binding id=80901 name=GET_PERMISSIONS args= result=int lsl=GetPermissions cfn=ll_get_permissions tables=ll scene=read

int ll_get_permissions(lua_State *L) {
    FerroanSceneArgs args{};
    return scene_invoke(L, FERROAN_SCENE_GET_PERMISSIONS, args);
}