## The inventory detach and the worn item's save

The inventory detach is `src/frame/scene_attachment_save.rs` (Q571h), a second
area of the split frame beside the ground detach's `src/frame/scene_detach.rs`
(Q571d): the pin's three ways a worn attachment leaves an avatar and the job the
first and the third leave behind. `DeRezAttachments` (546–574) saves every worn
group and clears the presence's list once past its loop, because 572 sits outside
the `foreach`, and is raised by `Request::Remove` for an agent that is not a
child, which is `Scene.RemoveClient`'s 4083. A clean logout and a dropped
circuit are the same door here, as they are in the pin: `TerrainFrame::remove`
and `remove_owned` both run `remove_if`, whose callers are the circuit's
disconnect dispatch and `ForgetPresence`, the viewer session's own end.
`DeleteAttachmentsFromScene`
(576–592) deletes every worn group and writes **nothing**, and is raised by both
arms of the scene's `moved_away`, which is `ScenePresence.HasMovedAway`'s 7590
before the parcel-hide return and 7626 past the kill loops.
`DetachSingleAttachmentToInv` (916–977) is the viewer-driven form, reached from
packets 113 and 397 through `Client_OnObjectDetach` (1505–1516) and
`Client_OnDetachAttachmentIntoInv` (1518–1534): the wearer refusal and its
warning, the two script clears, the temp branch at 932–950 that leaves the
appearance and the presence and deletes the group without writing, the debug
line, then under the lock the appearance record's lift and the save queue behind
it, the presence lift and `UpdateDetachedObject` (1242–1277).

`UpdateDetachedObject` is the one helper the first and the third reach: the group
leaves the scene, three fields clear and, when the wearer is saved for, the item
the group came from is rewritten. Ferroan inverts the pin's first step only —
the snapshot is taken **before** `remove_group`, because that door retires every
per-root runtime map the snapshot reads and `link_meta` carries `FromItemID` —
and the two un-attach writes (1262's parent word and 1269's group position at the
root's attached position) land on the snapshot rather than on the scene, the
group having left it. Nothing between the two orders is observable, as
[docs/found/Q571h.md](../../../docs/found/Q571h.md) records with the rest.

Every write in `UpdateKnownItem` (1028–1108) is a service call, so the frame
thread runs none of them (D6): it takes the snapshot and hands one
`AttachmentSave` job per worn group to a bounded queue the region's one save
worker drains. The queue's depth is a bound and reports as one,
[`region.attachment-save-jobs`](../../../docs/limits/region.attachment-save-jobs.md),
64 jobs, filled by a logout at one job per attachment the wearer has on — up to
`Constants.MaxAgentAttachments` (38) per presence — so its depth is decided from
outside and the job past it is dropped and reported through `ferroan-diag` with
the agent whose save was lost. A no-worker scene and a closed channel are **not**
that bound and no queue depth was measured for them, so those two drop the job
with their own `tracing::warn!` carrying the item and the reason instead of
borrowing the id and an invented observed value, the shape
`region.item-delete-jobs` and `region.take-jobs` record for the same two arms of
their queues. `frame.rs` keeps the smallest hooks: the `mod` line, the channel's
sender field and receiver slot, the inbox door, the two public doors beside
`object_drop`, the two inbound variants and their apply arms, and the two call
sites.

The tests are `src/frame/tests/attachment_save.rs`, seven per exit and one beside
it. The seven: packet 113 on the root and on a linkset member that resolves to
it, packet 397 on the item the packet names and on an item no worn group carries,
the logout derez, the moved-away delete that writes nothing, the temp attachment
that writes nothing, and the NPC whose logout derez leaves the scene and writes
nothing because 1250 excludes it. Each builds its scene the way Q571d's detach
tests do — a two-prim box over land the wearer holds, one seated viewer, the
module installed and the group worn at the pin's own harness point — and reads
the job back off the queue, so what they pin is which exit posts, what it posts,
and that the group has left the scene and the wearer's list by the time it does.
The snapshot's two writes are pinned against a parent word and an attached
position no default carries, so a dropped write reddens rather than cancelling
out.

The eighth is not about an exit, and no exit reaches it alone, because an exit
posts one job and the cap is the queue's depth: it fills the queue through the
scene's own sender, posts one past it, and asserts that the drop reports once
under the id with the bound, the depth past it, the route and the agent whose
save was lost, that the queue never grew, and that the exit completed anyway. Its
counter is the witness rather than the line for the reason
[`frame/tests/detach.rs`](../src/frame/tests/detach.rs)'s own drop case gives.
The pin has no queue to fill, the helper running `UpdateKnownItem` synchronously
(1271), so that case pins Ferroan's bound and not a behavior the pin dictates.
The worker's own half is tested over the real HTTP path in
[`ferroan-region`](../../ferroan-region/README.md).