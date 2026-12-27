### Inventory move worker

The inventory-operations worker (`inventory_ops_drive.rs`, Q854) drains the
queue `TerrainFrame::inventory_move_items` admits: one job is one
`MoveInventoryItem` (268) packet's worth of blocks, and the frame posts exactly
one per packet. The pin makes the whole thing on the packet's own handler
thread — `Scene.MoveInventoryItem` (`Scene.Inventory.cs` 1685–1700 at Pin10
`7dbaf74dd6`) runs one `MoveItems` call for the list and then one `GetItem`
read-back per block, sending the mover a `BulkUpdateInventory` for every row
that came back — and Ferroan's frame thread does no I/O (D39), so the worker
holds those two calls and the order the pin makes them in.
`InventoryClient::move_items` (`crates/ferroan-region/src/inventory.rs` 456) is
`XInventoryServicesConnector.MoveItems`' form (`XInventoryServicesConnector.cs`
487–514): `PRINCIPAL`, `IDLIST` and `DESTLIST`, the two lists parallel and in
packet order. The principal is the mover, the circuit's agent, and never an id
the packet named.

The pin's handler builds each `InventoryItemBase` with a name
(`Util.FieldToString(datablock.NewName)`, 10538) and the connector never reads
it, so a move cannot rename an item at the pin either; the worker decodes the
name, carries it on the job and drops it at the service call, and a test
requires it absent from the `MOVEITEMS` body. A refusal the service answers
with an error is the pin's warning and not the pin's throw: the connector's
`MoveItems` does not catch, so a transport failure reaches the handler as an
exception and the read-backs never run, while Ferroan's client answers `Err`
and the worker logs it under its own name and goes on to the read-backs, which
report what the service holds. That divergence is
[`docs/found/Q665.md`](../../../docs/found/Q665.md)'s outage entry on the same
call. A packet with no blocks makes no call at all, where the pin still spends
the idless request; both halves are recorded in
[`docs/found/Q854.md`](../../../docs/found/Q854.md).

The service half is split from the queueing half the way
`response_drive.rs`'s `response_job` splits from `decline`: `perform_move`
makes the calls and returns the `MoveUpdates`, and `move_job` hands them to
`TerrainFrame::move_items_done`, which refuses on a stopped frame and logs. The
element and its queueing are the frame's and not this crate's, as the give and
the IAR walk's already are. Shutdown aborts the task, as it aborts the response
worker, so a move in flight is abandoned the way the pin's handler thread dies
with the process.

The queue's depth is a bound and reports as one:
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md),
16 jobs, `INVENTORY_OP_JOBS` in `crates/ferroan-scene/src/frame.rs`. The bound
is not the packet's — the wire format already caps a packet at 255 blocks — but
how much work the region holds at once. `startup.rs` spawns one task per region
with the inventory server's URI and the frame's `inventory_op_inbox`, and
aborts it in the same cascade as the response and item-delete workers.

Seven tests in the module's own `mod tests` drive the worker over a mock
`/xinventory` service and compare it against the recording's `moves` array:
the call order one case at a time, the recording's own `bulkUpdate` sends kept
in the positions the pin made them and matched against the rows the worker
handed back rather than dropped from the comparison, the mover's name in the
move call and the pairs in packet order, the principal on every call, the four
roads (a block the service has no row for, a refused move, an empty packet, a
read-back that fails) each answering what the pin would.

The door in front of the worker is `scene_call.rs`'s `SceneCall::InventoryMove`
arm, and `the_inventory_move_arm_carries_the_circuits_agent_and_every_block` in
that module's own `mod tests` drives it over a bare frame: the job it queues
carries the circuit's agent and every block the packet had, in packet order, as
one job. Nothing else witnesses that arm — the circuit's tests stop at the
`SceneCall` they post and the scene's frame test starts from the blocks an arm
would have handed over — so a deleted arm or an agent taken from anywhere but
the parameter stays green in both.