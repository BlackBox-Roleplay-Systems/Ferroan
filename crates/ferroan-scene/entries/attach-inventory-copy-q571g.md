## The attachment's inventory copy

`UpdateUserInventoryWithAttachment` (`AttachmentsModule.cs` 748–756 at Pin10
`7dbaf74dd6`) is the inventory half of a `112`, and it has two arms on
`group.FromItemID`: 751 reads it, 752–753 copy the group into the wearer's Object
folder only when it is zero, and 755 writes the appearance record under whichever
id stands. The copy is `AddSceneObjectAsNewAttachmentInInv` (1189–1208), which
asks `CopyToInventory` for a `DeRezAction.TakeCopy` of one group at 1198–1202 and
writes what came back into `grp.FromItemID` at 1205 — **synchronously**, so 1205's
id and 1414's record are one id by the time 755 runs.

Ferroan runs that copy on the region's take worker and not on the frame thread
(D6), and `TakeJob` carried no reply, so the frame could not name the item the
worker would store: it dispatched the job and returned, 1205 and 1414 were never
reached, and the second login rezzed nothing where the pin rezzes one. The frame
now draws the id itself and hands it to the job
(`crate::take::TakeJob::copy_item`, one root and one item), the worker stores the
bundle under it, and the group and the record take it once the job has ridden.
That is the frame's half and not the row's. A second login reads the record back
from the avatar service, and the only way the record reaches it is the appearance
save: `SaveAppearance` hands the avatar service the presence's whole appearance
(`AvatarFactoryModule.cs` 923 at Pin10 `7dbaf74dd6`) and `AvatarService.SetAvatar`
(92) deletes every stored row the written appearance does not carry, so the job
must carry the presence's worn rows and the worker must write them over the stored
ones (`crates/ferroan-region/src/appearance_save.rs`). This side's job carried only
the visual parameters and the height, so the write took every worn row off again
and the live second arrival rezzed nothing; the job now carries the rows the
presence wears when the save fires, read on the frame thread at that moment and not
when the save is queued, and the row a taken-off attachment left goes with them.
[D171](../../../docs/decisions/D171-q52-appearance-path-keeps.md) records that
save-path flow as unported and reserves its amendment; this leg is its first part
and the amendment is owed, written in that decision's own file and not here.
Drawing it is the pin's own
licence and not an invention: `CreateItemForObject`
gives every copied item `UUID.Random()` (`InventoryAccessModule.cs` 881), and
1205's is the one id a caller then overwrites. An ordinary Take keeps drawing its
own, since the pin draws one for every copy and not only for an attachment's.

The write lands in the group's metadata slot and not in its immutable row, so
`group_meta` and `snapshot_group` both read `link_meta` **ahead of** the
`from_item_zeroed` overlay a ground detach raised (866, Q571d) and ahead of the
row: a group worn, dropped and worn again carries both writes and the later one
stands, while a clear after a copy still nils the slot, because a clear writes the
nil into the slot rather than only into the overlay. `set_from_item` fills the
slot's rez parameter from the row when an admitted group has no slot of its own,
which is the half the pin's 866 clear keeps. `StoredScene::runtime` is not
reentrant, so both readers take one guard and read the slot and the overlay
through it.

Two divergences are recorded and not closed. The pin's copy is **ungated**:
725–726 tests nothing but `addToInventory` and the presence type, 1189–1208 tests
nothing, and `CopyToInventory` itself bundles by owner and copies
(`InventoryAccessModule.cs` 442–482). Ferroan routes the same copy through
`DeRezObjects` and its `can_take`, whose `TakeCopy` arm needs `PERM_COPY` in the
group's effective owner masks (`src/object_permissions.rs`), so a
group whose owner masks lack copy is refused here with a take-copy alert and
copied there. And the frame cannot reproduce a refusal: the pin's 1202 indexes
`[0]` of what the copy returned and has no failure its caller can test, while a
Ferroan job can be refused at admission or lost with a closed queue, so the row is
written **only once the job has ridden** and a refusal leaves the group exactly as
it arrived rather than pointing `FromItemID` and the record at an item the
inventory does not hold. The gate divergence is in
[docs/found/Q571g.md](../../../docs/found/Q571g.md), which is at its word cap and
carries the refusal one here alone.

