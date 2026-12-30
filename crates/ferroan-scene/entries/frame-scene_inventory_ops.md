## `src/frame/scene_inventory_ops.rs` (Q912)

Q912 (P5.118) wrote this module into `src/frame/` from the start, as Q795c's
split asks of a feature and as `scene_forced_link_counts` and `scene_item_running`
beside it are: a feature file and not a split of a banner. It holds six pieces of
wiring the three viewer inventory edits — `UpdateInventoryItem` (266),
`CopyInventoryItem` (269) and `LinkInventoryItem` (426) — need that only the
frame owns: the three `TerrainFrame` admissions
`inventory_update_items`, `inventory_copy_items` and `inventory_link_items`, each
of which reserves the job's place in
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md)
with a `MoveSlot::take` on the posting thread, before the packet is built into a
job, so a refused packet allocates nothing and posts nothing, and then posts
`Request::InventoryEdit` carrying that slot; `op_answer`, the one door a worker of
these jobs posts back through, carrying `OpAnswer::sent` for a delivery and
`OpAnswer::ended` for the job's close; `admit_inventory_edit`, the frame thread's
half of the admission, which reads the circuit off `Scene::viewers` and stamps it
into the job the carried slot has already reserved a place for; and
`Scene::deliver_op_answer`, which seats one answer on the editor's own viewer
through the three arms `Scene.Inventory.cs`'s replies from these packets are and
nothing else — `Bulk`, `CreateUpdate` at 1777 and `FailedToCreate` at 1781.

`src/frame.rs` carries the `mod` line, the `Request::InventoryEdit` and
`Request::OpAnswer` declarations with their two dispatch arms, and
`send_inventory_op`, the free function every job of the bound is queued through —
the three edit jobs from `admit_inventory_edit` and Q854's and Q855's move and
removal jobs from their own doors. `TerrainFrame::enqueue_inventory_op` is a
one-line forward to it and is used by those two doors alone; it has no job match
of its own. The jobs and their payloads are `crate::inventory_ops`' — the same
module Q854's move and
Q855's removals travel in, under the same bound and on the same one queue — and
the worker is `crates/ferroan-region/src/inventory_ops_drive.rs`, so nothing here
tests a permission, a mask or a field: the frame's half decides nothing the pin's
frame-side code does not leave to the scene.

The file carries the two Ferroan lines and not a port header, and the reason is
the same one Q855 gave for `crates/ferroan-scene/src/inventory_ops.rs`: no C#
method's branches, order or replies are reproduced here. An admission is a slot,
a circuit read and a queue post, and `deliver_op_answer` is a match over
Ferroan's own `OpDelivery` enum whose three arms call what this crate already
has: `inventory_transfer::bulk_update_element` into `emit_event` for `Bulk`,
`create_update::create_update_packet_with` for `CreateUpdate`, and
`CREATE_FAILED_ALERT` as an `AgentAlertModal` for `FailedToCreate`. The two last
seat on the captured circuit and not through `Scene::send`, which resolves by
agent id when the packet leaves (Q912 FIX 6). The C# is cited as reference at
each arm and credited in
[notice/q912-inventory-edit-copy-link-port-follows.md](../../../notice/q912-inventory-edit-copy-link-port-follows.md).

The feature's own entry is
[entries/inventory-update-copy-link-q912.md](inventory-update-copy-link-q912.md),
which holds the circuit's three decodes, the bound, the delivery and the
recording.