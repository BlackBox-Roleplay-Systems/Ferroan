## `src/frame/scene_inventory_ops.rs` (Q912)

Q912 (P5.118) wrote this module into `src/frame/` from the start, as Q795c's
split asks of a feature and as `scene_forced_link_counts` and `scene_item_running`
beside it are: a feature file and not a split of a banner. It holds the five
pieces of wiring the three viewer inventory edits — `UpdateInventoryItem` (266),
`CopyInventoryItem` (269) and `LinkInventoryItem` (426) — need that only the
frame owns. The three `TerrainFrame` admissions, `inventory_update_items`,
`inventory_copy_items` and `inventory_link_items`, each reserve the job's place
in [`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md)
before the job is built so a refused packet allocates nothing, and post the job
to `enqueue_inventory_op`; the two posts a worker of those jobs makes back,
`op_delivery` and `op_job_done`; and `Scene::deliver_op_delivery`, which seats
one answer on the editor's own viewer through the two arms the pin's two reply
sites are and nothing else.

`src/frame.rs` carries the `mod` line, the `Request::OpDelivery` and
`Request::OpJobDone` declarations with their two dispatch arms in name order, the
three arms `enqueue_inventory_op`'s job match grows, and no body. The jobs and
their payloads are `crate::inventory_ops`' — the same module Q854's move and
Q855's removals travel in, under the same bound and on the same one queue — and
the worker is `crates/ferroan-region/src/inventory_ops_drive.rs`, so nothing here
tests a permission, a mask or a field: the frame's half decides nothing the pin's
frame-side code does not leave to the scene.

The file carries the two Ferroan lines and not a port header, and the reason is
the same one Q855 gave for `crates/ferroan-scene/src/inventory_ops.rs`: no C#
method's branches, order or replies are reproduced here. An admission is a slot
and a queue post, and `deliver_op_delivery` is a match over Ferroan's own
`OpDelivery` enum whose two arms call writers this crate already has —
`inventory_transfer::bulk_update_element` and `create_update::create_update_packet_with`.
The C# is cited as reference at each arm and credited in
[notice/q912-inventory-edit-copy-link-port-follows.md](../../../notice/q912-inventory-edit-copy-link-port-follows.md).

The feature's own entry is
[entries/inventory-update-copy-link-q912.md](inventory-update-copy-link-q912.md),
which holds the circuit's three decodes, the bound, the delivery and the
recording.