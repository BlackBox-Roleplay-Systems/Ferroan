### Inventory item delete worker

The item delete worker (`item_delete.rs`, Q571d) drains the channel a ground
detach fills: one job is one agent's list of inventory item ids, and the ground
detach posts exactly one — the worn object's `FromItemID`, which
`AttachmentsModule.DetachSingleAttachmentToGround` deletes through
`InventoryService.DeleteItems` (`AttachmentsModule.cs` 891 at Pin10
`7dbaf74dd6`) once the object is rezzed on the ground. The pin's call is
synchronous into the service connector on the module's own thread; Ferroan's
frame thread does not block on HTTP (D6), so the frame hands the job over and
the worker runs it through the region's inventory client, whose `delete_items`
(`crates/ferroan-region/src/inventory.rs` 345) is the connector's
`XInventoryServicesConnector.DeleteItems` form (516). The pin's caller discards
the answer, so a `false` and a transport failure each log with the agent id and
the worker keeps draining — the shape the give worker's own source removal takes
(`give_drive.rs` 287–295). Shutdown abandons a job in flight, as it abandons a
take copy and a save.

The queue's depth is a bound and reports as one:
[`region.item-delete-jobs`](../../../docs/limits/region.item-delete-jobs.md), 64
jobs, `ITEM_DELETE_JOBS` in `crates/ferroan-scene/src/item_delete.rs`. A viewer's
`ObjectDrop` (packet 114) fills it, one job per detach the wearer asked for, so
its depth is decided from outside; the job past the bound is dropped and reported
through `ferroan-diag` with the agent whose delete was lost, and the detach still
completes. A dropped job leaves the inventory row behind for the store's own
sweep rather than losing an object, because the object is already rezzed on the
ground by then. A no-worker scene and a closed channel are **not** that bound and
no queue depth was measured for them, so those two drop the job with their own
`tracing::warn!` carrying the item and the reason instead of borrowing the id and
an invented observed value — the shape `region.appearance-saves` and
`region.take-jobs` record for the same two arms of their queues. `startup.rs`
spawns one task per region with the inventory server's URI and the frame's inbox,
and aborts it in the same cascade as the save, take and copy workers.