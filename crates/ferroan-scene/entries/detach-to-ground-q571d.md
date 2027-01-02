## Detach to ground

The ground detach is `src/frame/scene_detach.rs` (Q571d), a new area of the split
frame: the pin's two `DetachSingleAttachmentToGround` forms, the appearance
attachment model they write and the viewer replies they send. The no-position
form (packet 114) offsets `(2.5, 0, 0)` by the wearer's rotation and adds their
absolute position, then delegates with an identity rotation; the positioned form
takes both from the caller. Both run the pin's five refusals in its order — the
module disabled, no group at the local id, the group worn by another presence, a
nil `FromItemID` (a temp attachment cannot drop) and the rez gate — and then its
locked tail: the appearance record's lift and the save queue behind it, the
`LastAttachPoint` save, the presence list's lift, the item id's clear, the root's
three writes and every part's state byte in one edit pass, the rotation only when
it is not identity, the rezzed stamp, the inventory delete, the two viewer
replies (270 and 160), the script permission clear (`4 | 2048`, take and camera
control) and the offer the schedules at 901–903 make: full on the root, terse on
the children. The appearance model is `AvatarAppearance`'s — a point holding a
list of records, an append at the stripped point and a replace at the point as
given, the `0x80` bit picking between them, the nil item lifting the key as
given, and an item already worn with an asset at the same stripped point
refused — over the pin's own entry array carried beside a sorted map. The sorted
map was the divergence `docs/found/Q571d.md` records with what does not read it:
the pin's dictionary enumerates by slot and hands a freed slot back last-in
first-out, and not in key order, a rule Q899 measured on the pin's runtime and
gave the model the dictionary's own `slots` and `free` beside its map. The four
scene doors are in `stored_scene.rs`: `detach_to_ground` (the three root writes,
the root's state byte 478 clears above the tree skip, the every-part clear 489
makes under it, and the physics mark), `clear_from_item` (the runtime group's
link metadata, and an admitted group's `from_item_zeroed` overlay, which
`group_meta` and `snapshot_group` read ahead of its immutable row so that no
later store puts back the id whose inventory row the 891 delete took),
`remove_scripts_permissions` and `clear_script_perms` (the mask clear, the
granter with a mask that reaches zero, the LSL filter and the persist stamp, in
`set_item_grant`'s shape). The save queue is the pin's: one entry per agent, a
re-queue replacing it, a child skipped before queueing, five seconds to the
deadline, and the two close outcomes — the flushed write and the reported loss —
both reporting through a `tracing::warn!` carrying the agent id and the reason
with no limit id, the rule the row gives both of its drops. The item delete is a
worker `ferroan-region` spawns over HTTP, because the pin's `DeleteItems` is a
synchronous call on the frame thread, and its queue's depth is a bound that
reports as one, with its own row:
[`region.item-delete-jobs`](../../../docs/limits/region.item-delete-jobs.md),
64 jobs, filled by a viewer's `ObjectDrop`, the job past it dropped and
reported through `ferroan-diag` with the agent whose delete was lost. A
no-worker scene and a closed channel are not that bound and no queue depth
was measured for them, so those two stay the logged losses they were,
carrying the item and the reason instead of borrowing the id and an invented
observed value. `frame.rs` keeps the smallest hooks: the `mod` line, the
delete channel and its inbox, the `object_drop` post and the two presence
checks. [`fixtures/attachments/`](../../../fixtures/attachments/README.md)
carries the detach family the oracle records over a real pinned scene, which
`frame::tests::detach` replays key by key and `stored_scene::detach_tests`
covers on the doors themselves; the four keys the recording carries and this
side cannot read are named with their reasons in `DETACH_SKIPPED` in that test
file, and the divergences behind them in
[docs/found/Q571d.md](../../../docs/found/Q571d.md); the
model's own cases are in `scene_detach.rs`, sixteen of them, and the last reads
the entry array and not the map's keys. The inventory form (packets
113 and 397), its asset rewrite, its deferred tail and the 30 ms wait are
proposed as a second part and are not wired.