## The drawn id's delete waits for its own item

The id 1205 publishes is the id 891 deletes, and on the pin the two cannot cross:
the copy is synchronous and inserts the inventory item
(`InventoryAccessModule.cs` 631 at Pin10 `7dbaf74dd6`) before 1205 publishes the
id, so a `114` drop's `DeleteItems` (891) always finds its own row. Ferroan's copy
rides the take worker (D6) and the delete rides the region's delete worker (Q571d),
two queues with independent consumers (`crates/ferroan-region/src/startup.rs`), so
a drop inside that window could reach `InventoryService.DeleteItems` before
`AddInventoryItem` and leave the later insert an extra inventory item beside the
object on the ground.

The frame holds that delete instead of posting it. Every admitted copy is recorded
in `Scene::attachment_copy_deletes` under the id it drew, holding no agent until a
drop asks; `post_item_delete` (`src/frame/scene_detach.rs`) holds instead of
sending while the item is on the registry, and the copy worker's own
`Request::InventoryCreateUpdate` — posted at `crates/ferroan-region/src/take_drive.rs`
321 behind the insert at 290 — releases the entry and posts the delete in that
item's own order. The reservation is taken **before** the job rides, so an admitted
copy always has its hold and the two ends cannot disagree: an earlier round
reserved after the send, which left a copy admitted at the bound with no entry, its
drop posted straight away and its insert landing afterwards as an extra item beside
the object on the ground — the pin's order at any depth, and the race the hold
exists to close. The registry is bounded at 64 by
[`region.attachment-copy-deletes`](../../../docs/limits/region.attachment-copy-deletes.md),
the delete queue's own figure, because a held delete stands in for the slot on the
queue it has not been posted to yet; past that bound the copy is refused instead,
the way `region.take-jobs`'s full queue refuses it, and what the refusal costs is
the row and not the object: 728's seat still lands, so the group wears without an
inventory item and without an appearance row, which is the pin's temp-attach shape.
Only a copy's own reply releases an entry, and a send that fails takes its
reservation back, so no entry stands for an insert that is not coming. A buy names
an item the frame never drew, and an attachment save (Q571h) names a worn item,
which a held delete's item no longer is: the ground detach detaches the appearance
record and zeroes `FromItemID` before it asks.

The tests are `src/frame/tests/attach_inventory_copy.rs` over the fixture Q571c's
`attach.rs` builds, two in `src/stored_scene.rs` for the slot's order against the
overlay, and one each in `src/take.rs` and in `ferroan-region`'s `take_drive.rs`
for the two ends of the carried id, plus five the review round added there: the
save's rows, the held delete, the drop that finds its insert already reported, the
full registry's refusal, and the withdrawal a failed send makes. That fixture's
group carries the three masks `rez::build` gives a rezzed part, because the
admission above refuses a blank part's zero masks: a case that witnessed the
refusal would witness the guard and not the row, and the refusal has its own case
at the foot of the file.

A battery drives four deliberate defects through the eight cases in this crate —
the row never written, the job carrying no drawn id, a refusal reading as a job
that rode, and the overlay outranking the slot — each restored before the next,
and every one is killed, the first by three of the five and the last by both of
`stored_scene`'s. The review round's cases are cut the same way and killed: the
hold cut from `post_item_delete` reddens the held case and nothing else, the
handler's release cut reddens both drop cases, the reservation moved back after the
send reddens the full registry's refusal, and the rows cut from the job here and
from the worker's write there redden one case in each package — the worker's end
being in another package and so outside this battery's filters, and run on its own.