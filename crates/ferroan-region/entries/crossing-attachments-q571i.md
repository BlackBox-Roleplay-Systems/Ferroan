## The crossing leg's wire

The region's half of the crossing dress (Q571i) is the wire at both ends of
the hop: what leaves in the `UpdateAgent` PUT and what arrives, bounded before
the first decode. The frame's two legs are
[ferroan-scene's crossing entry](../../ferroan-scene/entries/crossing-attachments-q571i.md).

Outbound, `AgentData` carries `attach_objects`. The departing frame answers
the worn list on its `Departure` call, `source_hop`'s `agent_update` copies it
onto the request, and `pack_update` writes the array the way
`ChildAgentDataUpdate.Pack` (574–598 at Pin10 `7dbaf74dd6`) does: one map per
worn attachment with `sog`, `extra`, `modified` and `state`, the array written
while the list is non-null, right before `parent_part` — between `cb_uri` and
`parent_part` in the pin's own write order, the callback key present only when
the request carries one. An empty list packs no key, which is how the pin's
null list packs, and the module's JSON omits the default scalars the way the
pinned serializer writes them, so a wire entry's key list carries `modified`
and `state` only when they are not the defaults.

Inbound, `apply_agent_data` parses `attach_objects` before the presence is
resolved and before any other field is applied — `AgentData.Unpack`
(892–908) reads the array at the PUT, and Ferroan bounds the array's own
length there too: `MAX_CROSS_ATTACHMENTS` (152, ferroan-scene's
`attachments.rs`), reported hard through
[`region.cross-attachments`](../../../docs/limits/region.cross-attachments.md).
A past-the-bound payload rides on with no attachments, so the arrival
completes the way an arrival with none does; an element that is not a map is
skipped the way `Unpack` skips it; and a missing or invalid `sog` refuses its
element alone, where the pin's `info["sog"].AsString()` on a missing key
throws and takes the whole `Unpack` with it
([docs/found/Q571i.md](../../../docs/found/Q571i.md)). The parsed list rides
the `ReturnPose` on the child slot — the blob an arriving `AgentData` keeps
until the serve publishes that tree — and the circuit's `Complete` call hands
the stored pose and its list to the frame as a `HopReturn`, through the
`scene_call` bridges `cross_attachments` and `departure_attachments`, one per
direction.

The tests are the bound's own cases in `simulation.rs`
(`the_crossing_bound_reads_the_same_way_in_parse_and_on_the_wire`), the pack
keys in `simulation_client.rs` (`the_worn_dress_packs_with_the_pins_four_keys`
and `an_unworn_dress_packs_no_key`), the returning update in `source_hop.rs`
(`the_departure_attachments_ride_the_returning_update`), one `attach_objects`
line in the inbound fuzz, and the fixture replay
`the_attachment_leg_matches_the_crossing_oracle` in `simulation_client.rs`,
which compares the wire half of
[fixtures/attachments/crossing.txt](../../../fixtures/attachments/crossing.txt)
over the two sender cases — the `attach_objects` slot, each entry's key list
after the default-drop, the markers, the round trip and the wire-key delta
between the fixture's two — the recording's receiver half belonging to the
frame side's replay.
