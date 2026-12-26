// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llAllowInventoryDrop (Q448, the G6.2 inventory-edits row): one integer
// argument, no answer. The pin's body is `LSLSystemAPI.cs` 5692-5699 at
// Pin10 7dbaf74dd6: a null part or a null parent group answers, and the flag
// goes on the **root** part of the linkset, not the calling one —
// `m_host.ParentGroup.RootPart.AllowedDrop = (add != 0)` (5695), so any
// nonzero integer including a negative one allows the drop and zero refuses
// it. The second half is `RootPart.aggregateScriptEvents()` (5698),
// `SceneObjectPart.cs` 5451-5502: the aggregated script events are OR'd back
// together, the `AllowInventoryDrop` prim flag (65536, `PrimFlags` in the
// pin's OpenMetaverse dependency) is put into the part's local flags when the
// field is set, and the root's aggregation recurses into the group's own
// (`SceneObjectPart.cs` 5491-5493, the `ParentGroup.RootPart == this` branch),
// and that ends at `ScheduleGroupForFullUpdate()` (`SceneObjectGroup.cs` 3128,
// 4047-4063): the root's full update **and every child's**. The
// body's own comment at 5696-5697 records why the flag enters the object only
// here — Halcyon re-aggregated on this call and Tranquillity does not — and
// that aggregation is also what sends the update, on both branches of
// `(add != 0)`, because the comparison picks the bit and the aggregation runs
// whatever it picked.
//
// The frame thread answers and applies this call (D39): the handler in
// crates/ferroan-scene/src/frame/scene_inventory_edits.rs sets the root part's
// drop flag and offers a full update for every part of the group, root first,
// so the update reaches the viewers with the frame's next offer, in frame
// order.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_int,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44801 name=ALLOW_INVENTORY_DROP args=i result=void lsl=AllowInventoryDrop cfn=ll_allow_inventory_drop tables=ll scene=write

int ll_allow_inventory_drop(lua_State *L) {
    FerroanSceneArgs args{};
    args.ints[0] = pure_int(L, 1);
    args.int_count = 1;
    return scene_invoke(L, FERROAN_SCENE_ALLOW_INVENTORY_DROP, args);
}