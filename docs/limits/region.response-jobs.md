# `region.response-jobs`

| id | value | where | soft or hard | configurable | C# at the pin |
| --- | --- | --- | --- | --- | --- |
| `region.response-jobs` | 16 jobs | `crates/ferroan-scene/src/frame.rs` | hard | no | C# has no queue: `InventoryTransferModule.OnInstantMessage` runs the decline (344–401) and task-accept (294–342) arms to completion on the packet's own handler thread; an `InventoryAccepted` (274–291) reads no inventory service and the frame forwards it without queueing. Ferroan's frame thread does no I/O, so an admitted decline or task accept waits for the region's response worker, and a full queue refuses it before any service call: nothing moves, no alert is sent and the forward is not made. A closed queue — no response worker holds the receiver, a missing inventory URI, or an inbox already taken — is not this bound: the job drops with its own log line instead. The worker is the region's one response task (`crates/ferroan-region/src/response_drive.rs`). |
