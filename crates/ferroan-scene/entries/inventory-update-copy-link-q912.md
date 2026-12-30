## The viewer's own inventory edits (P5.118, Q912)

Three packets complete Q854's survey row on the viewer's own inventory:
`UpdateInventoryItem` (266), `CopyInventoryItem` (269) and `LinkInventoryItem`
(426). Outfits are made of links, so clothing depends on the third; the fourth
packet the row names, `ChangeInventoryItemFlags` (271), stays without an arm and
that is parity and not a gap, for the reason Q854 recorded and the recording's
`inventorySubscriptions` block still holds.

The circuit decodes each the way its handler reads it.
`LLClientView.HandleUpdateInventoryItem` (`LLClientView.cs` 10479-10509 at Pin10
`7dbaf74dd6`) loops the packet's `InventoryData` blocks at 10485 and builds one
`InventoryItemBase` per block from the fourteen fields it assigns at
10489-10502, raising `OnUpdateInventoryItem` once per block with that block's own
`TransactionID` and `ItemID`. Seven of 266's block fields are read by nobody:
`CallbackID`, `CreatorID`, `OwnerID`, `BaseMask`, `OwnerMask`, `Type` and `CRC`
are on the wire and the handler reads none of them, so Ferroan decodes them and
carries them no further — a test fills all seven with values no read field holds
and requires none of them to reach the post. `HandleCopyInventoryItem`
(10511-10523) raises the five arguments at 10519-10521 with
`Util.FieldToString(datablock.NewName)` as the new name, and
`HandleLinkInventoryItem` (10429-10442) raises eight at 10432-10441 in the
reverse of the wire's order — `InvType` at 10439 before `Type` at 10440 — over a
`Single` block, so a link packet always carries one. Each block's two `Variable 1`
strings go through the same `field_to_string` the offer's sender name and the
move's name ride, which drops the field's last byte whatever terminated it: a
viewer sending `b"Secon"` means `Seco`. The agent is the circuit's and never one
the packet named, for the reason Q854's move gives — the template's
`NeedValidateIDs` check has already dropped a packet whose `AgentData.AgentID` or
`SessionID` is not this circuit's — and a copy's `OldAgentID` is carried to be
compared by the worker and not to be trusted as an agent. Each packet is one
`SceneCall` and one job however many blocks it holds.

The frame's half is a door and a bound, and both are Q854's.
`TerrainFrame::inventory_update_items`, `inventory_copy_items` and
`inventory_link_items` admit onto the region's inventory worker through
`enqueue_inventory_op`, bounded by `INVENTORY_OP_JOBS` (16) and reporting as
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md):
a `MoveSlot` reserved before the job is built, counting jobs admitted *and not
yet answered*, freed when the frame applies the job's last delivery. A move, a
removal, an edit, a copy and a link compete for the same places, so neither
starves the other's queue. A full bound refuses the job with the readout and a
closed one drops it with a log line naming the actor and the count, and neither
tells the viewer. The bound counts the packet and not its blocks, as it counts a
move's packet and not its rows.

The answers come back as `Request::OpDelivery` and
`Request::OpJobDone`, and `Scene::deliver_op_delivery` seats the first with two
arms and nothing else. `Bulk` is `remoteClient.SendBulkUpdateInventory(item)` at
`Scene.Inventory.cs` 1157, reached only from the `sendUpdate` branches and only
when the block's `TransactionID` is zero, and it is the same writer and the same
queueing a move's row uses: one `BulkUpdateInventory` element on the editor's own
viewer with a transaction the frame draws (`EventQueueGetHandlers.cs` 474,
`transationID ?? UUID.Random()`), one element per post and not the job's in a
loop, because the pin sends each where it decides to send it. `CreateUpdate` is
`remoteClient.SendInventoryItemCreateUpdate(item, callbackID)` at 1777, on the
arm of `CreateNewInventoryItem` where `AddInventoryItem` answered true at 1775,
and unlike a move's element it is a packet of its own: 2867-2918 builds an
`UpdateCreateInventoryItem` (267) and `OutPacket`s it at 2917. The block's
`CallbackID` is the viewer's — 10519 and 10436 pass it through — and that is the
one difference from Q213's copy reply (371, 325), whose callback id is a fixed
zero; `create_update_packet_with` carries it and `create_update_packet` keeps the
two-argument form's zero for the three callers that predate Q912. The item is the
one the service holds **after** the add, so its folder is the folder
`Scene.AddInventoryItem` (614-672) left it in when a fallback moved it, and the
`ChangePlacement` packets that move would buy have no Ferroan path yet. A job
that delivered nothing posts no completion and frees its place in the worker
instead, as a removal's does.

The packet's own sizes need no bound and get no limit id. `InventoryData` is a
variable block list and `Reader::block_count` (`crates/ferroan-protocol/src/lib.rs`
324-332) reads its count as one byte, so one packet holds at most 255 blocks and
each of their `Variable 1` strings at most 255 bytes (`Reader::var1`, 304-308);
426's block is a `Single`. What Ferroan bounds is how much work the region holds
at once, and that bound is Q854's.

The recording is `fixtures/give/cases.json`'s `updates`, `copies` and `links`
arrays, driven by `inventory_ops_drive.rs`'s three replays over a mock inventory
service: the call order, the principal on every read and write, the merged row
each write posts term by term, the bulk elements and the create-updates the pin
told its viewer about. The circuit's decodes are held by
`crates/ferroan-client/src/circuit_tests.rs`, the frame's admissions, bound and
delivery by this crate's
`an_inventory_edit_is_admitted_and_its_bulk_answer_seated`, and the whole chain
over a real circuit and a real viewer's socket by the region's
`the_three_edit_packets_over_a_real_circuit_are_spent_by_a_running_inventory_worker`.
[docs/found/Q912.md](../../../docs/found/Q912.md) carries the divergences and
what is open, and the region's
[inventory edit worker entry](../../ferroan-region/entries/inventory-edit-worker-q912.md)
holds the scene methods' own halves.