## the refused add's placement messages (Q941)

Q941 (P5.120) put `Scene.ChangePlacement`'s three viewer messages
(`Scene.Inventory.cs` 674–688) on every road that reaches `Scene.AddInventoryItem`'s
folder fallback (614–672), where Ferroan logged the new location and sent nothing.

`take_drive.rs`'s `add_inventory_item` now answers `AddOutcome` and not a boolean:
`Added` for a store that took the folder the caller named or for one with no folder
to name (657's `IsNotZero`), `Moved { folder }` for the fallback that did (661), and
`Refused` for the two adds that both failed. The boolean it replaces was the pin's
own answer and every caller discarded it, so the outcome is what the three messages
are gated on and the discard is unchanged. `take_drive.rs`'s `placement_notice`
resolves 676–679's seat first — [`TerrainFrame::placement_seat`](../../../crates/ferroan-scene/src/frame/scene_placement.rs)
answers the owner's own feed before 680's read, which is the pin's order, and a
closed 677 gate answers no seat, no notice and no 680 read at all (Q941 FIX 3) —
then performs 680's `InventoryService.GetFolder(f.Owner, f.ParentID)` and answers
`None` for the parent on a failure, which is what
`XInventoryServicesConnector.cs` 630–647 does by catching and returning null; the
parent's name is then simply absent from 683–685's sentence and the item is still
placed.

Six roads post the notice and then their own reply, in that order, so the frame
writes 681, 682 and 686 before packet 267 as 661 does: `take_drive.rs`'s
`copy_bundle` (the take's copy, through
[`TerrainFrame::inventory_placement`](../../../crates/ferroan-scene/src/frame/scene_placement.rs),
because a copy holds no job place and no captured circuit of its own),
`buy_drive.rs`'s `copy_job` and `contents_job` (the buy's two adds),
`give_drive.rs`'s `give_service` (the give's store, Q941 FIX 1: the trio rides
between the add 1431 called and the no-copy removal 1433–1440, the order
661-inside-the-add gives, and the give's own answer follows through `give_done`),
`inventory_ops_drive.rs`'s `move_task_item_job` (the drag out of an object,
Q941 FIX 2: the trio rides between the add 2067 called and the reply 714 sends,
the order 661-inside-the-add gives, and the 2069 removal follows the reply), and
`inventory_ops_drive.rs`'s `remove_task_item_job` (the delete out of an object,
Q917 FIX 1: `RemoveTaskInventory` reads the Trash folder at 1916 and calls
`MoveTaskInventoryItem` at 1922, so the same 2067 add is reached and the trio
rides between it and the 714 reply, with the 1931 removal following the reply).
The seventh road is Q912's edit worker: `inventory_ops_drive.rs`'s
`create_new_inventory_item`
matches the three outcomes and sends
[`OpDelivery::Placement`](../../../crates/ferroan-scene/src/inventory_ops.rs) ahead
of `OpDelivery::CreateUpdate`. That arm deliberately does **not** ride the circuit
Q912's FIX 6 captured — see
[`frame/scene_placement.rs`](../../../crates/ferroan-scene/entries/frame-scene_placement.md)
for why, in short, because 661 re-resolves the presence and the client where it
runs — before 680's read — and FIX 6 is about a reply that takes `remoteClient`.
The seat it resolved rides the notice as an `Arc<ViewerFeed>` (Q941 FIX 3), so the
three write on the seat 679 saved and not on whichever seat holds the owner when
the delivery lands.

Six cases drive the take, the buy's two posts, the give's one, the drag's one and
the delete's one,
because a frame
with no viewer seated drops what it is posted and the recorded link case was the
only one that reached 661:
`a_refused_take_add_tells_the_owner_where_it_landed_before_the_reply` in
`take_drive.rs`,
`a_refused_first_buy_add_tells_the_buyer_where_it_landed_before_the_reply` and
`a_refused_first_contents_add_tells_the_buyer_and_answers_no_item` in `buy_drive.rs`,
`a_refused_give_add_tells_the_recipient_where_it_landed` in `give_drive.rs`, and
`a_refused_first_drag_add_tells_the_mover_where_it_landed_before_the_reply` and
`a_refused_first_delete_add_tells_the_remover_where_it_landed_before_the_reply` in
`inventory_ops_drive.rs`.
Each seats the item's owner over a feed carrying a circuit's session, installs the
sink the region installs at startup, and reads back the two elements and the packets
— what they witness is the road (676's owner, 13574's session, the order ahead of
the caller's own answer — packet 267 on the take, buy, drag and delete roads, the removal the
give's service log shows between the second `ADDITEM` and the `DELETEITEMS` — the
two folder names 683 and 685 compose) and not the elements' bytes,
which [`placement.rs`](../../../crates/ferroan-scene/src/placement.rs)'s own tests
carry.

