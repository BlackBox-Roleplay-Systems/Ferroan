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
requires it absent from the `MOVEITEMS` body. A refusal the service *answers*,
a request that never reached it, a reply nobody can read and a reply the framing
says was never read are four roads, and the worker keeps them apart as the pin
does: `MoveItems` answering `False` is the warning at 1692 with the read-backs
running whatever it said, so the mover is still told the rows the service holds;
a transport failure, and a reply the reader cannot parse, are the connector's
uncaught throws (487–514 catches nothing, and
`ServerUtils.ParseXmlResponse(Stream)` at 537–545 has no `catch` either), which
leave `Scene.MoveInventoryItem` at 1691 before the read-backs at 1694, so the
job ends there with nothing read back and nothing sent. The first is not the
second's shape to mistake: a `ServerResponse`-less document reads as an empty
map, which `CheckReturn` (131–146) answers false, so it is a refusal and the
read-backs run, while `<ServerResponse><RESULT>`, opened and never closed,
throws at `ReadElementContentAsString` (477) and ends the job. The fourth road
is the same bytes as the third under a framing that carries no `Content-Length`:
`MakePostDicRequest` (791) tests the header at 838 before it hands the body to
either overload and answers the empty dictionary at 862 when the header is
absent, so the pin's `MoveItems` returns a refusal without throwing and 1694
still reads the rows back. `InventoryClient::post` now makes that test where the
pin makes it — between the status check and the read — for every call the
connector's request serves and not for the move alone, because 838 is in the
shared request and not in `MoveItems`; nothing is read when the header is absent,
so there is no new size to bound and `INVENTORY_REPLY` is untouched. On the
read-back the two roads meet at the same null, `GetItem`'s catch at 550–555
answering what 862 does, so the shared placement carries no observable there.
Ferroan's client answers `Err` for both failures and `Ok(false)` for
the refusal, and the worker ends the job only on the `Err`; what each answer is
is measured from the pin's own connector by
`the_client_answers_what_the_pinned_connector_answered` over
`fixtures/inventory-move-reply`, not restated from a review. A packet with no blocks makes no call at all, where the pin
still spends the idless request; both halves are recorded in
[`docs/found/Q854.md`](../../../docs/found/Q854.md).

The service half is split from the queueing half the way
`response_drive.rs`'s `response_job` splits from `decline`: `perform_move`
makes the calls and hands each row that comes back to a sink as it arrives, and
`move_job` installs the frame's as that sink — `TerrainFrame::move_item_done`
per row, then `move_job_done` once for the job, which is what frees the job's
place in the bound. The rows go back one at a time and not as a list, because
1696 sends where it reads: a mover is told the first row while the second block
is still being read, and a worker that gathered them would hold the first
behind the last. A job that delivered no row posts no empty completion and
frees its place itself. The element and its queueing are the frame's and not
this crate's, as the give and the IAR walk's already are. `stage_shutdown`
cancels and joins the task: it owns the frame while it waits for the next job
and the frame owns the sender the queue comes from, and `main.rs` shares one
runtime across the starts `region_restart::run_starts` loops over, so a start
that left it running kept both for the life of the runtime and every restart
retained the generation before it.

The queue's depth is a bound and reports as one:
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md),
16 jobs, `INVENTORY_OP_JOBS` in `crates/ferroan-scene/src/frame.rs`. What it
counts is jobs admitted *and not yet answered* and not only the ones queued: a
`MoveSlot` reserves the place at admission and the frame frees it when it
applies the job's end, so a frame behind on its request channel holds capacity
instead of completions accumulating behind it without bound. The bound is not
the packet's — the wire format already caps a packet at 255 blocks — but how
much work the region holds at once. `startup.rs` spawns one task per region
with the inventory server's URI and the frame's `inventory_op_inbox`.

Fourteen tests in the module's own `mod tests` drive the worker over a mock
`/xinventory` service and compare it against the recording's `moves` array, and
one of the fourteen compares the client itself against the pin's connector over
the ten replies `fixtures/inventory-move-reply` injects, each served under the
framing that reply recorded.
The comparison is on one timeline the mock and the worker both write to — each
request as the mock serves it, each row as the sink delivers it — so the
recording's own `bulkUpdate` sends sit in the positions the pin made them and
are each asserted to follow the read-back that brought them, and not rebuilt by
walking the request history. The rest: the mover's name in the move call and
the pairs in packet order, the principal on every call, the one call and the
read-backs a recorded packet makes, the nine roads (a block
the service has no row for, a refused move, an empty packet, a read-back that
fails, a move request that fails, a malformed move reply, a move reply that is
plain text with a bare `&`, the same malformed reply served chunked, and a move
reply carrying an upper-case `&#X` in front of a refusal), each answering
what the pin would, and
`a_row_reaches_the_mover_before_the_next_read_back_is_answered`, which runs the
real worker against the real frame with the second read-back held and requires
the first row on the mover's queue before the hold is released.

The door in front of the worker is `scene_call.rs`'s `SceneCall::InventoryMove`
arm, and `the_inventory_move_arm_carries_the_circuits_agent_and_every_block` in
that module's own `mod tests` drives it over a bare frame: the job it queues
carries the circuit's agent and every block the packet had, in packet order, as
one job. Nothing else witnesses that arm — the circuit's tests stop at the
`SceneCall` they post and the scene's frame test starts from the blocks an arm
would have handed over — so a deleted arm or an agent taken from anywhere but
the parameter stays green in both.