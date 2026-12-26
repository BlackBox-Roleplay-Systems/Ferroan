// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryKeys (Q536, the G19.2 Link inventory row): two integer
// arguments, a list answer. The pin's body (LSLSystemAPI.cs 14285-14293 at
// Pin10 7dbaf74dd6) resolves the link number through OsslSingleLinkPart
// (12599-12605) and appends the asset key's text of every item whose type
// matches (-1 takes any) and which carries Copy, Transfer and Modify
// (OsslFullPerm, 13949-13950), in the part's inventory order; a gone part
// answers the empty list. The frame thread answers this call (D39) through
// the handler in
// crates/ferroan-scene/src/frame/scene_link_inventory.rs.
//
// The list answer is charged before the boundary copies it — 64 bytes per
// element plus every text element's bytes against script.scene-list-bytes,
// the nesting against script.scene-list-depth — and its elements are keys
// and not text: the frame answers `ListValue::Key` for each id, because the
// pin's `llGetListEntryType` reports a string that parses as a UUID as the
// key type (`LSLSystemAPI.cs` 16119-16134) and the recording's `keytype`
// line is what fixes that (SyscallShim.cs 9154-9160).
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

// ferroan-binding id=53603 name=OS_GET_LINK_INVENTORY_KEYS args=ii result=list lsl=osGetLinkInventoryKeys cfn=os_get_link_inventory_keys tables=ossl scene=read gate=none

int os_get_link_inventory_keys(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_int(L, 2, args, 1);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_KEYS, args);
}
