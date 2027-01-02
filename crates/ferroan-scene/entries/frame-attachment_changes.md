## `src/frame/attachment_changes.rs` (Q887)

`src/frame/attachment_changes.rs` holds Q887's (P2.13g1) change record: the
`AttachmentChange` one wear and one take-off each write, the bounded
`AttachmentChanges` list a presence carries while its stored rows are unknown,
the bound's own refusal, and the two `Scene` methods that reach it —
`Scene::admits_attachment_change`, which stands in front of the three writers,
and `Scene::note_attachment_change`, which records. `src/frame.rs` carries the
declaration and the call sites beside it — `queue_save` snapshots the list onto
the job, and the arrival's read leg replays it onto the model with
`AttachmentChanges::reconcile` before ending the stretch with
`AttachmentChanges::clear` — and `crates/ferroan-region/src/appearance_save.rs`
carries the merge that reads it, because the merge is the worker's and not the
frame's.

The module exists because of a divergence Q571g recorded and did not close. At
Pin10 `7dbaf74dd6` a wear writes the appearance the presence holds
(`AttachmentsModule.cs` 1414, `sp.Appearance.SetAttachment`) and the save
persists that same object (`AvatarFactoryModule.cs` 923,
`m_scene.AvatarService.SetAppearance(id, sp.Appearance)`), so a wear is already
in the object the write sends and nothing has to remember it. A wear *after a
failed read* is not a case the pin reaches at all: the login reads the row
(`LLLoginService.cs` 632–635) and a failed connector call throws, whose `catch`
at 691–696 logs the agent out and answers `InternalError`, so no presence exists
and nothing is worn after one. The subsequent wear is possible on Ferroan alone,
which marks the presence unread and lets it in. Ferroan's worker re-reads the
stored row instead of holding one per agent, and Q571g made a presence whose
login `getavatar` failed send `None` so the worker keeps the rows it read; the
same flag then carried no attachment update at all, and a wear made after the
failed read was lost when the worker wrote back the rows it had read.
[attach-inventory-copy-q571g.md](attach-inventory-copy-q571g.md) names that cost
and reserves it here.

A presence whose rows **were** read records nothing, and
`note_attachment_change` is what holds that line: it answers without recording
unless `Avatar::attachments_unread` stands
(`src/frame/inbound.rs`), because such a presence's model already carries the
change and its save writes the model. Since Q899's review round that line and
the write-back above it are the whole of what the flag decides: the arrival's
`None` leg no longer leaves the model empty but **seeds** it from the records the
viewer link's look carries (`AppearanceAttachments::seed`,
`src/frame/scene_detach.rs`), as `Scene.cs` 3436 seats the circuit's appearance
into the presence it creates. A presence
recording a wear therefore records it on top of an admitted base, and the two
owner doors — which read the model and not the look's snapshot — see the
admission and the session's changes in one list from the first frame. The delta
is still what the save carries across that leg, because the rows are still
unread and the worker still keeps the rows it read.
[outfit-q899.md](outfit-q899.md) carries the seed, the gate that fell with it and
the eleven cases beside them.

Every call site sits beside the `changed`
answer the pin's own save queue sits beside — `AttachmentsModule.cs`
1415–1421 for the wear and 858–861 and 970–972 for the two take-offs that can
lift a record — so a change that lifted nothing records nothing and the two
lists cannot disagree about what the wearer did. The inventory form's
temp-attachment arm at 936–943 holds no call and cannot hold one: its item id
is nil, and no record with a nil item exists for the lift to find. The pin
answers a zero item by removing that point's list and returning whether one
left (`AvatarAppearance.cs` 645–646) rather than by storing one, and the login
replay reaches that same branch, so the model never holds such a record and
the lift answers none there.

The same leg replays the record and then ends it. An arrival that **reads** the
rows loads the model with them, replays the stretch onto that model with
`AttachmentChanges::reconcile` — every change back in through the same two writes
the wearer's own doors made, `set_attachment` at the point the wear was given and
`detach_attachment` for a take-off — and only then clears `attachments_unread`
and empties the list. A read that answered and carried no rows loads nothing at
all, which is a valid record whose last attachment was removed, and the stretch
is replayed over that nothing. The replay is what closes the window a second arrival opens:
a save that has not fired yet has not written its rows, so a wearer who replaced
the stored item at a point would otherwise have the stored item put back over
their own and the record of the replace dropped with it. It is idempotent, which
is also what makes the repeats one stretched list holds safe. From there the
presence's model carries every change and its save writes the model, so what the
list holds is the history of a stretch that is over. Leaving it would replay that
history onto the rows a *later* failed read brings back: a take-off made while
the rows were read records nothing, so a wear the resident took off during that
stretch would otherwise come back at the next save.
([../../../docs/found/Q887.md](../../../docs/found/Q887.md) records the stretch
and what closes it.)

Nothing drains the list after a save succeeds, the worker being another task and
the job carrying no reply, which is what makes one long unread stretch able to
reach the bound. The bound is `region.attachment-changes`
([../../../docs/limits/region.attachment-changes.md](../../../docs/limits/region.attachment-changes.md)),
128 changes, and it is a count decided outside the pin: the pin's appearance
holds at most `Constants.MaxAgentAttachments` (38,
`Source/OpenSim.Framework/Constants.cs` 33) at once, while this list holds wear
and take-off cycles rather than only what is worn now. A change past it is
refused **before** the wearer's outfit changes. `Scene::admits_attachment_change`
stands in front of all three writers — the wear's wear-replaced lift in
`Scene::attach_object_internal` (`src/frame/scene_attachments.rs`), in front of
the groups the wear replaces leaving, the ground detach's lift
(`src/frame/scene_detach.rs`) and the inventory form's lift
(`src/frame/scene_attachment_save.rs`), the last two in front of their
script-permission and camera clears — and a refusal answers without touching
anything, so the outfit the wearer sees and the rows the service holds never
disagree, a wear refused for a group keeps the ground it arrived on, and an item
a take-off was refused for keeps its control and camera permissions. The list
keeps every change it does hold: a delta missing the changes before it is not one
the worker can merge, and emptying it would throw away the 128 the wearer did
make. Those changes still go out on the next save, so what the service stores
stays what the wearer asked for rather than the rows the worker read back. A
presence at the bound stops accepting attachment changes until an arrival reads
its rows, and the report names the agent whose outfit stopped changing.

The record carries the point as the write was given, `0x80 | point` on an append
and the stripped point on a replace, which is the form
`AvatarAppearance.SetAttachment` (634–688) takes; on a take-off it is the point
the lifted record sat at, which `DetachAttachment` (724–745) finds by item and
not by point, so the merge does not read it there and no readout reports it back.
`AppearanceAttachments::detach_attachment`
(`src/frame/scene_detach.rs`) therefore answers `Option<i32>` and not `bool`:
`is_some()` is the pin's `changed`, and the point is the map key the search
already found. No record ever sits at point 0, since `set_attachment` refuses it
(640–641) and the login replay goes through the same refusal.