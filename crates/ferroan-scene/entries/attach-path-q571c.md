## Attach

The attach path is `src/frame/scene_attachments.rs` (Q571c), the area Q571b's
module already named for it: the pin's `Client_OnObjectAttach`
(`AttachmentsModule.cs` 1454–1503 at Pin10 `7dbaf74dd6`) over `AttachObject`
(594–601) and `AttachObjectInternal` (613–746), then `AttachToAgent`
(1122–1181), `UpdateUserInventoryWithAttachment` (748–756) and
`ShowAttachInUserInventory` (1391–1423). Packet 112 reaches it through
`SceneCall::ObjectAttach` and `TerrainFrame::object_attach`, and the circuit
posts one call per packet and not per block, because the pin's
`HandleObjectAttach` (`LLClientView.cs` 9414–9422) reads `ObjectData[0]` and no
later block — the opposite of `HandleObjectDrop` (9437–9448), which loops.

The point the chain resolves is a pure function,
`crate::attachments::resolve_point`, so the four steps and the `LastValid` bound
are tested without a scene: an asked point that is neither Default nor the
stored one zeroes the offset (637–640), the saved last point restores the stored
position (644–647), an asked point of 0 falls back to the stored point and then
to `LastAttachPoint` with its position (650–661), then to the left hand at a zero
offset (664–669), and a point above `LastValid` — 55, the enum's second member
beside `HindRightFoot`, which the report fixture records by carrying 55 twice —
is refused (671–675). That refusal is a bound on outside input and not only a
mirror of the pin's, because 632's mask leaves the packet's byte anything from 0
to 127, so it reports `region.attachment-point` carrying the configured 55 and
the resolved point; the pin leaves only its `LogWarning` at 673, which is neither
a wire nor a log contract. `AttachmentPoint.Default` is 0, so a packet's zero
means wear, and `Client_OnObjectAttach` splits the `0x80` append bit off at
1485–1486 before the call.

The refusals are the pin's, in its order, and only one of them sends a packet.
The module's gate (1456), a part the scene holds none of (1473–1475) and a group
an avatar sits on (619–626, counted over every part by
`GetSittingAvatarsCount` 6777–6781 and resolved to the group's root by
`sitting_roots`) each leave the feed empty and the group unworn, because
1489–1497 does nothing when `AttachObject` answers false. `CanTakeObject`
(1479–1483) is the one that sends, and it sends
`"You don't have sufficient permissions to attach this object"` through
`AvatarPacket::AgentAlert`, the non-modal `SendAgentAlertMessage(text, false)`.
Its `sog.IsAttachment` arm (1973–1975) is read by the handler itself rather than
through `Scene::can_take`, because that door answers `attachment: false` on
purpose — a derez never reaches the check, TB184 and `DeRezObjects`
2915–2921's tautology — and an attach request can name a worn group, which is the
one case that tautology was written without. The duplicate refusal at 684 has no
caller on this path for the same reason: 1973–1975 lands first.

The gate's other arm is `CanTakeObject`'s own false answer, and what drives it is
a seated stranger. The method gives the owner 1977–1978 and a god 1980–1981 with
no mask test, so past those the fixture group meets the transfer test at
1983–1984: a `blank_part` carries `owner_mask` and `base_mask` both zero, and
`LinksetPermissions::from_parts` (`client_flags.rs`) forces `Transfer`
and then strips it against `base_mask & PERM_ALL_EFFECTIVE`, leaving
`effective_owner` 0. `a_stranger_is_refused_at_the_gate_and_the_owner_is_told_nothing`
is that case — the group stays unworn, the requester alone is told, and the
owner's feed holds nothing.

Wear against add is `WearReplacesAll`, read from the resolved section Q571b
installs. Without the append bit every group at the resolved point joins the
removal set, and 697–698 stops the check at the first match when the option is
off. 720 then lifts only a group whose `FromItemID` is not zero, so a temp
attachment at the point stays worn and the list grows rather than the slot
freeing; Ferroan mirrors the guard and not the outcome. What the lift is, though,
is half of one: `DetachSingleAttachmentToInv` (916) is Q571d's second
part and is not landed, so a wear-replaced group leaves the wearer's list and the
group-side registry through Q571a's door and stays in the scene, stored and
unworn, where the pin would have rezzed it on the ground and moved its inventory
row. `docs/found/Q571c.md` records the gap and names its owner.

