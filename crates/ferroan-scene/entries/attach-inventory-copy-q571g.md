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

Two divergences on the copy itself are recorded and not closed. The pin's copy is
**ungated**: 725–726 tests nothing but `addToInventory` and the presence type,
1189–1208 tests nothing, and `CopyToInventory` itself bundles by owner and copies
(`InventoryAccessModule.cs` 442–482). Ferroan routes the same copy through
`DeRezObjects` and its `can_take`, whose `TakeCopy` arm needs `PERM_COPY` in the
group's effective owner masks (`src/object_permissions.rs`), so a group whose
owner masks lack copy is refused here with a take-copy alert and copied there. And
the frame cannot reproduce a refusal: the pin's 1202 indexes `[0]` of what the
copy returned and has no failure its caller can test, while a Ferroan job can be
refused at admission or lost with a closed queue, so the row is written **only
once the job has ridden** and a refusal leaves the group exactly as it arrived
rather than pointing `FromItemID` and the record at an item the inventory does not
hold. Both belong to Q512's door as much as to this row's, and
[docs/found/Q571g.md](../../../docs/found/Q571g.md) carries the first.

A third divergence on the same door was recorded and **left open**, and the review
of 28 December asked it closed. At the bound the hold's refusal
(`src/frame/scene_attachments.rs`, inside `update_user_inventory_with_attachment`)
published no id, and its caller ran the seat at 728 regardless, so a worn object
carried a nil `FromItemID`. The review's second FIX ordered the wear refused before
it changes the scene, on the strength of the pin's copy-then-seat order — the item
admitted at `InventoryAccessModule.cs` 631 and its id written at
`AttachmentsModule.cs` 1205 before the seat at 728 — and that shape was committed as
`2c4ddabc13` and **reverted the same day**, because the pin owes no such refusal and
the recording this row compares against says the opposite.

**The seat runs whatever the copy did, and that is the pin's own order.**
`AttachmentsModule.cs` 725–728 at Pin10 `7dbaf74dd6` reads `if (addToInventory &&
sp.PresenceType != PresenceType.Npc) UpdateUserInventoryWithAttachment(sp, group,
attachmentPt, append);` and then `AttachToAgent(sp, group, attachmentPt, attachPos,
silent, experience);`, with nothing between them and nothing testing the first: 748
declares the call `void`, and 752 takes the new item's id out of the copy's own
return rather than out of an answer. The pin reaches the seat with a nil
`FromItemID` only by throwing — `AddSceneObjectAsNewAttachmentInInv` returns `null`
when `m_invAccessModule is null` (1190–1191) and 752 dereferences `.ID` on it, and
1201 indexes `[0]` of what `CopyToInventory` gave back — and a throw there leaves
`Client_OnObjectAttach` past 730–743's scripts and attach event as well as past the
seat, which is not a refusal a caller can act on. The loss the FIX names is then the
pin's designed behavior on a nil id and not a gap in this port: 930–947 inside
`DetachSingleAttachmentToInv` (916), under the comment "If this didn't come from
inventory, it also shouldn't go there on detach. It's likely a temp attachment.",
runs `m_scene.DeleteSceneObject(so, false, false)`, `RemoveScriptInstances` and
`Dispose`, and `src/frame/scene_attachment_save.rs` 432–464 ports it. Q512's witness
on main asserts the seat for exactly this reason in both of its arms:
`src/frame/tests/attach_copy_handoff.rs` reads "the wear is admitted either way,
{label}: 728's seat runs after 725–726" for a full take queue, and asserts
`is_attachment(local)` for a full hold. This row's own oracle recording holds the key
the refusal broke: `fixtures/attachments/attach.txt`'s `attach-chest` case records
`after is-attachment true`, a key `ATTACH_COMPARED` compares, so the refusal reddened
that case and both `attach_replay` sections, which wait on the seat's `attach` event.
[region.attach-copy-waits](../../../docs/limits/region.attach-copy-waits.md) carries
the bound's own half and names the seat as running on it.

The witnesses are Q512's four in
`src/frame/tests/attach_copy_handoff.rs` — the bound's own among them, which asserts
the seat on its refusal — its end-to-end in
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