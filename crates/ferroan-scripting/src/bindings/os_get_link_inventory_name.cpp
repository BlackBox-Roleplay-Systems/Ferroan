// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetLinkInventoryName (Q536, the G19.2 Link inventory row): one integer
// and one key argument, a text answer. The pin's body (LSLSystemAPI.cs
// 14268-14273 at Pin10 7dbaf74dd6) resolves the link number through
// OsslSingleLinkPart (12599-12605), parses the argument as a UUID and
// answers the found item's name — the empty string when the part is gone,
// the argument is not a UUID or no item carries the key. The frame thread
// answers this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_link_inventory.rs runs those rules
// against the stored scene, and the gone part's answers
// are the frame's, not this file's.
//
// The signature is `VarType.Integer, VarType.Key` named `linkNumber`,
// `itemId` (Defaults.cs 6625-6631, TableIndex 933), so the integer is the
// first argument and the key the second, and the key crosses as text: the
// pin's own glue pops it through `ConvToString` (SyscallShim.cs 9132-9138,
// the helper at 53-58), an `o.ToString()` on the UUID, so the C# body never
// sees the key object. The scene bridge's arena key reader renders the
// argument — a compressed key's sixteen binary bytes to the engine's
// canonical UUID text, an uncompressed key's own text for the call — and
// bounds it at script.scene-key-bytes before the boundary copies it; the
// frame then parses the text with the pin's `UUID.TryParse`.
//
// The answer is text, not a key push: the pin's shim crosses the body's C#
// string unchanged (SyscallShim.cs 9132-9138, and ConvToLSLType of a string
// is the identity at SyscallShim.cs 79) and the Phlox VM holds no key
// runtime type, so the string the body answers is what a script compares and
// concatenates.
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
// register_scene site in executor.cpp, where FerroanSceneArgs, SceneArena,
// scene_arena_drain, scene_arena_new, scene_arena_free, scene_int,
// scene_key, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the
// Rust dispatch from the marker below, so no shared file lists this
// binding; the
// answer is the frame's handler, and the `ossl` table's scene registration
// is the call-site tie the generated test holds.

// ferroan-binding id=53600 name=OS_GET_LINK_INVENTORY_NAME args=ik result=text lsl=osGetLinkInventoryName cfn=os_get_link_inventory_name tables=ossl scene=read gate=none

int os_get_link_inventory_name(lua_State *L) {
    // The key argument crosses through the arena `scene_key` renders into: a
    // compressed key's 36 characters are the arena's own string, an
    // uncompressed key's text is the VM's own for the call, and the block
    // carries pointers only. The arena outlives `scene_invoke`, the only
    // reader of the slots, and is freed after it.
    scene_arena_drain();
    FerroanSceneArgs args{};
    SceneArena *arena = scene_arena_new();
    scene_int(L, 1, args, 0);
    scene_key(L, 2, args, 0, *arena);
    int result =
        scene_invoke(L, FERROAN_SCENE_OS_GET_LINK_INVENTORY_NAME, args);
    scene_arena_free(arena);
    return result;
}
