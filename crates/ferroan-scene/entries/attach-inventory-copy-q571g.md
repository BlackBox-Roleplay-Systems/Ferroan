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
from the avatar service, and this side's save worker writes that row with only the
visual parameters and the height replaced
(`crates/ferroan-region/src/appearance_save.rs`), so a worn attachment never
reaches it and the live second arrival rezzes nothing yet.
[D171](../../../docs/decisions/D171-q52-appearance-path-keeps.md) records that
save-path flow as unported and reserves its amendment. Drawing it is the pin's own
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

The tests are `src/frame/tests/attach_inventory_copy.rs` over the fixture Q571c's
`attach.rs` builds, two in `src/stored_scene.rs` for the slot's order against the
overlay, and one each in `src/take.rs` and in `ferroan-region`'s `take_drive.rs`
for the two ends of the carried id. That fixture's group carries the three masks
`rez::build` gives a rezzed part, because the admission above refuses a blank
part's zero masks: a case that witnessed the refusal would witness the guard and
not the row, and the refusal has its own case at the foot of the file.

A battery drives four deliberate defects through the eight cases in this crate —
the row never written, the job carrying no drawn id, a refusal reading as a job
that rode, and the overlay outranking the slot — each restored before the next,
and every one is killed, the first by three of the five and the last by both of
`stored_scene`'s. The worker's end is in another package and so outside that
battery's filters; its case is run on its own and passes.