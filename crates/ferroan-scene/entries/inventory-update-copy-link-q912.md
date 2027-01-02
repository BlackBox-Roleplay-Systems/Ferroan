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

The frame's half is a door, an admission and a bound, and the bound is Q854's.
`TerrainFrame::inventory_update_items`, `inventory_copy_items` and
`inventory_link_items` each **take the job's place** — a `MoveSlot::take` on the
posting thread, before the packet is built into a job — and post
`Request::InventoryEdit` carrying that slot; the frame thread's
`Scene::admit_inventory_edit` reads the circuit attached to `agent` **at that
moment**, stamps it into the job the carried slot has already reserved a place
for, and queues it through `send_inventory_op`. The two halves split on one
asymmetry: the counter is an `Arc<AtomicUsize>` any thread may take, while
`Scene::viewers` is that thread's own state (D39) and the frame keeps one source
of truth for it and no thread-safe mirror — so the only moment the arriving
circuit can be read is the moment of admission, and the only moment the place can
be held is the moment of the post. A place taken only on the far side would leave
the queue in front of the frame unbilled, `TerrainFrame::request` being an
unbounded send. The bound is `INVENTORY_OP_JOBS` (16), reported as
[`region.inventory-op-jobs`](../../../docs/limits/region.inventory-op-jobs.md):
the `MoveSlot` counts jobs admitted *and not yet answered*, and **every answer a
job posts holds that one place with it**, cloned in from the job and not taken
again, so the count moves once per job and not once per answer and the place
comes back with its last holder (Q912 FIX 5).
A move, a removal, an edit, a copy and a link compete for the same places, so
neither starves the other's queue. A full bound
refuses the job with the readout and a closed one drops it with a log line naming
the actor and the count, and neither tells the viewer. The bound counts the
packet and not its blocks, as it counts a move's packet and not its rows. No
second bound is introduced by either review finding: holding the place until the
frame has consumed the answer is what the place was always for.

The answers come back as **one owned value**, `Request::OpAnswer` carrying
`crate::inventory_ops::OpAnswer` — the circuit the packet arrived on, the payload
and the job's place — and `Scene::deliver_op_answer` seats it with three arms and
nothing else. The worker posts one value per thing it sends, in the order the pin
sends them, and **every one of those values holds the job's place**, so the place
is free only once the frame has consumed the last of them. That is what covers
the cancellation window: an edit posts a block's answer and then runs the blocks
behind it, the region's shutdown aborts that worker wherever it has got to
(`crates/ferroan-region/src/startup.rs` 3771), and a place only the worker held
would be freed by the abort while the frame still held the answers it had posted.
A job that sends nothing posts nothing and frees its place itself. `Bulk` is `remoteClient.SendBulkUpdateInventory(item)` at
`Scene.Inventory.cs` 1157, reached only from the `sendUpdate` branches and only
when the block's `TransactionID` is zero, and it is the same writer and the same
queueing a move's row uses: one `BulkUpdateInventory` element on the editor's own
viewer with a transaction the frame draws (`EventQueueGetHandlers.cs` 474,
`transationID ?? UUID.Random()`), one element per post and not the job's in a
loop, because the pin sends each where it decides to send it. This is the one arm
that does not ride the captured circuit, and the reason is that Q912 FIX 6 does
not reach it: the element is queued through `Scene::emit_event` and the
region-installed sink it calls (`crates/ferroan-region/src/startup.rs` 2257,
`caps.enqueue_raw_for`), a resolution path of its own and not `Scene::viewers`,
so there is no viewer lookup for a reconnect to slip between — and the pin's
`SendBulkUpdateInventoryItem` is the same, handing the element to the event queue
module and not to a packet of the client's. `CreateUpdate` is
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
`ChangePlacement` packets that move would buy have no Ferroan path yet.
`FailedToCreate` is the third arm, `m_dialogModule.SendAlertToUser(remoteClient,
"Failed to create item")` at 1781 on the arm where the add answered false, and it
is a delivery of the job's own and not a second door (Q912 FIX 5): it used to
leave through `TerrainFrame::viewer_alert` while the job's `delivered` flag stayed
false, so an alert-only copy or link freed its place at once and the alert sat on
the frame's unbounded request channel. The two packet arms seat on the captured
circuit and not through `Scene::send`, which resolves by agent id when the packet
leaves (Q912 FIX 6); a job whose circuit is `None` — no viewer attached at
admission — sends nothing, as `LLClientView.OutPacket` does with no circuit. A job
that sends nothing posts no answer and frees its place in the worker itself, as a
removal's does.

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
told its viewer about, and — since Q912 FIX 5 made the alert a delivery — the
count of the adds the service refused, each of which must answer with one
`FailedToCreate` and no more. The replays name the recording's cases exactly:
`recorded_edit_cases` holds an array's replayed names and its listed names
together to the fixture's whole case set, so a case in neither list reddens
instead of being dropped in silence, a case both replayed and listed reddens,
and a listed case's reason has to name the item that owes it. That list held one
`links` case and **Q941** emptied it:
`link-the-first-add-is-refused`, whose pin answers a refused first add with
`Scene.AddInventoryItem`'s own folder resolution (658–662) and then
`ChangePlacement`'s four packets — a `getFolder` for the parent (680),
`removeInventoryItems` (681), a two-array bulk update (682) and the alert naming
both folders (686) — none of which had a Ferroan path until Q941 built them in
`take_drive::placement_notice`, which this road posts off `AddOutcome::Moved`.
All seven `links` cases are replayed and the list is empty; it stays with its
two assertions, because a case both walked and listed reddens and a listed
reason that names no item reddens. `link-into-a-nil-folder` walks
`Scene.AddInventoryItem`'s second fallback (638–650) and is FIX 3's witness: its
destination is zero and its asset type 24 is not a folder type, so 628's
`Enum.IsDefined` gate keeps the type lookup out and the item lands in the root
the service names, which the create-update then carries.
`link-lsl-creation-restricted-to-administrators` is FIX 8's, and the one case
whose settings the replay reads off the recording: its rig registered
`DefaultPermissionsModule` rather than a fixed-answer handler, so what it
records is the module's own rule at `PermissionsModule.cs` 2478–2488 and not a
stub's, and the replay runs that same enforcement — the LSL clause, the grid
clause live, and the level off the seated viewer's controller — comparing the
recording's four empty arrays directly. The circuit's decodes are held by
`crates/ferroan-client/src/circuit_tests.rs`, the frame's admissions, bound and
delivery by this crate's
`an_inventory_edit_is_admitted_and_its_bulk_answer_seated`, the review's
findings by this crate's
`a_failed_create_holds_its_place_until_the_frame_has_sent_the_alert` and
`a_cancelled_copy_keeps_its_place_until_the_frame_has_consumed_what_it_posted`
(FIX 5) and
`a_reconnect_during_a_slow_write_leaves_the_old_callback_with_the_old_circuit`
(FIX 6), the two folder roads by the region's
`a_copy_whose_type_folder_answer_names_no_folder_stops_before_the_root_and_the_write`
and
`a_copy_whose_root_folder_answer_names_no_folder_stops_before_the_write` (FIX 2),
and the whole chain over a real circuit and a real viewer's socket by the
region's
`the_three_edit_packets_over_a_real_circuit_are_spent_by_a_running_inventory_worker`.
[docs/found/Q912.md](../../../docs/found/Q912.md) carries the divergences and
what is open, and the region's
[inventory edit worker entry](../../ferroan-region/entries/inventory-edit-worker-q912.md)
holds the scene methods' own halves.