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
(D6), and a `TakeJob` carried no reply, so the frame could not name the item the
worker would store: this row's live `112` block carried the object's own `full_id`
at offset 262 where the pin carries an inventory item, and 1205 and 1414 were
never reached. **The fix is Q512's and it landed with it**, and the two rows meet
here rather than one taking the other's place: `TakeJob::named_item`, which
`plan_bundles_named` puts on the first bundle the plan produced, the
`from_item_named` overlay the group and the record take, and the hold that keeps
the `114`'s delete behind the copy's own reply are all recorded with their
witnesses in
[os-attachment-calls-q512.md](os-attachment-calls-q512.md), and this entry does
not restate them. Drawing an id is the pin's own licence and not an invention:
`CreateItemForObject` gives every copied item `UUID.Random()`
(`InventoryAccessModule.cs` 881), and 1205's is the one id a caller then
overwrites. What Q571g keeps is the leg the copy makes necessary and Q512 does not
touch — the row reaching the avatar service at all.

A second login reads the record back from the avatar service, and the only way the
record reaches it is the appearance save: `SaveAppearance` hands the avatar service
the presence's whole appearance (`AvatarFactoryModule.cs` 923 at Pin10
`7dbaf74dd6`) and `AvatarService.SetAvatar` (92) deletes every stored row the
written appearance does not carry, so the job must carry the presence's worn rows
and the worker must write them over the stored ones
(`crates/ferroan-region/src/appearance_save.rs` 129). This side's job carried only
the visual parameters and the height, so the write took every worn row off again
and the live second arrival rezzed nothing; the job now carries the rows the
presence wears when the save fires, read on the frame thread at that moment and
not when the save is queued, and the row a taken-off attachment left goes with
them. A presence whose stored rows the region's login `getavatar` never read
carries `None` and not an empty list, marked by `Avatar::attachments_unread`
(`src/frame/inbound.rs`) and cleared by a read that answers: the saved rows are
then unknown, so the write replaces the look alone and the stored rows stand.
[D171](../../../docs/decisions/D171-q52-appearance-path-keeps.md) records that
save-path flow as unported and reserves its amendment; this leg is its first part
and the amendment is owed, written in that decision's own file and not here. What
the unread flag still costs — a wear made after the failed read, lost when the
worker writes back the rows it read — is Q887's, split out by the manager's
ruling of 28 December 2026, and is not built here.

Of the two divergences on the copy itself, the first is **closed** and the second
stands. The pin's copy is ungated, and ungated end to end: 725–726 tests nothing
but `addToInventory` and the presence type, 1189–1208 tests nothing,
`CopyToInventory` bundles by owner and copies (`InventoryAccessModule.cs`
442–482), and nothing in `CopyBundleToInventory` (496–650) tests a permission
either — the only masks it writes are the narrowed `NextOwnerMask` at 538–544 and
its only null is `CreateItemForObject`'s at 575–576. The packet's own door does
gate, and the two doors are not the same road: `DeRezObjects` tests
`CanTakeCopyObject` at 2937, `CanTakeObject` at 2946 and `CanDeleteObject` at
2960 before it enqueues. Ferroan routed the attachment copy through that door and
inherited its `can_take` with it, so a group whose owner masks lack `PERM_COPY`
was refused here with a take-copy alert and copied there. The gate is closed by
`src/take.rs`'s `DerezGate`, which carries these citations: the copy is asked with
`DerezGate::None`, the packet's two callers keep `DerezGate::Rights`, and the copy
leg no longer reads the wearer's viewer link, because a presence with no link is a
state this frame represents (`src/frame.rs` 12691–12694 allocates a local id for
one) and a refusal drawn from a lookup an ungated path never makes has no
counterpart in the pin. What the closure costs — a wearer can obtain a copy of a
group whose masks lack `PERM_COPY` by wearing it, which is what the pin does and
what `fixtures/attachments/attach.txt`'s `attach-chest` case records — is in
[docs/found/Q571g.md](../../../docs/found/Q571g.md).

The second stands: the frame cannot reproduce a refusal the pin does not have, so
the row is written **only once the job has ridden** and a refusal leaves the group
exactly as it arrived rather than pointing `FromItemID` and the record at an item
the inventory does not hold. Since the review of 28 December at 13:45 the wear
goes with it, which is the third divergence below.

