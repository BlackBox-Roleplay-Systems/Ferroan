# `region.inventory-rez-jobs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.inventory-rez-jobs` | 16 jobs | `crates/ferroan-scene/src/frame.rs` | hard | no | C# has no queue: `HandlerRezObject` runs `InventoryAccessModule.RezObject` to completion on the packet's own handler thread (`LLClientView.cs` 9197–9208). Ferroan bounds the frame's queue at 16 jobs, one per admitted `RezObject` packet, because the frame thread must not do the item, asset and delete HTTP the rez needs (D39). A full queue refuses the packet before the item is read and reports here; the item stays in the folder and nothing is rezzed. A closed queue — no rez worker holds the receiver, a missing inventory or asset URI, or an inbox already taken — is not this bound, and the request is dropped with its own log line instead. The worker is the region's one rez task (`crates/ferroan-region/src/rez_drive.rs`). |
