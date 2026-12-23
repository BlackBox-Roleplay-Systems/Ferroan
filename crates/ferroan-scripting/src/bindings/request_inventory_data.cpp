// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// llRequestInventoryData (Q448, the G6.2 inventory-edits row): one text
// argument, a key answer. The pinned engine declares it `key
// llRequestInventoryData( string item )` (its `builtins.txt` 365 at
// a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1) while the pin's own interface
// declares it `string` (`ISystemAPI.cs` 195); the marker carries the engine's
// declaration, as the other 50 `ll`-table scene bindings do, and the three
// texts the body answers — the query key, the empty string of a miss and
// `UUID.Zero` of a null host — are all key-shaped.
//
// The pin's body is `LSLSystemAPI.cs` 5880-5953 at Pin10
// 7dbaf74dd6. The null host answers `UUID.Zero`. Otherwise one walk of
// `m_host.TaskInventory` under `InventoryLock.Read` (5887-5898) takes the
// first item whose `Type` is `AssetType.Landmark` (3, `Util.cs`'s
// `AssetType` in the pin's OpenMetaverse dependency) *and* whose `Name`
// equals the argument — the type filter this row's other three bodies do not
// have — and a miss shouts `"No landmark named '<name>'"` through
// `ShoutError`, sleeps 1000 ms and answers the empty string (5900-5905). A
// hit draws `NewDataserverQuery()` (846-851, a random key recorded as owed a
// reply), reads the landmark's asset id, takes the region's own corner as
// `Vector3(World.RegionInfo.WorldLocX, World.RegionInfo.WorldLocY, 0)` and
// queues the asset read on the process thread pool (5907-5912). That body
// (5913-5950) gets the asset through `World.AssetService.Get`, answers the
// empty string on a null asset, otherwise decodes the asset's bytes as UTF-8,
// walks its lines for `local_pos x y z` (four space-separated parts, each
// parsed as an invariant-culture float) and `region_handle N` (two parts,
// `ulong.TryParse`), and when the handle is nonzero adds
// `Utils.LongToUInts(handle)`'s two halves less the region's corner to the
// position before posting `PostDataserverEvent(queryID, pos.ToString())`;
// any throw posts the empty string instead. A throw inside `Get` or the parse
// is therefore the empty answer and not a silence. The call then sleeps
// 1000 ms and answers the query key (5951-5952) — the sleep on both paths, as
// the body's own comment at 5881-5883 records against Halcyon.
//
// `PostDataserverEvent` (19538-19546) posts to the asking script only while
// its id is still owed and to every other script of the prim regardless,
// through `PostDataserverToPrim` (`PhloxEngine.cs` 2137-2182) — the fan-out
// Q375's notecard answers already ride.
//
// The frame thread answers this call (D39, D181) and does no I/O: the handler
// in crates/ferroan-scene/src/frame.rs resolves the part, answers the miss
// and the query key, and hands the asset read to the region's landmark worker
// the way the notecard reads hand theirs to `notecard_drive`, which posts the
// answer back through the frame's own fan-out.
//
// A fragment of the shim's one translation unit, not a standalone source:
// the generated ferroan_bindings.inc includes it at the register_pure and
// register_scene site in executor.cpp, where FerroanSceneArgs, pure_string,
// scene_invoke and the FERROAN_SCENE_* enum sit above. build.rs scans this
// directory and generates the enum, the registration and the Rust dispatch
// from the marker below, so no shared file lists this binding, and a scene
// binding's row edits no shared Rust file for its answer: the answer is the
// frame's handler.

// ferroan-binding id=44803 name=REQUEST_INVENTORY_DATA args=s result=key lsl=RequestInventoryData cfn=ll_request_inventory_data tables=ll scene=read

int ll_request_inventory_data(lua_State *L) {
    FerroanSceneArgs args{};
    args.text[0] = pure_string(L, 1, &args.text_len[0]);
    args.text_count = 1;
    return scene_invoke(L, FERROAN_SCENE_REQUEST_INVENTORY_DATA, args);
}