The contents case is the one shape that posts the trio with **no** packet 267 behind
it: `MoveTaskInventoryItems`'s per-item loop (`BuySellModule.cs` 2264–2277) names no
`SendInventoryItemCreateUpdate`, so the three are the whole of what the buyer is told
about an item a fallback moved. Its snapshot is the recording's own
(`contents-buy-stranger-moves`, three task items) with 616's add refused for the
first alone, which is what makes the element count a comparison and not a constant:
one item takes 658–662's fallback and posts, the other two are `Added` and tell the
viewer nothing, and 682's element names the folder the fallback resolved and not the
new folder 2260 had built the item in.

`circuit_dispatch.rs`'s attach site now builds the viewer's feed with
[`TerrainFrame::new_feed_for`](../../../crates/ferroan-scene/src/frame.rs), which
carries the arriving circuit's `session_id`, so the `SessionId` 13574 writes is the
session of the connection that held the item owner when the seat was resolved and
not a nil. The three cases above
build their own seats and so cannot witness that hand-off, which is why
`the_removal_a_refused_add_owes_over_a_real_circuit_carries_that_circuits_session` in
`main.rs` exists beside Q912's rig: it seats the viewer by logging it in over a real
circuit — nothing in the test names a session — then walks a 426 whose 616 add the
stub refuses, and reads 681's element off the sink the region installs. Reverting
the attach site to `new_feed()` writes `<key>SessionID</key><uuid />` and reddens
it alone; the two
worker cases and `terse.rs`'s feed test stay green either way, the first because they
call `new_feed_for` themselves and the second because it builds feeds through
`sharing` and `with_session`. The seat's timing has a witness of its own —
`the_removal_keeps_the_session_of_the_seat_saved_before_the_parent_read_when_the_owner_reconnects_during_it`
(Q941 FIX 3): it seats the viewer, walks a refused add whose 680 read the stub
holds on a semaphore, attaches a replacement seat while that read waits, and
asserts the removal element keeps the session of the seat saved before the read.
Code that resolved the feed at delivery reddens it with the replacement's session.
No new bound comes with any of it: the two folder names
are inventory replies already bounded by
[`inventory.row-bytes`](../../../docs/limits/inventory.row-bytes.md) and
[`inventory.fields`](../../../docs/limits/inventory.fields.md), and the alert's
leading slash and 255-byte cut are the client stack's, as
[`circuit.rs`](../../../crates/ferroan-client/src/circuit.rs)'s `Alert` variant
already documents (`Util.cs` 2880–2883 cuts the field to 255 and the packet's field
is 256 bytes, the extra being the null).

`give_drive.rs` kept its own add and kept not sending the three until Q941 FIX 1
closed the difference the measurement named: 661 is not gated by the `trigger`
test, so the pin does send them on a give's fallback, and 1431 discards the
boolean but not what 661 sends. `give_service` now matches the add's outcome —
`GiveAdd`'s `Stored`, `Moved { folder }` and `Refused`, the pin's own `bool`
refined into what 661 needs beyond it — and posts the trio through the same
notice before the no-copy removal runs, and
`a_refused_give_add_tells_the_recipient_where_it_landed` witnesses the road: the
refused first store, the fallback, the seated recipient's two elements and alert,
and the no-copy source still removed after, with the mutation check behind the
test — reporting the fallback as a refusal reddens it alone, which is the
pre-fix behaviour. What the pin does on this road is still odd —
`originalFolder.IsNotZero()` being true on every path that reaches 661 because
1398–1421 has just filled the folder in, so the recipient is told to remove an
item it never received — and that is reproduced, not fixed; see
[docs/found/Q941.md](../../../docs/found/Q941.md).

`inventory_ops_drive.rs`'s `move_task_item_job` — the drag out of an object, Q915's
road, merged as #1219 — was the review's FIX 2. It handled the add's `Err` and
discarded its `Ok`, the shape the pin's own 713 has over the `bool`, but where 713
discards the answer and not what 661 sends inside the add, Ferroan's add answers
`AddOutcome` and nothing on that road spent its `Moved`. The arm now matches the
outcome: `Err` ends the job through the throw path as it always did (847 and 713
catch nothing), `Moved { folder }` posts the trio through the same notice — the
seat resolves before 680's read, as FIX 3 established — ahead of the reply, and
`Added` and `Refused` ride as before.
`a_refused_first_drag_add_tells_the_mover_where_it_landed_before_the_reply`
witnesses the road over the mock service: the refused first store, the fallback's
type-folder and root reads, the seated mover's two elements and alert, and the
packet 267 after, the order 661-inside-the-2067-add gives. The mutation check
behind the test: never spending the outcome reddens it at the method sequence's
missing `GETFOLDER` — 680's read is what only `placement_notice` makes — which is
the pre-fix behaviour. The 2069 removal is the frame's `move_task_item_done`,
posted after the reply on the same channel; over the test's bare frame the
completion finds no part and returns silently, and the removal over a real part is
Q915's own witness.