A third divergence on the same door was recorded, **applied, reverted the same day,
and applied again by the review of 28 December at 13:45**. At the bound the hold's
refusal (`src/frame/scene_attachments.rs`, inside
`update_user_inventory_with_attachment`) published no id, and its caller ran the
seat at 728 regardless, so a worn object carried a nil `FromItemID` — and
`scene_attachment_save.rs` 445–475 then reads that nil as a temporary attachment's
and removes the group, so the resident's object goes with the copy it never got.
The shape was committed as `2c4ddabc13` and reverted as `3e84247fad` on two
reasons, **and both are wrong against the pin**. The first was that the pin owes
no such refusal: 748 declaring the call `void` and 725–728 running `AttachToAgent`
unconditionally is true, and it is not the same claim as "the pin seats", because
the pin does not reach the seat with a nil id at all. 752–753 dereference
`AddSceneObjectAsNewAttachmentInInv`'s return, which is `null` under the guard at
1190–1191, or index `[0]` of the list 1201's `CopyToInventory` gave back, and the
throw leaves `Client_OnObjectAttach` past 730–743's scripts and attach event as
well as past 728. "Owes no refusal branch" and "seats anyway" are different
claims, and the revert read the first as the second. The second reason was that
this row's recording says the opposite: `fixtures/attachments/attach.txt`'s
`attach-chest` case does hold `after is-attachment true`, but that is a run whose
copy **succeeded** — the pin's is synchronous and ungated — and it witnesses
nothing about a copy that made no item, because the pin cannot be in that state.

**The seat is now refused on a refusal, and that is the pin's shape.** Both of
`update_user_inventory_with_attachment`'s `false` answers — the full hold, and a
copy the queue did not admit — propagate to `attach_object_internal`, which
returns before 728 and leaves the group on the ground it arrived on: unworn, with
the `FromItemID` it came with, and no appearance row. The loss the review names is
the pin's designed behaviour on a nil id and not a gap in this port: 930–947
inside `DetachSingleAttachmentToInv` (916), under the comment "If this didn't come
from inventory, it also shouldn't go there on detach. It's likely a temp
attachment.", runs `m_scene.DeleteSceneObject(so, false, false)`,
`RemoveScriptInstances` and `Dispose`, and `src/frame/scene_attachment_save.rs`
432–464 ports it.

Three witnesses carry it, and all three were read failing on `2f28416422` and
passing here. `src/frame/tests/attach_copy_handoff.rs` holds
`a_refused_copy_leaves_the_group_on_the_ground_so_113_removes_nothing`, which
fills the take queue, wears a second group, drives `Inbound::ObjectDetach` and
then reads the group still in the scene and no longer an attachment; the two
older cases in that file now assert the seat for the admitted arm only — "the wear
seats only on the arm whose copy was admitted, {label}" — and that the bound's
refusal wears nothing. `the_attach_outcomes_match_the_attach_oracle` stays green,
which a propagating refusal does not while the gate stands: the fixture's
`attach-chest` case is a group `attach_group` builds with `blank_part`'s zero
masks and the pin copies it, so closing the gate is what let the refusal land
without reddening the recording. And both `attach_replay` sections that wait on
the seat's `attach` event stay green, because the wearer that harness logs in has
no viewer link and the copy leg no longer reads one.
[region.attach-copy-waits](../../../docs/limits/region.attach-copy-waits.md)
carries the bound's own half and names the seat as refused on it.

What this buys and what it costs, stated plainly: a wear whose copy is refused no
longer happens, where before it happened without an item id. That is the pin's
shape and not a smaller one — its throw takes 730–743 with it — but it is a
behaviour change on a live grid, and the take queue's bound is the reachable door
to it.

The witnesses are Q512's four in
`src/frame/tests/attach_copy_handoff.rs` — the bound's own among them, which now
asserts that the refusal wears nothing, and the review's own witness, which follows
a refused copy through a `113` — its end-to-end in
`crates/ferroan-region/src/take_drive.rs`, and the two in `src/stored_scene.rs`
over the slot's order against the clear; this row's own are the three save-leg
cases in `src/frame/tests/attach.rs` — an arrival with no rows to read arms a save
that carries none, one that read empty rows arms one that carries an empty set,
and a re-arrival that reads the rows clears the unread mark — beside the worker's
two in `crates/ferroan-region/src/appearance_save.rs`, the rows written over the
stored ones and the never-read rows left standing. The save's rows are read off
861's deadline and not off a direct call, because the rows are read when the save
fires and not when it is queued, which is the difference the three cases exist to
hold. No mutation battery was run over either half in this round: Q512's entry
names the two mutations its own witnesses kill, and the save-leg cases above are
uncut, which is recorded here rather than left to be discovered.

This entry is the whole of the record Q898 moved out of the crate README. That
item replaced the README's long frame-modules paragraph with a pointer to
[entries/frame-modules.md](frame-modules.md), and the one sentence this row had
appended to that paragraph — the refused copy leaving the group worn under a nil
`FromItemID` until the `113` door removed it, `update_user_inventory_with_attachment`
answering `bool` and `attach_object_internal` returning before 728's seat on either
refusal, the `PERM_COPY` gate the copy had inherited being closed by
`src/take.rs`'s `DerezGate` with the packet's two callers keeping `Rights` and the
wear leg taking `None` and reading no viewer link, and the fourth case in
`src/frame/tests/attach_copy_handoff.rs` following a refused copy through a `113` —
is the summary of the four paragraphs above and not a fact they do not carry, so it
lands here and the README takes main's version whole.