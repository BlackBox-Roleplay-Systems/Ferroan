// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llSetInventoryPermMask (Q448, the G6.2 inventory-edits row): one text and
// two integer arguments, no answer. The pin's body is `LSLSystemAPI.cs`
// 5525-5556 at Pin10 7dbaf74dd6, a god function gated in that order: the
// null script engine or `!AllowGodFunctions` returns, then `World?.Permissions
// == null || !World.Permissions.IsAdministrator(m_host.OwnerID)` — the
// *part's* owner — and only then does `GetInventoryItem(itemName)` pick the
// item by name, a miss returning silently. The `mask` argument picks the
// category (`SlConst.cs` 150-154: MASK_BASE 0, MASK_OWNER 1, MASK_GROUP 2,
// MASK_EVERYONE 3, MASK_NEXT 4) and any other index returns writing nothing
// and invalidating nothing (5550-5551, the switch's `default` arm). BASE,
// OWNER and NEXT run the value through `FixedCopyTransfer` (5573-5574: an item
// must stay copyable or transferable, so a value carrying neither bit takes
// TRANSFER) and then `LSLPermToPermissionMask` (5560-5571), which ANDs the LSL
// value against the pin's `PERM_ALL` (2147483647, `SlConst.cs` 204 — not the
// object mask of the same name), answers the old word OR'd with
// `PermissionMask.All` (0x8e000, `Util.cs` 86) for that whole value, and
// otherwise clears those four bits from the old word and sets the four the LSL
// value names. GROUP and EVERYONE take the value with no `FixedCopyTransfer`.
// The body ends with `InvalidateDeepEffectivePerms()` **and**
// `AggregatePerms()` (5554-5555), and unlike `llSetObjectPermMask`'s, which
// ends at the first alone (11650), that second call is what schedules:
// `AggregatePerms` ends at `if (needUpdate) RootPart.ScheduleFullUpdate()`
// (`SceneObjectGroup.Inventory.cs` 346, 442-443). The fold that comparison
// reads is `CurrentPermissions`, `GroupPermissions` and `EveryonePermissions`
// of every non-landmark item (`SceneObjectPartInventory.cs` 1773-1783), so
// slots 1, 2 and 3 schedule the root's full update and slots 0 and 4 do not.
// The frame offers nothing on any of the five, and that is a recorded
// divergence and not a match — Ferroan caches no effective permissions to
// compare against — and
// `docs/decisions/D-Q448-inventory-perm-mask-schedule.md` carries it, with
// `docs/found/Q448.md` beside it for the measurement.
// YEngine ANDs the mask against the item's current permission bits instead
// (`LSL_Api.cs` 13648-13653), and the pin's own doc comment at 5519-5524
// records that limit as not carried; the decision entry names the reading.
//
// The frame thread answers and applies this call (D39), on the shape
// `llSetObjectPermMask`'s handler already runs (Q496, D222): the gate in the
// pin's order, the item's field written, and the invalidation counterpart
// Ferroan's read-time fold makes invisible.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// pure_int, scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs
// scans this directory and generates the enum, the registration and the Rust
// dispatch from the marker below, so no shared file lists this binding, and
// a scene binding's row edits no shared Rust file for its answer: the answer
// is the frame's handler.

// ferroan-binding id=44802 name=SET_INVENTORY_PERM_MASK args=sii result=void lsl=SetInventoryPermMask cfn=ll_set_inventory_perm_mask tables=ll scene=write

int ll_set_inventory_perm_mask(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    args.ints[0] = pure_int(L, 2);
    args.int_count = 1;
    args.ints[1] = pure_int(L, 3);
    args.int_count = 2;
    return scene_invoke(L, FERROAN_SCENE_SET_INVENTORY_PERM_MASK, args);
}