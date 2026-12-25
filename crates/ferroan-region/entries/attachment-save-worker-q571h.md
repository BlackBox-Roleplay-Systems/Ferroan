### Worn attachment save worker

The attachment save worker (`attachment_save.rs`, Q571h) drains the channel the
frame's exits fill: one job is one worn attachment leaving an avatar, posted by
the logout derez (546) and by the inventory detach (916) and **not** by the
moved-away delete (576), which deletes and clears without writing, and the
worker runs `AttachmentsModule.UpdateKnownItem`
(`AttachmentsModule.cs` 1028–1108 at Pin10 `7dbaf74dd6`) over the snapshot the
frame hands it. The pin's call is synchronous into the inventory connector on the
module's own thread; Ferroan's frame thread does not block on HTTP (D6), so the
frame hands the job over and the worker reads the item back under the wearer
(1058), refuses an item another agent owns (1061–1065), folds the six option bits
(1070–1072) and the five permission words (1074–1091), serializes the group
(1067), stores a **new** asset for it (1096–1097 through
`InventoryAccessModule.UpdateInventoryItemAsset` 422–440's `Store` at 431),
repoints the item at that asset and writes it back through the region's inventory
client's `update_item` (`crates/ferroan-region/src/inventory.rs` 367, the
connector's `UPDATEITEM` form), and posts the create-update reply 1106 owes
through the frame's delivery door. The asset's creator is the wearer and not the
part's creator, which is the one field where this differs from the buy copy's.

The pin discards both service answers inside `UpdateInventoryItemAsset` and
returns true, so its 1105 guard is satisfied by this point whatever the services
said: a refusal or a transport failure leaves the item pointing at an asset the
service never took, the write and the reply still go, and each leg leaves its own
readout naming the item and the wearer — the shape `buy_drive.rs` 183–194 takes
for the copy path. The pin's null from `GetItem` has two legs, a refusal and a
caught exception, and the client maps a transport failure to the same `None`, so
both take 1059's false branch and write nothing.

Two bounds belong to this worker and both report as their own ids. The queue's
depth is [`region.attachment-save-jobs`](../../../docs/limits/region.attachment-save-jobs.md),
64 jobs, and is the frame's to report; the region stop's wait for the queued
saves is [`region.attachment-save-drain`](../../../docs/limits/region.attachment-save-drain.md),
the same five seconds `region.stop-bound` gives its own waits and reported
under its own id because that row enumerates six waits and D-Q790 puts a new
entry in its own file. `SaveWorker` owns the task and its own drain signal,
because the queue's only sender lives in the frame's `Scene` and dies with the
frame thread, which is still held for the shutdown backup at that point: `stop()`
signals, gives the wait the bound, reports the crossing under the step
`attachment-save-drain` and aborts. The worker's loop selects on the inbox and
the signal and drains with `try_recv` when the signal comes, bounded by the
queue's own depth. `startup.rs` spawns one per region with the inventory and
asset URIs and the frame's inbox, waits for it in `stage_shutdown` — the one
worker there that is waited for rather than aborted first, because a detach that
already handed its save over is the difference between an attachment that
survives the logout and one that does not — and stops it in the
registration-failure cascade, where logins are not enabled yet so the queue is
necessarily empty. The pin has no shutdown save at all: `Scene.Close()` never
derezes attachments.

The tests are nine, each over the real HTTP path against a mock of the two
services, and each naming its source: the C# at Pin10 for the write set and its
order, and the pin's own compiled `InventoryItemFlags` enum in
`fixtures/give/cases.json`'s `enums.inventoryItemFlags` block for the six bits.
The happy path pins the stored asset's fresh id, type, wearer as creator, names
and terminated XML with the region's handle and **no** `<SavedScriptState>`, and
every field of the update body — the five folded words against four distinct root
masks, the cleared flags with the two bits 1070–1072 name kept, and the ten
fields the branch writes no write for. The reply is pinned against an attached
viewer's feed. The four failure legs are pinned by what reaches the service, what
reaches the log and what still goes. Two more pin what no queued job can reach,
and each for a different reason. The fold's second Move force lands on
`NextPermissions`, and `NEXT_OWNER_MASK` already carries the bit, so
`(base & mask) | Move` equals `base & mask` and a fold that dropped the force
answers the same on every case above; that case hands the root a next-owner mask
which omits Move, the one shape in which the two forces differ from an unforced
fold. The drain bound's crossing is unreachable from a queued job at all, because
a job that completes ends the task before the wait expires, so its service answers
`GETITEM` never: the worker stays inside its save, the wait runs the five seconds
out on a real clock rather than a virtual one, and what is asserted is that the
service took the form and never answered, that the crossing is counted once under
the id, that the readout carries the bound as both its figures and the step, that
nothing was stored so the item keeps the asset it had, and that the task was ended
rather than left running. Two mutations were run against the write set and each
was caught: pairing `EveryonePermissions` with the group word, and zeroing the
flag clear. Both cases above were proved against their own line as well. Dropping
the fold's second force reddens only the mask case. Silencing the drain's
readout, inverting the wait's own result, zeroing its two figures and dropping
the abort each redden only the crossing case, the last of those on the assertion
that the task was ended and not left running. The frame's own half is tested in
[`ferroan-scene`](../../ferroan-scene/entries/attachment-save-q571h.md).