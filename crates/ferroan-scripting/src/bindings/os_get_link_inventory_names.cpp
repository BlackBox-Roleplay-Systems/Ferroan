// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryNames (Q536, the G19.2 Link inventory row): two integer
// arguments, a list answer. The pin's body (LSLSystemAPI.cs 14311-14319 at
// Pin10 7dbaf74dd6) resolves the link number through OsslSingleLinkPart
// (12599-12605) and appends the name of every item whose type matches (-1
// takes any), in the part's inventory order — the permission filter the key
// getters carry is NOT on this one (14311-14319 has no OsslFullPerm test),
// so a locked item's name is listed; a gone part answers the empty list.
// The frame thread answers this call (D39) through the handler in
// crates/ferroan-scene/src/frame/scene_link_inventory.rs.
//
// The list answer is charged before the boundary copies it — 64 bytes per
// element plus every text element's bytes against script.scene-list-bytes,
// the nesting against script.scene-list-depth — and its elements are text,
// as the pin's body appends C# strings (SyscallShim.cs 9175-9181).
//
// The marker carries `gate=none`: the pin gates none of the row's seven
// getters. `osGetLinkInventoryName` 14268-14273, `Desc` 14275, `Key`
// 14277-14283, `Keys` 14285-14293, `ItemKey` 14295-14299, `ItemKeys`
// 14301-14309 and `Names` 14311-14319 at Pin10 carry no `OsslCheck()`
// line, and the removal's 12177-12185 carries one at 12179, so the
// generator must not put the bare master-switch test in front of this arm
// the way it does every other `ossl`-table scene marker (Q530's shape):
// under `AllowOSFunctions = false` the pin answers this getter, and this
// row's recording is the pin's side of that stance
// (`fixtures/script-oracle/linkinventory.txt`'s `disabled` section says the
// three getter answers before the removal stops the script).
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_invoke,
// scene_int and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding; the answer
// is the frame's handler, and the `ossl` table's scene registration is the
// call-site tie the generated test holds.

// ferroan-binding id=53606 name=OS_GET_LINK_INVENTORY_NAMES args=ii result=list lsl=osGetLinkInventoryNames cfn=os_get_link_inventory_names tables=ossl scene=read gate=none

int os_get_link_inventory_names(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_NAMES, args);
}
