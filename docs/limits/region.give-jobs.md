# `region.give-jobs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.give-jobs` | 16 jobs | `crates/ferroan-scene/src/frame.rs` | hard | no | C# has no queue: `InventoryTransferModule.OnInstantMessage` runs `Scene.GiveInventoryItem` to completion on the packet's own handler thread (`InventoryTransferModule.cs` 161-271). Ferroan's frame thread does no I/O, so an admitted offer waits for the region's give worker, and a full queue refuses it before any service call: nothing is copied, the sender is not told and the recipient gets nothing. |
