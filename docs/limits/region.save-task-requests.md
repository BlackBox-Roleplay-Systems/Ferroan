# `region.save-task-requests`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.save-task-requests` | 1 — one request the region could not carry to the frame | `crates/ferroan-region/src/fetch_caps.rs` | hard | no | `UpdateItemAsset.cs` 65-71 reads `task_id` into `objectID` and 82-114 gates the object arm — `GetSceneObjectPart` (84), `CanEditObjectInventory` (94) and `ItemAssetType` (106, 145-155) — before the upload it mints reaches `Scene.CapsUpdateItemAsset` (`Scene.Inventory.cs` 750-860); `UpdateScriptTaskInventory` (230-324) is the second handler, reaching `Scene.CapsUpdateTaskInventoryScriptAsset` (885-965) and ending in `CreateScriptInstanceEr` (`SceneObjectPartInventory.cs` 687-723). Q896 (P5.104a) serves the notecard half: its offer gates run on the frame thread through `TerrainFrame::save_object_item_asset`, so a request that reaches the frame is answered by the frame and is **not** counted here. What is counted is a request that never reached the frame and could not be answered from it — no frame bound to the capability, a frame that refused the post, a frame that could not answer the read — and the two script-side names, `UpdateScriptTask` (280) and its legacy twin `UpdateScriptTaskInventory` (281), whose save ends in the start leg this row leaves open. Every counted request is answered the pin's own null-`GetSceneObjectPart` refusal, `object not found` with a zero identifier, as a 200 carrying an `LLSDAssetUploadError` and not as a 404: the pin answers every one of these refusals 200 (`UpdateItemAsset.cs` 73-80, 84-92, 94-101, 106-114, 260-267, 269-277, 279-286 and 288-295), so the count is the only readout that a request Ferroan did not serve went out as one it answered. |

Before Q896 this id held the whole of the object arm: any request carrying a
`task_id` was refused with an empty 404 and counted, because Ferroan had no door
that read a task-inventory row on the frame thread and no door that repointed one
at a new asset. That stand-in is gone. `fixtures/viewer-bakes/cases.json`'s
`a-task-item` case — recorded at Pin10 `7dbaf74dd6` through the real capability
listener — answers 200 with `object not found` and adds no uploader, and Ferroan
now answers the same three figures on the same request, compared case by case by
`every_pinned_saved_item_case_replays_over_the_listener`.