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

The queue needs no limit id, and the row says so rather than leaving it
unstated: a job is not input from outside, its depth is the worker's own bound
(`ITEM_DELETE_JOBS`, 64, `crates/ferroan-scene/src/item_delete.rs`) and its only
producer is a detach the wearer
asked for, so a no-worker, full or closed channel is a third logged loss beside
the save queue's two — a `tracing::warn!` carrying the agent id and the reason,
with no `docs/limits/` row and no `catalog.rs` const. A dropped job leaves the
inventory row behind for the store's own sweep rather than losing an object,
because the object is already rezzed on the ground by then. `startup.rs` spawns
one task per region with the inventory server's URI and the frame's inbox, and
aborts it in the same cascade as the save, take and copy workers.