// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInventoryItemKeys (Q535, the P4.G19.1 inventory names and keys row):
// one integer argument, a list answer. The pin's body returns the empty list
// for a null host and otherwise walks
// `m_host.Inventory.GetInventoryItems()`, appending `item.ItemID` for every
// row where `(item.Type == type || type == -1) && OsslFullPerm(item)`
// (LSLSystemAPI.cs 14250-14257 at Pin10 7dbaf74dd6; the walk is
// SceneObjectPartInventory.cs 1921-1928, `new List<>(m_items.Values)`, and
// `TaskInventoryDictionary` is a plain `Dictionary<UUID, TaskInventoryItem>`
// with no comparer and no ordering of its own
// (TaskInventoryDictionary.cs 45), so the answer's order is the inventory's
// insertion order — the order the rows were added, which is the order Ferroan's
// stored scene keeps them in). The list answer crosses the shim's list
// marshalling — the half D181 names untested — so the recording drives it
// through a script.
//
// The permission test is the one `osGetInventoryItemKey` applies and
// `osGetInventoryNames` does not, so over one prim the two list getters answer
// different sets and the recording carries both. The task inventory is the
// script's own prim's (P2.4a2). The frame thread answers this call (D39).
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the pin's comment at 14227 marking the
// whole inventory family "ungated upstream" — so the generator must not put
// the bare master-switch test in front of this arm the way it does every
// other `ossl`-table scene marker (Q530's shape): under `AllowOSFunctions =
// false` the pin answers the item keys, and this row's recording is the
// pin's side of that stance.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int and
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53504 name=OS_GET_INVENTORY_ITEM_KEYS args=i result=list lsl=osGetInventoryItemKeys cfn=os_get_inventory_item_keys tables=ossl scene=read gate=none

int os_get_inventory_item_keys(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_ITEM_KEYS, args);
}