Q887's wear after a failed login read follows Tranquillity
`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
(`ShowAttachInUserInventory` 1391–1423, whose `SetAttachment` at 1414 takes the
raw point with the append bit on and whose `changed && m_scene.AvatarFactory is
not null` test at 1415 arms `QueueAppearanceSave` at 1421; the ground detach's
`DetachAttachment` and its save queue at 858–861; the inventory form's two at
936–943 and 970–974, each behind the same answer) and
`Source/OpenSim.Region.CoreModules/Avatar/AvatarFactory/AvatarFactoryModule.cs`
(`SaveAppearance` 884, `SetAppearanceAssets` 921 and
`m_scene.AvatarService.SetAppearance(id, sp.Appearance)` 923 — the pin persists
the same object the wear wrote, which is why it needs no record of a change) at
Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.

The merge's own rules are `Source/OpenSim.Framework/AvatarAppearance.cs`:
`AppendAttachment` 582–605 (a point that already carries the item is skipped, one
that does not exist is created with it), `ReplaceAttachment` 607–617 (the indexer
store at 615 drops the point's whole list), `SetAttachment` 634–688 (the zero
point refusal 640, the already-attached refusal 661–665, the lift of the record
the item already sits at 668–670, the append bit 675 and the stripped key
678–684) and `DetachAttachment` 724–745 (first match in key order, and the point's
entry leaves with it once the list runs empty at 736–738). The rows the worker
merges into are read the way `Source/OpenSim.Services.Interfaces/IAvatarService.cs`
reads them back — `ToAvatarAppearance` 274 over the `_ap_` block 398–412, whose
`SetAttachment(point | 0x80, uuid, UUID.Zero)` at 411 answers every stored row's
asset as nil — and the write deletes what it does not carry in
`Source/OpenSim.Services.AvatarService/AvatarService.cs` 109–112. The write's own
`_ap_` keys are built by the same file's `AvatarData` constructor 259–271, which
keeps only a non-zero item and creates a point's list inside that test, so a
point left holding an empty list posts no key at all; its reader skips a
malformed id because 411 sits inside the `TryParse` at 410, and its clear of the
raw point at 406 is the only nil-item call the pin makes. The two reads
this row's divergence rests on are `Source/OpenSim.Services.LLLoginService/LLLoginService.cs`
632–635 and `MakeAgent` 1061, whose 1070–1073 gives a presence an empty
appearance where no avatar service answered, over
`Source/OpenSim.Services.Connectors/Avatar/AvatarServicesConnector.cs`
`GetAppearance` 87–91, whose 90 dereferences the `null` `GetAvatar` 99–140
answers at 119 and 138, and the login's own `try` at 376 whose `catch` at
691–696 fails it; the bound's neighbour is
`Source/OpenSim.Framework/Constants.cs` 33, `MaxAgentAttachments` 38.

Two more additions reproduce no C# body either. The arrival's replay
(`AttachmentChanges::reconcile`) calls the frame's own model, so it reaches
`SetAttachment` and `DetachAttachment` through the same two writes the wearer's
doors made and adds no rule of its own. And the oracle's `operations` block
(`tools/avatar-oracle/AppearanceCases.cs`) runs the pin's reader and writer over a
set of stored fields — `ToAvatarAppearance` 398–412 and the
`AvatarData(AvatarAppearance)` constructor 213–275, whose `_ap_` keys at 259–271
are the ones cited above — and records what each of them produces, so
`fixtures/avatar/appearance.json` carries the pin's observations and not a
Ferroan restatement of them.

One file is a port and the rest are not.
`crates/ferroan-region/src/appearance_save.rs` already carries the OpenSimulator
BSD-3-Clause notice from those sources with the paths and the Pin10 revision, and
this row adds `AvatarAppearance.cs` to its source list beside the two the header
already named, because `apply_changes` and `lift_item` reproduce `SetAttachment`
and `DetachAttachment`'s branches and order; its ported part stays available under
that licence, and its Ferroan-changes line is MIT. The new
`crates/ferroan-scene/src/frame/attachment_changes.rs` reproduces no C# body — the
pin keeps no list of changes to translate, because 1414 wrote the presence's own
appearance and 923 persisted that same object — so it carries Ferroan's own two
licence lines and cites the pin only for comparison, as
[docs/PORTING.md](../docs/PORTING.md)'s file-header rule allows. The record's
call sites are lines added to files that already carry their notices:
`crates/ferroan-scene/src/frame/scene_attachments.rs`,
`crates/ferroan-scene/src/frame/scene_detach.rs`,
`crates/ferroan-scene/src/frame/scene_attachment_save.rs` and
`crates/ferroan-scene/src/frame.rs`. All C# sources are OpenSimulator
BSD-3-Clause, copyright Contributors, http://opensimulator.org/
([licenses/OpenSimulator-BSD-3-Clause.txt](../licenses/OpenSimulator-BSD-3-Clause.txt)).
The C# sources are not copied into this repository.