The bound is `region.attachments`, 38 per presence, the pin's
`Constants.MaxAgentAttachments` (`OpenSim.Framework/Constants.cs` 33), and this
row decides where it is tested. The pin tests it at 703 on the copy
`sp.GetAttachments()` took at 677 and takes `sp.AttachmentsSyncLock` only at
714, which is the same moment on a single-threaded frame; Ferroan cannot rest on
that, because P2.13f's crossing receiver calls the same writer from the inbound
`PUT /agent/{id}/` handler. So `Scene::add_attachment` — Q571a's one writer of
both halves, which its own doc handed the refusal to this row — appends through
`AttachmentList::add_within`, which re-reads the list and re-tests it under one
hold of its lock immediately before the append, and a refusal writes neither
half and reports the id with the count the lock found. That is not a cap inside
`AttachmentList::add`, which stays the unbound append 5858 is: the row decides
the enforcement point, and a cap there would test the count the caller already
read. Where the pin's pre-lock snapshot would admit a second attach in that
window, Ferroan refuses it, which is a Ferroan-side tightening on a path the pin
does not bound, in the same category as `region.cross-attachments`. The same read
also closes a hole the pin has on a path it does bound: 703 subtracts the groups
the wear-replace set collected and 720 lifts only those carrying an item id, so a
temp group at the point is credited as gone and never lifted, and the wearer ends
one past the cap when the whole set is temp. `attach-bound-temp-at-point-exceeds-38`
in the fixture records the pin at 39, `a_temp_group_at_the_point_is_not_lifted`
records 720's guard here, and `docs/tranquillity-bugs/tb408-a-temp-attachment-at-the-point-is-counted-but-not-lifted.md`
names the bug; Ferroan refuses where the pin admits, and lifting the temp instead
would owe a decision of its own.

The seat is not the only read of the bound. 725–726's inventory leg runs before
it and posts a take-copy job for a group with no item id, or writes an appearance
row and arms the save for one with, and neither can be taken back once the seat
has refused — so `AttachmentList::room` reads the same count under the same lock
immediately before that leg and refuses there, and `AttachToAgent` answers
whether its seat landed so that `AttachObjectInternal` answers false and the
caller queues no save even in the window between the two reads, which P2.13f's
crossing receiver can open. `a_refused_attach_writes_neither_the_copy_nor_the_appearance_row`
holds both halves on the temp-at-the-bound shape: the appearance row and the save
arm were measured present before the fix on an asked group carrying an item id,
and the save arm on a temp one, and both are absent after it.

`AttachToAgent`'s writes land in one pass through
`StoredScene::attach_to_agent` — the parent 1144 gives the root, the group
position 1148, `AttachedPos` 1147 and the `TemporaryOnRez` clear 1180 — as
`detach_to_ground` does for the detach's five, and the seat 1152 with the point
byte 1146 and the flag 1149 goes with it, ahead of that pass and of 1130's
storage delete. The pin's order is the reverse and cannot be, because its own
test at 703 runs before both halves and its list cannot fill between them; this
row's re-test at the append can refuse after 703's mirror passed, which is the
temp-group shape [TB408](../../../docs/tranquillity-bugs/tb408-a-temp-attachment-at-the-point-is-counted-but-not-lifted.md)
records, and a refusal that had already written the parent, the offset and the
point byte would leave a group the scene calls an attachment and the presence's
list does not hold. Its per-part `RemoveFromPhysics`
(1138–1142) is `physics_prims`'s new refusal for a worn group read with the dirty
mark the pass leaves, so the frame's next sync removes the bodies the group had
instead of keeping a HUD simulated. The private-HUD kill (1156–1169) goes to
every open viewer but the wearer, over the inclusive `HUDCenter2` to
`HUDBottomRight` range 467–473 defines, and 1173's `IsSelected = false` and
1175's update schedule follow it inside the `!silent` arm. 1175 is
`ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)`, which `SceneObjectGroup.cs`
4096–4115 puts on the root and then on every part that is not it, and
`SceneObjectPart.ScheduleUpdate` (3471–3505) ORs `FullUpdate` into the word of
every part whose group is an attachment — which 1149 had set by then — so a worn
group's children are offered in full and not terse. The ground detach's
902–903 reaches the same rule and not the other shape: `ScheduleTerseUpdate`
(`SceneObjectPart.cs` 3442–3469) carries the same `IsAttachment` arm, and
`DetachSingleAttachmentToGround` never clears the flag —
`ClearPartAttachmentData` (`SceneObjectGroup.cs` 476–490) zeroes the attachment
point and the part states and leaves `m_isAttachment` set — so the pin sends
those children in full there too. Ferroan's `offer_detached` sends them terse
and `frame/tests/detach.rs` witnesses that shape, which is this side's
divergence from the pin and Q571d's to settle; `frame/tests/attach.rs` reads the
attach's offers and vouches for nothing there. 1130's
`DeleteFromStorage` is the scene's own storage-delete queue and 1131's parcel
prim-count taint keeps Q649's "not fired" stance.

