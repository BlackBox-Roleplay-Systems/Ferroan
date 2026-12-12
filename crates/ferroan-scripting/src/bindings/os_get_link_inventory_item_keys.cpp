// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryItemKeys (Q536, the G19.2 Link inventory row): two
// integer arguments, a list answer. The pin's body (LSLSystemAPI.cs
// 14301-14309 at Pin10 7dbaf74dd6) resolves the link number through
// OsslSingleLinkPart (12599-12605) and appends the item key's text of every
// item whose type matches (-1 takes any) and which carries Copy, Transfer
// and Modify (OsslFullPerm, 13949-13950), in the part's inventory order; a
// gone part answers the empty list. The frame thread answers this call
// (D39) through the handler in crates/ferroan-scene/src/frame.rs.
//
// The list answer is charged before the boundary copies it — 64 bytes per
// element plus every text element's bytes against script.scene-list-bytes,
// the nesting against script.scene-list-depth — and its elements are text,
// as the pin's body appends C# strings (SyscallShim.cs 9168-9174).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// pure_int and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding; the answer
// is the frame's handler, and the `ossl` table's scene registration is the
// call-site tie the generated test holds.

// ferroan-binding id=53605 name=OS_GET_LINK_INVENTORY_ITEM_KEYS args=ii result=list lsl=osGetLinkInventoryItemKeys cfn=os_get_link_inventory_item_keys tables=ossl scene=read

int os_get_link_inventory_item_keys(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.ints[1] = pure_int(L, 2);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_ITEM_KEYS, args);
}
