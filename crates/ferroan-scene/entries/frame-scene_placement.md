## `src/frame/scene_placement.rs` (Q941)

Q941 (P5.120) wrote this module into `src/frame/` as a feature file and not a split
of a banner, and `frame.rs` carries three lines of it and nothing else: the `mod`
line, the `Request::InventoryPlacement` declaration and its dispatch arm. It holds
`Scene.ChangePlacement`'s (`Scene.Inventory.cs` 674-688) three viewer messages,
which Ferroan used to log at the one place a refused add's fallback chose a folder
for an item.

`TerrainFrame::inventory_placement` is the door for a caller that holds no place on
the region's job queue and no captured circuit of its own — the take's copy in
`take_drive.rs`, and any other path that reaches the shared add outside Q912's
three edits. `Scene::deliver_placement` is the `Request` arm: 676-677's gate, which
reads `GetScenePresence(item.Owner)` and sends nothing when the owner has no seated
viewer. `Scene::write_placement` is 681, 682 and 686 in the pin's order from one
[`PlacementNotice`](placement-q941.md), and it is the only place the three are
written, so no reader can see the alert before the two elements that name the same
folder.

The recipient is the item **owner's** seated viewer and the session is that viewer's
own, which is what 676-679 and `LLClientView.cs` 13574 say and is deliberately
**not** the circuit Q912's FIX 6 captures. FIX 6 is about the reply: 1777's
`UpdateCreateInventoryItem` takes `remoteClient` and never re-resolves it, so the
create arm of [`OpDelivery`](../src/inventory_ops.rs) sends on `OpAnswer::circuit`. `ChangePlacement` is not a reply and takes no
`remoteClient` — it resolves the presence and the client itself, where it runs — so
writing on the arriving circuit would name a session that is not the one 13574
writes whenever the two differ, which is every time another agent's item is moved.
The session reaches the feed at attach instead:
[`TerrainFrame::new_feed_for`](../src/frame.rs) is the only production builder of a
viewer's feed and `circuit_dispatch.rs`'s attach site hands it the circuit's
`session_id`.

681 and 682 end in `eq.Enqueue` (`LLClientView.cs` 13586, 13699) and ride the
agent's event queue through the region-installed sink, which is
[`Scene::emit_event`](../src/frame.rs); 686's `SendAgentAlertMessage` ends in
`OutPacket` (12970) and rides the client's own connection, which is
[`ViewerFeed::send_avatar_packet`](../src/terse.rs). 682's transaction is 13632's
`UUID.Random()`, drawn per element, so it is drawn here and not carried by the item.