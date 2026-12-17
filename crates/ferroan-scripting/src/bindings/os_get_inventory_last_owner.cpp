// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// osGetInventoryLastOwner (Q535, the P4.G19.1 inventory names and keys row):
// one string argument that names the item by name or by key, a key answer.
// The pin's body is `OsslItemByNameOrId(m_host, itemNameorid)` answered with
// the zero key when there is no such item and otherwise
// `item.LastOwnerID != UUID.Zero ? item.LastOwnerID : item.OwnerID`
// (LSLSystemAPI.cs 14229-14234 at Pin10 7dbaf74dd6, the helper at 13951-13955:
// the argument is read as a key whenever `UUID.TryParse` accepts it, and as a
// name otherwise — the two are not tried in sequence). The task inventory is
// the script's own prim's (P2.4a2; `m_host` is the part, LSLSystemAPI.cs 199).
// The frame thread answers this call (D39): the handler in
// crates/ferroan-scene/src/frame.rs resolves the owner against the stored
// scene, reads that prim's rows and runs the pin's rule.
//
// The marker carries `gate=none`: the body is ungated — it reaches neither
// the gate nor a helper that does, the pin's comment at 14227 marking the
// whole inventory family "ungated upstream" — so the generator must not put
// the bare master-switch test in front of this arm the way it does every
// other `ossl`-table scene marker (Q530's shape): under `AllowOSFunctions =
// false` the pin answers the owner, and this row's recording is the pin's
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

// ferroan-binding id=53500 name=OS_GET_INVENTORY_LAST_OWNER args=s result=key lsl=osGetInventoryLastOwner cfn=os_get_inventory_last_owner tables=ossl scene=read gate=none

int os_get_inventory_last_owner(lua_State *L) {
    FerroanSceneArgs args{};
    scene_text(L, 1, args, 0);
    return scene_invoke(L, FERROAN_SCENE_OS_GET_INVENTORY_LAST_OWNER, args);
}