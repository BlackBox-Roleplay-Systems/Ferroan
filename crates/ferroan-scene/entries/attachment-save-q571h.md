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
warning, the two script clears, the temp branch at 932–950 whose appearance lift
finds no record and answers false, since a nil item id matches nothing, and which
lifts the presence's list, deletes the group and writes nothing, the debug
line, then under the lock the appearance record's lift and the save queue behind
it, the presence lift and `UpdateDetachedObject` (1242–1277).

`UpdateDetachedObject` is the one helper the first and the third reach: the group
leaves the scene, three fields clear and, when the wearer is saved for, the item
the group came from is rewritten. Its first step, 1257's
`DeleteSceneObject(so, false, false)`, also owes every viewer a kill, and
`DeleteGroupFromScene` (3014–3052) sends it at 3044 and queues the
`PrimUpdateFlags.Kill` at 3046 for every presence, withholding both from a viewer
who is not the wearer when the group is still an attachment at a private HUD
point (3039–3041). Ferroan's `kill_derezed_group` is that broadcast and runs it
**ahead** of the delete it belongs to, so the group is still an attachment while
3039–3041's skip is tested; the temp branch at 945 raises the same delete and
owes the same kill, and gets it from the same call. Ferroan inverts the pin's
second step only —
the snapshot is taken **before** `remove_group`, because that door retires every
per-root runtime map the snapshot reads and `link_meta` carries `FromItemID` —
and the two un-attach writes (1262's parent word and 1269's group position at the
root's attached position) land on the snapshot rather than on the scene, the
group having left it. Nothing between the two orders is observable, as
[docs/found/Q571h.md](../../../docs/found/Q571h.md) records with the rest.

`DeleteAttachmentsFromScene` writes nothing to the inventory and is silent, so
3034's `if (!silent)` skips its kill block and the kills those two arms owe come
from `HasMovedAway` itself, on the two arms in opposite order. The far arm raises
them before its delete: 7621's `SendKillTo(p)` hands each other viewer the
leaver's worn roots in list order and then the leaver's own local id, and 7623
has each other root presence hand the leaver the same list of its own, so
Ferroan's far arm reads the worn roots before 7626's delete clears the presence
list they come from. The near arm deletes first — 7590 runs before the gate at
7592–7593, which returns unless the leaver's parcel hides it or it is a UI god,
so that loop only ever runs for a hidden leaver, the gate
`kill_same_parcel_on_leaver` carries — and 7603 then hands the leaver each
same-parcel presence's list. What both arms' return kills owe and Ferroan does
not send is the other presence's worn roots: 7634–7638 builds them into every
`SendKillTo` list. The fixture cannot see the difference, because the rig's
second presence wears nothing, so both hop cases record one kill naming the
other and Ferroan's is that same one; `kill_hidden`'s comment and
[docs/found/Q571h.md](../../../docs/found/Q571h.md) record the gap.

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

The tests are `src/frame/tests/attachment_save.rs`. They cover packet 113 on the
root and on a linkset member that resolves to it, packet 397 on the item the
packet names and on an item no worn group carries, the logout derez at a body
point and at the private HUD point 31, the temp attachment that writes nothing,
the moved-away delete that writes nothing and clears the list, the far hop's kill
ahead of its delete and the near hop's list with no attachment root on it, and
the NPC whose logout derez leaves the scene and writes nothing because 1250
excludes it. Each builds its scene the way Q571d's detach tests do — a two-prim
box over land the wearer holds, one seated viewer, the module installed and the
group worn at the pin's own harness point — and reads the job back off the queue,
so what they pin is which exit posts, what it posts, which viewers the kill names
and that the group has left the scene and the wearer's list by the time it does.
The snapshot's two writes are pinned against a parent word and an attached
position no default carries, so a dropped write reddens rather than cancelling
out.

One test is not about an exit, and no exit reaches it alone, because an exit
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

The exits are replayed against the pin's own recording as well.
[`fixtures/attachments/exit.txt`](../../../fixtures/attachments/README.md) is the
pinned `AttachmentsModule`, `ScenePresence.HasMovedAway` and
`SceneObjectGroup.DeleteGroupFromScene` run over a real Scene, and
`the_exit_outcomes_match_the_exit_oracle` drives each of its cases from the
fixture's own `wear`, `call`, `point` and `hide` lines and compares the kill and
entity-update rows of both clients, the three write counts against the jobs the
exit posted, and the group's and the wearer's state. Three things in it are not
comparisons. The rig raises `DeRezAttachments` itself rather than driving
`RemoveClient`, so the kill that 4085–4091 sends to every client is in neither
the recording nor the comparison. The frame's
`known_by` loop has no counterpart in the pin and adds the leaver's own id to
every other root viewer's list, so the two hop cases hold that list to the pin's
rows plus the one entry the loop adds, and name it. And the pin deletes a worn
group on three of the six exits without retiring its attachment flags — 945's
`DeleteSceneObject` returns at 948 before `UpdateDetachedObject`'s 1261–1263 can
run, and `DeleteAttachmentsFromScene` deletes silently on both hop arms, so
3034's `if (!silent)` skips the block —
while Ferroan retires its attachment registry with the group and carries no
group-side flag of its own to leave set (Q571a). The test asserts that divergence
rather than skipping it. The keys the recording carries and this side cannot read
are named in `EXIT_SKIPPED` with their reasons, among them the three
inventory-service writes: the pin's rig seeds its part through
`SceneHelpers.AddSceneObject` and Ferroan's through its own group builder, so
only their counts are compared and not their entries.