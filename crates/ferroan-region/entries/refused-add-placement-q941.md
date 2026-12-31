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
performs 680's `InventoryService.GetFolder(f.Owner, f.ParentID)` and answers `None`
on a failure, which is what `XInventoryServicesConnector.cs` 630–647 does by
catching and returning null; the parent's name is then simply absent from 683–685's
sentence and the item is still placed.

Three roads post the notice and then their own reply, in that order, so the frame
writes 681, 682 and 686 before packet 267 as 661 does: `take_drive.rs`'s
`copy_bundle` (the take's copy, through
[`TerrainFrame::inventory_placement`](../../../crates/ferroan-scene/src/frame/scene_placement.rs),
because a copy holds no job place and no captured circuit of its own), and
`buy_drive.rs`'s `copy_job` and `contents_job` (the buy's two adds). The fourth road
is Q912's edit worker: `inventory_ops_drive.rs`'s `create_new_inventory_item`
matches the three outcomes and sends
[`OpDelivery::Placement`](../../../crates/ferroan-scene/src/inventory_ops.rs) ahead
of `OpDelivery::CreateUpdate`. That arm deliberately does **not** ride the circuit
Q912's FIX 6 captured — see
[`frame/scene_placement.rs`](../../../crates/ferroan-scene/entries/frame-scene_placement.md)
for why, in short, because 661 re-resolves the presence and the client where it runs
and FIX 6 is about a reply that takes `remoteClient`.

Two cases drive the take and the buy posts, because a frame with no viewer seated
drops what it is posted and the recorded link case was the only one that reached
661: `a_refused_take_add_tells_the_owner_where_it_landed_before_the_reply` in
`take_drive.rs` and
`a_refused_first_buy_add_tells_the_buyer_where_it_landed_before_the_reply` in
`buy_drive.rs`. Each seats the item's owner over a feed carrying a circuit's
session, installs the sink the region installs at startup, and reads back the two
elements and the two packets — what they witness is the road (676's owner, 13574's
session, the order ahead of packet 267, the two folder names 683 and 685 compose)
and not the elements' bytes, which
[`placement.rs`](../../../crates/ferroan-scene/src/placement.rs)'s own tests carry.

`circuit_dispatch.rs` 1084 now builds the viewer's feed with
[`TerrainFrame::new_feed_for`](../../../crates/ferroan-scene/src/frame.rs), which
carries the arriving circuit's `session_id`, so the `SessionId` 13574 writes is the
session of the connection holding the item owner and not a nil. No new bound comes
with any of it: the two folder names are inventory replies already bounded by
[`inventory.row-bytes`](../../../docs/limits/inventory.row-bytes.md) and
[`inventory.fields`](../../../docs/limits/inventory.fields.md), and the alert's
leading slash and 255-byte cut are the client stack's, as
[`circuit.rs`](../../../crates/ferroan-client/src/circuit.rs)'s `Alert` variant
already documents (`Util.cs` 2880–2883 cuts the field to 255 and the packet's field
is 256 bytes, the extra being the null).

`give_drive.rs` keeps its own add and keeps not sending the three. Q941 measured
that rather than assumed it — 661 is not gated by the `trigger` test, so the pin
does send them on a give's fallback — and corrected the comment to say so. Closing
the difference is a behaviour change of its own; see
[docs/found/Q941.md](../../../docs/found/Q941.md).