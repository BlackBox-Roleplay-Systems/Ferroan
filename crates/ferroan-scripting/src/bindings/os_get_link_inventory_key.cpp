// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryKey (Q536, the G19.2 Link inventory row): one integer,
// one string and one integer argument, a key answer. The pin's body
// (LSLSystemAPI.cs 14277-14283 at Pin10 7dbaf74dd6) resolves the link
// number through OsslSingleLinkPart (12599-12605), takes the first item
// whose name equals the argument (StringComparison.Ordinal), and answers
// the item's asset key only when the type matches (-1 takes any) and the
// item carries Copy, Transfer and Modify (OsslFullPerm, 13949-13950);
// anything else answers the zero key's text. The frame thread answers this
// call (D39) through the handler in
// crates/ferroan-scene/src/frame/scene_link_inventory.rs.
//
// The answer is the key the table declares (Defaults.cs 6641 types it
// VarType.Key), crossed as the body's own text and bounded at
// script.scene-key-bytes on the way back; a UUID's text is 36 bytes, inside
// the cap. The pin's shim crosses the body's C# string unchanged
// (SyscallShim.cs 9146-9153), so the text the frame answers is the text a
// script compares and concatenates.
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
// scene_int, scene_text and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this binding;
// the answer is the frame's handler, and the `ossl` table's scene
// registration is the call-site tie the generated test holds.

// ferroan-binding id=53602 name=OS_GET_LINK_INVENTORY_KEY args=isi result=key lsl=osGetLinkInventoryKey cfn=os_get_link_inventory_key tables=ossl scene=read gate=none

int os_get_link_inventory_key(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    scene_text(L, 2, args, 0);
    scene_int(L, 3, args, 1);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_KEY, args);
}