The delete out of an object is the same road reached a second way, and Q917's FIX 1
is what closed it. `RemoveTaskInventory` (`Scene.Inventory.cs` 1899–1944) reads the
Trash folder at 1916 and calls `MoveTaskInventoryItem` at 1922, which reaches the
2067 add above, so 661 runs inside it here too and the pin's three go out before
711–715's reply and before 1931's removal. `remove_task_item_job` tested the add's
`Err` and dropped its `Ok` — the same shape as the drag's, and for the same reason
it compiled and went unnoticed through the join and the repair after it. The arm
now matches the outcome exactly as the drag's does, and
`a_refused_first_delete_add_tells_the_remover_where_it_landed_before_the_reply` is
its twin over the mock service: 1916's Trash read, the refused first store, the
fallback's type-folder read, the seated remover's two elements and alert, and the
packet 267 after. The mutation check behind it is the drag's — never spending the
outcome reddens it at the method sequence's missing `GETFOLDER`, which is the
pre-fix behaviour the review measured as 0 elements and 1 packet. One mock knob
answers both `GETFOLDERFORTYPE` reads, so the item is refused for the Trash folder
and the fallback stores it in the same folder, and 639–643's root is never reached;
the 1931 removal is the frame's `remove_task_item_done`, which over the test's bare
frame finds no part and drops.

The review's FIX 5 made the order itself a witness. Its isolated mutation — posting
1777's create reply immediately before 661's trio on the moved arm — passed both
`every_recorded_link_replays` and
`the_removal_a_refused_add_owes_over_a_real_circuit_carries_that_circuits_session`:
the replay filtered placements, alerts and create replies into three separate lists
whose counts each held under the inversion, and `wait_decoded` discards every packet
whose id is not the one it waits for, so a reply posted first passes it exactly as
the pin's order does. Both now compare against the recording's own order. The replay
maps each `OpDelivery` to the viewer-message names the recording interleaves with
its service calls — one `Placement` is `removeInventoryItems`, `bulkUpdateArrays`
and `agentAlert` in that order, 681, 682 and 686 riding the one notice,
`FailedToCreate` is 1781's alert and `CreateUpdate` is 1777's reply — and compares
the sequence against the recorded calls, so the inversion reddens at
`link-the-first-add-is-refused` even where every count below still holds. The
circuit test drains the socket after its sink clear and then reads 686's
`AgentAlertMessage` and 1777's 267 in arrival order, asserting the alert is first.
The mutation check behind both: the inverted arm reddens each at its own order
assert and neither at any count.

The review's FIX 4 and FIX 6 turned the two elements' bytes into a comparison. The
placement bulk element wrote an empty description as the give encoder's
`<string></string>` while the pin's writer at `LLClientView.cs` 13683 reaches the
**string** overload (`LLSDxmlEncode.cs` 671–684) and writes `<string />`;
[`placement.rs`](../../../crates/ferroan-scene/src/placement.rs)'s `text_element`
now carries that form and the give's encoder is left serving its own overload. The
fixture stored only the queue count and so passed with the difference; the rig's
`WriterHarness` now drives a real `LLClientView` over the scene's event queue for
the two fallback cases and records what 13585 and 13699 enqueue as
`placementBodies`, the four varying fields — the item id, the per-element
transaction, the CRC and the date — tokenised and everything else, including 13574's
`SessionID` and the two string forms, literal. `every_recorded_link_replays` and
`every_recorded_copy_replays` rebuild both elements off the notice with the arguments
`Scene::write_placement` passes, check each varying field Ferroan built before
tokenising it, and compare the two whole bodies in the pin's order — removal then
bulk update. Both replays seat the viewer over the rig's `WriterSession` constant
(`seated_session` in `inventory_ops_drive.rs`), so a seat built with `new_feed()`
writes `<key>SessionID</key><uuid />` and reddens the removal comparison alone; an
empty description spelled the other way, a swapped order or a field the pin's writer
does not carry reddens the byte comparison and nowhere else. FIX 6's copy case,
`copy-the-first-add-is-refused`, walks 661's fallback over a `RefuseFirstAdd` knob on
`ObserveCopy` and is replayed and byte-compared beside the link's. The create's own
refused-first-add case records the same four calls behind its second `addItem` and
no bodies. Q948's `every_recorded_create_replays` walks twenty-six of the
twenty-seven creates, and `create-the-first-add-is-refused` is the one this entry
owes: `finish_create` takes no frame and no `send` and folds `AddOutcome::Moved`
into `CreateEnd::Made`, so the create road — the same core 1745-1786 that
`create_new_inventory_item` ports, and 661 inside it — builds no notice for a
writer to drain, and the name is listed beside this item in `CREATE_NOT_YET`.