What the scheduled update then carries is the pin's attachment facts and not the
store's. `CreatePrimUpdateBlock` (`LLClientView.cs` 7571–7888) reads
`part.ParentGroup.IsAttachment` at 7680 and inside it gives the root an
`AttachItemID` name-value of `AttachItemID STRING RW SV <uuid>`, taking
`FromItemID` when the group carries one and the part's own uuid when it does not
(7682–7688), and swaps the group's point into the state byte as
`(st >> 4) | (st << 4)` (7690–7691). The same method sends the root's
`RelativePosition` (`SceneObjectPart.cs` 973–989), which for a worn root is
`AttachedPos` (302) and not its `GroupPosition`, and writes `part.ParentID` at
7731, which for a worn root is the wearer's local id that 1144 gave and not zero.
`IsRoot` (144–148) stays true for the worn object, so none of the four reads the
parent word. The terse builder swaps the same point for its own attachment byte
(`CreatePartImprovedTerseBlock` 7169–7226, at 7178–7183) and sends the same
`RelativePosition` for its position (7190). `AttachmentPoint`'s getter reads
`m_rootPart.Shape.State` (`SceneObjectGroup.cs` 445–458) and its setter stores the
point raw, so the stored byte is never the wire byte. The compressed builder is
not a second place for the change: the pin's live one does carry both facts
(`CreateCompressedUpdateBlockZC` 8133–8440, its leg at 8195–8207), but a worn
group is never `IsViewerCachable` (`SceneObjectGroup.cs` 199–211 requires
`!IsAttachmentCheckFull()`, 816–820, which is true for an attachment) and the pin
sets `useCompressUpdate` from that flag and nowhere else (5029, 5063,
5206–5207), so 5295 never admits a worn group to the compressed list. Ferroan
re-reads the same guard at the drain in `compressed_update::viewer_cachable_root`,
and its compressed parent word is the rootness selector for `relative_position`
and not the full block's parent.

What the appearance write can carry is limited by where Ferroan's inventory copy
runs. `UpdateUserInventoryWithAttachment` (751–753) copies only a group whose
`FromItemID` is nil, and Ferroan's copy is Q212's take job on the region's take
worker, which answers the region and not the frame (D6): `TakeJob` carries no
reply channel, so the new item's id — which 1205 writes into `FromItemID` and
1414 puts in the appearance record — does not come back. A group that already
carries one needs no copy and its appearance write lands whole through
`AppearanceAttachments::set_attachment`, Q571d's model, with the save queue armed
behind the `changed` answer as 1415–1421 asks; a nil one gets the job and no
appearance row. `ShowAttachInUserInventory`'s `GetItem` lookup (1409–1411) has no
counterpart either, since the scene holds no inventory rows and the frame thread
does not block on the service, so the record's asset id is nil and
`AvatarAppearance.SetAttachment`'s already-attached refusal (`AvatarAppearance.cs`
661–664, whose first condition is `!existingAttachment.AssetID.IsZero()`) never
fires on a Ferroan-written record. All three are recorded in
`docs/found/Q571c.md`.

The script events are not fired. 743's `TriggerOnAttach` is the `attach` event
and Ferroan holds no script-event trigger for the frame thread to call, the gap
Q571d's ground detach records for 895; `resumeScripts` is false on this path
anyway, so 734–735's instances and resume are skipped at the pin too. No script
permission grant is added here: that is Q809's.

The recording is `fixtures/attachments/attach.txt`, a fifth fixture beside
`config`, `report`, `commands` and `detach` in the one `tools/attachments-oracle`,
and it runs the pin's own private `Client_OnObjectAttach` by reflection over the
detach round's test stack, so the point chain's outcomes, the duplicate refusal,
the append split, the wear-replace lift, the bound, the appearance write and the
save queue are the pin's and not transcriptions. Three of the refusals are not in
it, each for a reason the round measured. The take refusal and its alert cannot
be: `m_scene.Permissions` is a `ScenePermissions` whose `CanTakeObject`
(`Scene.Permissions.cs` 323–340) is an event fan-out that answers true with no
handler subscribed, and the rig installs no permissions module, so 1479's call
always succeeds; `PermissionsModule`'s own arm at 1973–1975 is therefore never
reached either, and 684 is what an already-worn group meets. The private-HUD kill
cannot be: 1164 goes out through `Scene.ForEachClient`, which is
`m_clientManager.ForEach` (`Scene.cs` 5957–5960), and the manager holds the
client `SceneHelpers.IntroduceClientToScene` registered at the emulated login
while the rig wraps its proxies onto `presence.ControllingClient` afterwards, so
the loop yields the pin's original test client and records nothing however many
presences the scene holds. The bound's race is not the pin's to record: what it
does in the window between the count it reads at 677 and the lock it takes at 714
has no reference value to match. All three are carried by `frame/tests/attach.rs`
— the first two from the source at the lines named above, the third with two
threads racing for the last place.
