// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInventoryItemKey (Q535, the P4.G19.1 inventory names and keys row): one
// string argument, a key answer. The pin's body is
// `m_host?.Inventory.GetInventoryItem(name)` answered with the item's own id
// when `OsslFullPerm(item)` holds and the zero key otherwise (LSLSystemAPI.cs
// 14236-14240 at Pin10 7dbaf74dd6; the permission test at 13949-13950 is
// Copy|Transfer|Modify all set, and the name lookup is ordinal and case
// sensitive, answering the first match in the inventory's own order —
// SceneObjectPartInventory.cs 1158-1172). This is the one getter of the six
// that filters on permissions: `osGetInventoryNames` does not, so the two list
// getters answer different sets over the same prim and the recording carries
// both. The task inventory is the script's own prim's (P2.4a2). The frame
// thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner and runs the pin's rule.
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the pin's comment at 14227 marking the
// whole inventory family "ungated upstream" — so the generator must not put
// the bare master-switch test in front of this arm the way it does every
// other `ossl`-table scene marker (Q530's shape): under `AllowOSFunctions =
// false` the pin answers the item key, and this row's recording is the pin's
// side of that stance.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_text and
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53501 name=OS_GET_INVENTORY_ITEM_KEY args=s result=key lsl=osGetInventoryItemKey cfn=os_get_inventory_item_key tables=ossl scene=read gate=none

int os_get_inventory_item_key(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_ITEM_KEY, args);
}