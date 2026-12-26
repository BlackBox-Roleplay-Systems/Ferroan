## The crossing dress

The frame's crossing leg is a second area of `src/frame/scene_attachments.rs`,
the file Q571c's attach path already named for it (Q571i): the pin's
`CopyAttachments` in the two directions a hop crosses — the sender at
`AttachmentsModule.cs` 315–345 and the receiver at 347–397 at Pin10
`7dbaf74dd6` — over the landing chain the fixture's own header names:
`IncomingAttechments` (`Scene.cs` 3217–3230), `HandleIncomingAttachments`
(`EntityTransferModule.cs` 3147–3172), `AddSceneObject` (3240+) and
`AttachObject` (594–601), with `DeleteAttachmentsFromScene` (576–593) ahead.

The departure answer is the sender. `Request::Departure`'s arm collects the
wearer's worn groups through `Scene::crossing_attachments` and answers them on
`Departure.attachments`; the clone the pin's 327–331 writes leaves the
originals intact — the fixture's `originals-intact True`, and a failed hop
leaves the avatar dressed where it was. The pin's `InTransitScriptStates` leg
(325, 336–338 — cleared, filled one snapshot per worn group, restored only
from the two failure paths) has no counterpart: Ferroan holds no per-object
script state (P4.22), so there is nothing to clear, fill or restore, and the
fixture's `in-transit 2` is the pin's census alone
([docs/found/Q571i.md](../../../docs/found/Q571i.md)).

The landing is the receiver. The region's `SceneCall::Complete` carries the
stored `ReturnPose` and its list to `complete_hop`, and the `Complete` arm
lands what arrived after the pose is stored and before the `Arrive` that
follows, through `apply_crossed_attachments`: the old dress is deleted first
through the door this area already carries (`delete_attachments_from_scene`,
Q571h's `src/frame/scene_attachment_save.rs`), then each element's `sog` is
decoded at frame time and, past the owner filter, attached through the one
existing door — `AttachObject` into `AttachToAgent` (1122–1181), whose
attach-offset writes (1147–1148) the port's `attach_root_writes` twins. An
element that will not decode is refused alone with a log, where the pin's
`Unpack` throws the whole batch at its caller (`ChildAgentDataUpdate.cs` 901);
a group of another owner never lands. The five divergences from the pin — the
estate-ban gates, the inert `GotAttachmentsData` flag, the `region.objects`
spend per element, the inert wire `modified` mark and the duplicate refusal
that skips the element alone — are named by the receiver's own doc comment and
recorded in [docs/found/Q571i.md](../../../docs/found/Q571i.md).

`CrossAttachment` is the scene's copy of ferroan-client's wire type — the four
keys `ChildAgentDataUpdate.Pack` (574–598) writes per worn attachment and
`Unpack` (892–908) reads back — and the region's `scene_call` bridges the two.
The bound on what one payload may carry, `MAX_CROSS_ATTACHMENTS` (152), lives
in `src/attachments.rs` beside `MAX_AGENT_ATTACHMENTS` and is spent by the
region before the first decode
([`region.cross-attachments`](../../../docs/limits/region.cross-attachments.md));
the landing's per-element `region.objects` spend rides D42's id on the
"cross-attach" route and owes no row of its own.

Three things rode along with the landing. `root_of_uuid` in `stored_scene.rs`
now falls through to the runtime layer when the stored row it finds describes
nothing — a group a delete left the region with — because the landing's
duplicate gate reads it beside the element it refuses, and a stale row that
answered absent beside the runtime twin would let a second element of the same
batch land; the crossing back is exactly the shape that exposes it, the
delete-first taking the old dress out and the new group arriving with the same
uuid. The real-login flag that
separates a crossing landing from an inventory rez is agreed with Q571e
structurally: the crossing dress lands through the `Complete` arm, the stored
rows live only on the login path, and nothing re-rezzes a crossed avatar's
dress today. And the fixture's landed `group-position` is the pin's getter
answering the wearer's position, not the field underneath it
(`SceneObjectPart.cs` 873–925), so the comparison reads it for shape and
compares nothing against it.

The tests are `src/frame/tests/crossing_attachments.rs`: fourteen unit cases —
the sender's attach offset into the clone root, the written offset it carries
once the pin's position write has parted the two fields, the changed mark and
the bare presence's empty departure answer; the landing through the `Complete`
arm; the crossing back that replaces the dress and never doubles it; the other
owner's element, the undecodable `sog`, the duplicate uuid, the stale row
beside the runtime twin, the plain arrival, the failed attach, the peer's
script state and the Ferroan-to-Ferroan hop that leaves the worn dress on the
far side — and the replay `the_crossing_outcomes_match_the_crossing_oracle`,
which runs the fixture's seven cases in order through the frame's doors,
comparing the ten keys the recording carries for this side and naming the
thirteen it cannot in `CROSS_SKIPPED` with their reasons, the case count and
the key coverage asserted in both directions. The fixture is
[fixtures/attachments/crossing.txt](../../../fixtures/attachments/crossing.txt),
recorded by [tools/attachments-oracle](../../../tools/attachments-oracle/README.md)
over two real test scenes; the wire half is compared by
[ferroan-region's replay](../../ferroan-region/entries/crossing-attachments-q571i.md).
