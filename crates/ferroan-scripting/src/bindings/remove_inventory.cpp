// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRemoveInventory (Q448, the G6.2 inventory-edits row): one text argument,
// no answer. The pin's body is `LSLSystemAPI.cs` 5673-5690 at Pin10
// 7dbaf74dd6: the null host answers, one text argument is the item's *name*
// and not its key, and the walk under `InventoryLock.Read` takes the first
// item whose `Name` equals the argument with no type filter — a landmark, a
// notecard and the script's own item all match alike — remembering its
// `ItemID` and leaving the lock before the removal, because the removal takes
// the write lock itself (the body's own comment at 5675). A name nothing
// holds leaves `itemId` at `UUID.Zero` and removes nothing, and a hit calls
// `m_host.Inventory.RemoveInventoryItem(itemId)` (5689), which is
// `SceneObjectPartInventory.cs` 1472-1514: the row leaves the part's task
// inventory, the part's script map loses it, the `Scripted` prim flag comes
// off when that was the last script, the deep effective permissions are
// invalidated, the inventory serial advances, the full update is scheduled,
// and a script removal fires `TriggerRemoveScript` with a `Changed.INVENTORY`
// script event behind it. No throw and no shout on any path, including the
// running script's own item — YEngine's `ScriptDeleteException`
// (`LSL_Api.cs` 5344-5345) is not carried, and the entry in
// docs/decisions/ records that reading.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_inventory_edits.rs runs those rules over
// the stored part's item rows and the frame's own change path, and offers the
// **calling part's** full update — `m_part.ScheduleFullUpdate()`
// (`SceneObjectPartInventory.cs` 1494) rides the part whose inventory the walk
// read — so the removal reaches the viewers with the frame's next offer, in
// frame order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44800 name=REMOVE_INVENTORY args=s result=void lsl=RemoveInventory cfn=ll_remove_inventory tables=ll scene=write

int ll_remove_inventory(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_REMOVE_INVENTORY, args);
}