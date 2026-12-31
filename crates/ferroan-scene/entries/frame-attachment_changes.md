## `src/frame/attachment_changes.rs` (Q887)

`src/frame/attachment_changes.rs` holds Q887's (P2.13g1) change record: the
`AttachmentChange` one wear and one take-off each write, the bounded
`AttachmentChanges` list a presence carries while its stored rows are unknown,
the bound's own refusal, and `Scene::note_attachment_change`, the one door the
frame reaches it through. `src/frame.rs` carries the declaration and the one call
site beside it — `queue_save` snapshots the list onto the job — and
`crates/ferroan-region/src/appearance_save.rs` carries the merge that reads it,
because the merge is the worker's and not the frame's.

The module exists because of a divergence Q571g recorded and did not close. At
Pin10 `7dbaf74dd6` a wear writes the appearance the presence holds
(`AttachmentsModule.cs` 1414, `sp.Appearance.SetAttachment`) and the save
persists that same object (`AvatarFactoryModule.cs` 923,
`m_scene.AvatarService.SetAppearance(id, sp.Appearance)`), so a change made
after a failed login read is in the object the write sends and nothing has to
remember it. Ferroan's worker re-reads the stored row instead of holding one per
agent, and Q571g made a presence whose login `getavatar` failed send `None` so
the worker keeps the rows it read; the same flag then carried no attachment
update at all, and a wear made after the failed read was lost when the worker
wrote back the rows it had read.
[attach-inventory-copy-q571g.md](attach-inventory-copy-q571g.md) names that cost
and reserves it here.

A presence whose rows **were** read records nothing, and
`note_attachment_change` is what holds that line: it answers without recording
unless `Avatar::attachments_unread` stands
(`src/frame/inbound.rs`), because such a presence's model already carries the
change and its save writes the model. Every call site sits beside the `changed`
answer the pin's own save queue sits beside — `AttachmentsModule.cs`
1415–1421 for the wear and 858–861, 936–943 and 970–972 for the three take-offs
— so a change that lifted nothing records nothing and the two lists cannot
disagree about what the wearer did.

The bound is `region.attachment-changes`
([../../../docs/limits/region.attachment-changes.md](../../../docs/limits/region.attachment-changes.md)),
128 changes, and it is a count decided outside the pin: the pin's appearance
holds at most `Constants.MaxAgentAttachments` (38,
`Source/OpenSim.Framework/Constants.cs` 33) at once, while this list holds wear
and take-off cycles rather than only what is worn now. A change past it is
refused and the whole delta is given up on for the rest of the presence's life,
so the next save carries no change and the worker preserves the stored rows it
read instead of writing a delta this frame no longer holds in full — the Q571g
answer, which never deletes a row the frame did not read. The report names the
agent whose delta was lost.

The record carries the point as the write was given, `0x80 | point` on an append
and the stripped point on a replace, which is the form
`AvatarAppearance.SetAttachment` (634–688) takes; on a take-off it is the point
the lifted record sat at, which `DetachAttachment` (724–745) finds by item and
not by point. `AppearanceAttachments::detach_attachment`
(`src/frame/scene_detach.rs`) therefore answers `Option<i32>` and not `bool`:
`is_some()` is the pin's `changed`, and the point is the map key the search
already found. No record ever sits at point 0, since `set_attachment` refuses it
(640–641) and the login replay goes through the same refusal.