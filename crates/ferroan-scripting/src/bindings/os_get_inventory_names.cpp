// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInventoryNames (Q535, the P4.G19.1 inventory names and keys row): one
// integer argument, a list answer. The pin's body returns the empty list for a
// null host and otherwise walks `m_host.Inventory.GetInventoryItems()`,
// appending `item.Name` for every row where `item.Type == type || type == -1`
// (LSLSystemAPI.cs 14259-14266 at Pin10 7dbaf74dd6). No permission test — the
// asymmetry with `osGetInventoryItemKeys`, whose filter `OsslFullPerm` adds, is
// the pin's and the recording carries both over one prim so a Ferroan that
// filtered one of them like the other fails. The order is the inventory's
// insertion order, as the same walk gives it (SceneObjectPartInventory.cs
// 1921-1928; TaskInventoryDictionary.cs 45). `type == -1` is `INVENTORY_ALL`,
// and the script's own item is a row of the same inventory, so the all-types
// answer carries it where a typed one does not.
//
// The task inventory is the script's own prim's (P2.4a2). The frame thread
// answers this call (D39): the handler in crates/ferroan-scene/src/frame.rs
// resolves the owner and runs the pin's rule.
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the pin's comment at 14227 marking the
// whole inventory family "ungated upstream" — so the generator must not put
// the bare master-switch test in front of this arm the way it does every
// other `ossl`-table scene marker (Q530's shape): under `AllowOSFunctions =
// false` the pin answers the names, and this row's recording is the pin's
// side of that stance.
//
// A fragment of the shim's one translation unit, not a standalone source: the
// generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, scene_int and
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file at all: the answer is the frame's
// handler.

// ferroan-binding id=53505 name=OS_GET_INVENTORY_NAMES args=i result=list lsl=osGetInventoryNames cfn=os_get_inventory_names tables=ossl scene=read gate=none

int os_get_inventory_names(lua_State *L) {
    FerroanSceneArgs args{};
    scene_int(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_NAMES, args);
}