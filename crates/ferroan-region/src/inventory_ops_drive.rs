// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (MoveInventoryItem 1685-1700 — the one MoveItems call 1691, the warning
//      its bool is spent on 1692, and the per-block GetItem loop 1694-1699
//      with the null skip 1696-1698 this worker runs; Q855's
//      RemoveInventoryItem 1855-1863 and RemoveInventoryFolder 1871-1875, the
//      one DeleteItems or DeleteFolders call each with the circuit's agent as
//      its principal, which perform_remove runs; and Q911's
//      GetDefaultScriptAsset 211-231 over AnyEngineAcceptsCompileTarget
//      233-241, the private CreateNewInventoryItem 1745-1786 whose item
//      literal 1751-1771 created_item builds and whose two answers 1775-1785
//      CreateEnd names, AddInventoryItem 614-672 which perform_create's add
//      runs through take_drive, ChangePlacement 674-688 the placement alert
//      that add logs instead of, and CreateAsset 1650-1657 the landmark
//      branch's asset; and Q912's UpdateInventoryItem
//      1016-1165 — the ownership test 1031-1032, the low-byte flag merge 1035,
//      the two landmark rules 1036-1052, the whole of the NextPermissions block
//      1063-1143 down to the one UpdateItem call at 1142, and the transaction
//      split at 1145-1159; CopyInventoryItem 1592-1644 with the library-first
//      lookup 1597-1604 and the two mask sets 1619-1644; the private
//      CreateNewInventoryItem 1745-1790; HandleLinkInventoryItem 1804-1852; and
//      AddInventoryItem 614-672, which take_drive's copy of the same method
//      already runs; and Q915's
//      MoveTaskInventoryItem 2056-2073 — the 2067 AddInventoryItem this
//      worker's move_task_item_job runs, and the 2069
//      RemoveNonCopyTaskItemFromPrim it posts back for the frame to apply —
//      with AddInventoryItem 711-715, the reply that rides whatever the add
//      answered, and AddInventoryItem 614-672 with its type-folder and root
//      fallbacks, which crate::take_drive::add_inventory_item already carries)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleMoveInventoryItem 10525-10545, which raises the event the scene's
//      method answers, and SendBulkUpdateInventory 2843-2853 with
//      SendBulkUpdateInventoryItem 2855-2859, the element give_copy carries;
//      and Q855's HandleRemoveInventoryItem 10547-10559,
//      HandleRemoveInventoryFolder 10561-10573 and
//      HandleRemoveInventoryObjects 10575-10590, the three that raise the
//      removal events, the last of them raising both folders first and items
//      after and reusing one list between the two; Q911's
//      HandleCreateInventoryItem 10411-10427, HandleCreateInventoryFolder
//      10372-10379, HandleUpdateInventoryFolder 10381-10396 with its
//      per-block raise loop 10389-10395, HandleMoveInventoryFolder
//      10398-10409, HandlePurgeInventoryDescendents 10473-10477 — the five
//      that raise the events the two new halves answer — and
//      SendInventoryItemCreateUpdate's two overloads 2861-2864 and
//      2867-2918, the 267 a made item is answered with and the callback id at
//      2896 carries through unmasked
//      carries through unmasked; and Q912's
//      HandleUpdateInventoryItem 10479-10509, HandleCopyInventoryItem
//      10511-10523 and HandleLinkInventoryItem 10429-10442, the three that
//      raise Q912's events, and SendInventoryItemCreateUpdate 2861-2920, the
//      create-update reply a copy's or a link's new item is answered with;
//      Q915's HandleMoveTaskInventory 10643-10650, which raises OnMoveTaskItem
//      with the packet's folder, local id and item id and nothing else; and
//      Q929's HandleActivateGestures 11504-11518 and
//      HandleDeactivateGestures 11520-11532, the two that raise one event per
//      block and answer nothing)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (Scene.SubscribeToClientInventoryEvents 3670-3689: 3679 subscribes
//      OnUpdateInventoryItem to UpdateInventoryItem, 3680 OnCopyInventoryItem
//      to CopyInventoryItem and 3672 OnLinkInventoryItem to
//      HandleLinkInventoryItem, which is why all three events reach this worker
//      and why a packet of N blocks is N invocations of the one method)
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//     (CanCreateUserInventory 2478-2488, the gate 170-171 refuses a create
//      with and 1812-1813 refuses a link with;
//      CanCopyUserInventory 2496-2502, which reads neither of its two arguments;
//      IsAdministrator 617-631; m_bypassPermissionsValue's initializer at 82 and
//      m_allowedScriptCreators at 96, read from the `allowed_script_creators`
//      key at 175-176)
//   Source/OpenSim.Framework/AnimationSet.cs
//     (createBasePermitions 39 and createNextPermitions 40, and
//      enforceItemPermitions 58-83, the two masks the animation-set case at
//      Scene.Inventory.cs 1774-1775 narrows a new item's permissions to)
//   Source/OpenSim.Framework/CustomTypes.cs
//     (CustomInventoryType.AnimationSet 36-40, the 0x60 the same case tests for)
//   Source/OpenSim.Region.CoreModules/Avatar/Dialog/DialogModule.cs
//     (SendAlertToUser 83-86, the "Failed to create item" alert at
//      Scene.Inventory.cs 1785)
//   Source/OpenSim.Region.CoreModules/Avatar/Gestures/GesturesModule.cs
//     (Q929's ActivateGesture 82-95 and DeactivateGesture 97-110 — the per-item
//      GetItem at 86 and 101, the one bit each moves at 89 and 104 and the
//      UpdateItem that follows at 90 and 105, with the module's own null branch
//      at 93-94 and 108-109; the walk lives in gesture_save and this file's
//      gesture_job only frees the job's place)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (MoveItems 487-514 and GetItem 536-561 — the two calls, the two parallel
//      lists MoveItems sends, and the null an outage answers with; Q855's
//      DeleteFolders 375-378 over 385-404, whose two-argument form sends no
//      ONLYIFTRASH, and DeleteItems 516-534; and Q911's AddFolder 344-358,
//      UpdateFolder 360-366, MoveFolder 368-373 and PurgeFolder 406-411, the four
//      writes the folder half makes, over GetFolder 630-648 which catches
//      everything and answers null and GetFolderForType 190-199 which catches
//      nothing; and Q938's GetFolderForType 190-199, the one read the
//      task-inventory delete's worker makes and the one destination no packet
//      carries, its CheckReturn null at 195-196 being the answer
//      `Scene.Inventory.cs` 1922 tests nothing for)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (Q911's CreateNewInventoryItem 162-302 — the folder gate 173-183, the
//      presence test 199 with its else 296-301, the landmark branch 205-223,
//      the branch switch 224-287 and the tail call 289-294 — and
//      GenerateLandmark 304-313, whose two out parameters are both empty)
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (Q911's HandleCreateInventoryFolder 639-649,
//      HandleUpdateInventoryFolder 660-679, HandleMoveInventoryFolder
//      681-696, HandlePurgeInventoryDescendents 703-718 and
//      PurgeFolderAsync 720-735, the five scene methods the folder half runs)
//   Source/OpenSim.Services.Connectors/Asset/AssetServicesConnector.cs
//     (Q911's Store 314-378, the null a missing server URI answers with at
//      347-348, the echoed id it writes to asset.ID at 372 whenever it parses
//      as a UUID and is not zero (368), and AssetBase.cs's ID 211-215 and
//      FullID 303-307 forwarding to one metadata field whose setter 321-330
//      takes a parseable value into both halves — which is why 218 reads the
//      replacement and not the id CreateAsset drew)
//   Source/OpenSim.Framework/AnimationSet.cs
//     (Q911's createBasePermitions 39, createNextPermitions 40 and
//      enforceItemPermitions 59-85, the narrowing an animation-set item takes)
//   Source/OpenSim.Framework/Constants.cs
//     (Q911's DefaultScriptID 73, EmptyNotecardID 78 and DefaultMaterialID 82,
//      the three default assets the branch switch hands an item)
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (Q911's WithTarget 156-165, which clears the subtype byte and the
//      LslOnLuau bit, so the flags a script item keeps are zero at this pin)
//   Source/OpenSim.Region.Framework/Interfaces/IScriptEngineSelection.cs
//     (Q911's AcceptsCompileTarget 41, the default false no engine in the pin
//      overrides, which is what makes that last one so)
//   Source/OpenSim.Services.InventoryService/XInventoryService.cs
//     (Q855's DeleteFolders 598-617 — the m_AllowDelete refusal 600-601, the
//      trash walk's skip 608-609 and the log line commented out at 610, the
//      three perform_remove's nil-folder rule stands in for — and DeleteItems
//      724-753, which has no id guard on either of its two roads)
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//     (SendBulkUpdateInventoryItem 466-516, the element's twenty fields)
//   Source/OpenSim.Framework/InventoryItemBase.cs
//     (the SaleType field 345, a byte the element narrows)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's inventory-operations worker for the viewer's own inventory
//! moves, removals, creates, folder writes, edits, gesture toggles and the
//! items a viewer drags out of an object's contents (Q854, P5.101; Q855,
//! P5.102; Q911, P5.117; Q912, Q915 and Q929): one task drains the queue the
//! frame's ten doors admit onto, because the frame thread does no I/O (D39) and
//! a move is two service calls per block.
//!
//! The ten are [`TerrainFrame::inventory_move_items`] and
//! [`TerrainFrame::inventory_remove_items`], Q854's and Q855's;
//! [`TerrainFrame::inventory_create_item`] and
//! [`TerrainFrame::inventory_folder_op`], Q911's;
//! [`TerrainFrame::inventory_update_items`], [`TerrainFrame::inventory_copy_items`]
//! and [`TerrainFrame::inventory_link_items`], Q912's;
//! [`TerrainFrame::move_task_inventory`], Q915's; and
//! [`TerrainFrame::activate_gestures`] and [`TerrainFrame::deactivate_gestures`],
//! Q929's. The count's own row, `docs/limits/region.inventory-op-jobs.md`, is
//! the bound's readout.
//!
//! The order and the calls are `Scene.MoveInventoryItem`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` 1685-1700 at
//! Pin10 `7dbaf74dd6`), which `Scene.SubscribeToClientInventoryEvents`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.cs` 3670-3690) subscribed for
//! `OnMoveInventoryItem` and which
//! `LLClientView.HandleMoveInventoryItem`
//! (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 10525-10545)
//! raises from the packet: one `MoveItems` call for the whole list, then one
//! `GetItem` read-back per block in packet order, and one
//! `SendBulkUpdateInventory` for every row that came back. The read-back's
//! element is the frame's (`ferroan_scene::inventory_transfer::
//! bulk_update_element`, recorded from
//! `Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs`
//! 466-516) and its queueing is the frame's (`TerrainFrame::move_item_done`),
//! as the give and the IAR walk already do; this worker holds the two service
//! calls and the order the pin makes them in.
//!
//! Two things the pin does and this worker does not copy, both recorded in
//! [docs/found/Q854.md](../../../docs/found/Q854.md):
//!
//! * The name the packet carries never reaches the service. The handler builds
//!   each `InventoryItemBase` with `Name = Util.FieldToString(datablock.NewName)`
//!   (10538), but `XInventoryServicesConnector.MoveItems`
//!   (`Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`
//!   487-514) reads only `item.ID` and `item.Folder` off it and sends two
//!   parallel id and folder lists, so a viewer that renames an item by moving
//!   it does not rename it at the pin either. [`InventoryClient::move_items`]
//!   takes the same two lists and this worker fills them the same way; the name
//!   is decoded, carried on the job and dropped at the service call, as it is
//!   at the pin's.
//! * A packet with no blocks makes no call. The pin's handler raises the event
//!   with an empty list and `MoveItems` still runs, sending a `MOVEITEMS`
//!   request with no ids at all, which can move nothing and answers whatever
//!   the service answers an idless request; the warning at 1692 is the only
//!   observable. Ferroan skips the call, so the store and the mover see the
//!   same nothing and one request and one warning line fewer are spent.
//!
//! A refusal and a failure are two different things and the pin tells them
//! apart, as this worker does: `MoveItems` answering `False` is the warning at
//! 1692 with the read-backs running whatever it said, so the mover is still
//! told the rows the service holds; a request that never reached the service is
//! the connector's uncaught exception (`XInventoryServicesConnector.cs`
//! 487-514 catches nothing there), which leaves `Scene.MoveInventoryItem` at
//! 1691 with no read-back and nothing sent, and Ferroan's client answers `Err`
//! for that same transport failure, so the worker ends the job there. Both log
//! lines name the item and the error.
//!
//! The removal half is `Scene.RemoveInventoryItem`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` 1855-1863) and
//! `Scene.RemoveInventoryFolder` (1871-1875) at the same revision, and it is
//! one service call each and nothing sent back. `HandleRemoveInventoryItem`
//! (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs`
//! 10547-10559), `HandleRemoveInventoryFolder` (10561-10573) and
//! `HandleRemoveInventoryObjects` (10575-10590) read their blocks into
//! `List<UUID>`s and raise the matching event; 284 raises both from one packet,
//! folders first and items after and one list reused between the two at 10586,
//! which is the order [`perform_remove`] deletes in. Each scene method passes
//! `remoteClient.AgentId` — the circuit's own agent, never an id off the packet
//! — as the principal, and discards the answer.
//!
//! Two things the removals do differently, both recorded in
//! [docs/found/Q855.md](../../../docs/found/Q855.md):
//!
//! * A nil folder id is dropped and reported before the delete. The pin has no
//!   such check: a nil id reaches `DeleteFolders`
//!   (`Source/OpenSim.Services.InventoryService/XInventoryService.cs`
//!   598-617), whose `ParentIsTrashOrLost` finds no row for the zero UUID and
//!   skips it at 608-609, silently — the loop's one log line at 610 is
//!   commented out. Ferroan filters the nil ids out, reports them under
//!   `inventory.remove-nil-folder` once for the packet, and deletes the rest,
//!   so the same nothing is deleted and a readout says so.
//! * An idless removal still spends its request. Which calls a job makes is
//!   decided by the packet's own id and not by the lengths of its lists, so a
//!   folder list the filter leaves empty still sends `DELETEFOLDERS` with
//!   `METHOD` and `PRINCIPAL` and no `FOLDERS` key — `ServerUtils.BuildQueryString`
//!   (`Source/OpenSim.Server.Base/ServerUtils.cs` 355-414, its `List<string>` arm
//!   365-376) appends one `KEY[]=` term per list item at 373 and nothing for an
//!   empty one, which is what `build_query_string`
//!   (`crates/ferroan-http/src/query.rs` 312-348) writes. What the pinned service
//!   answers for such a request is `False` and not `True`:
//!   `XInventoryInConnector.HandleDeleteFolders`
//!   (`Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs`
//!   485-511) indexes the missing key at 489 and throws, the dispatch catches at
//!   175-178 and returns `FailureResult()` at 180, which is `BoolResult(false)`
//!   at 202-205. That is the refusal arm and not the failure one, so the job
//!   carries on to the items.
//!
//! The task-inventory move is a third job on the same queue and a shorter one.
//! `Scene.MoveTaskInventoryItem` (`Source/OpenSim.Region.Framework/Scenes/Scene.
//! Inventory.cs` 2056-2073) runs after `Scene.ClientMoveTaskInventoryItem`
//! (2082-2114) has resolved the part, found the row, put `CanCopyObjectInventory`
//! (`Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs`
//! 2273-2309) over it and built the copy with `CreateAgentInventoryItemFromTask`
//! (1950-2023) — all of it store reads, all of it on the frame thread, in
//! `ferroan_scene`'s `frame/scene_task_inventory_move.rs` — and what is left for
//! this worker is 2067's `AddInventoryItem` and nothing else, because 2069's
//! `RemoveNonCopyTaskItemFromPrim` (2028-2047) writes the store and the store's
//! lock is not the worker's. The reply is 711-715's: `AddInventoryItem(item)`
//! and then `SendInventoryItemCreateUpdate(item, 0)`, the `bool` 614-672 answers
//! discarded, so the mover hears about the item whatever the service said, and
//! the frame's completion — and with it the prim-side removal — is posted
//! unconditionally too, after the reply on the same channel so the frame
//! applies them in the pin's order. The service call itself is
//! `crate::take_drive::add_inventory_item`, Q212's and Q683's port of 614-672
//! with its type-folder and root fallbacks, and the reply's payload is
//! `crate::buy_drive::create_update_item`, Q683's over the row the add placed.
//! One divergence, inherited and now closed here (Q941 FIX 2): 661's
//! `ChangePlacement` (674-688) had no Ferroan path on this road — the caller
//! spent the add's `Err` and discarded its `Ok` whole, so an item the service
//! placed in a folder other than the one the packet named was never announced;
//! the `Moved` answer's arm below posts its three ahead of the reply, the order
//! 661-inside-the-2067-add gives.
//!
//! The create half is `InventoryAccessModule.CreateNewInventoryItem`
//! (`Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs`
//! 162-302 at Pin10 `7dbaf74dd6`) over the private
//! `Scene.CreateNewInventoryItem` (`Scene.Inventory.cs` 1745-1786), which
//! `LLClientView.HandleCreateInventoryItem` (10411-10427) raises from packet
//! 305, and it keeps the pin's order exactly: the folder gate (173-183) first,
//! then the presence test (199), then the landmark branch (205-223) or the
//! asset-type switch (224-287), then the add and the answer. The gate runs
//! before the frame is asked anything, so a create the pin would refuse costs
//! Ferroan no request; the answer is the 267 `SendInventoryItemCreateUpdate`
//! (2867-2918) writes, carrying the packet's callback id through unmasked
//! (2896), and it goes out only when the item was stored (1775-1778). A
//! refused add sends the creator a `Failed to create item` dialog (1781) and
//! the warning at 1782-1784 instead.
//!
//! Three things the pin does here and this worker does not copy, each recorded
//! in [docs/found/Q911.md](../../../docs/found/Q911.md):
//!
//! * The agent-transaction branch (185-197) is not ported, because Ferroan has
//!   no counterpart for `IAgentAssetTransactions` and no `AssetUploadRequest`
//!   for one to act on; Q931 owns creation from a nonzero upload transaction.
//!   The pin's module is not null there by nature: `AssetTransactionModule`
//!   registers the interface in `AddRegion` (`AssetTransactionModule.cs` 67)
//!   and `Scene.cs` 1706 retrieves it, so where a deployment loads the module
//!   190's test passes and 192's `HandleItemCreationFromTransaction` runs, its
//!   true ending the create at 193-194. What the shipped startup path does is
//!   leave it unloaded - `LoadRegionsPlugin.cs` 110-111 is commented out - so
//!   the null the pin meets by default is a configuration answer and not a
//!   property of the pin. The packet's transaction id rides the job here and
//!   is read by nothing.
//! * The presence gate's error line (298-300) names the agent's UUID and the
//!   folder-create and add-failure warnings (1782-1784,
//!   `Scene.PacketHandlers.cs` 645-647 and 674-676) name `remoteClient.Name`,
//!   which no Ferroan read carries to a worker. Ferroan's lines name the agent
//!   id and the item id instead.
//! * The script's compile target is folded. `GetDefaultScriptAsset`
//!   (`Scene.Inventory.cs` 211-231) asks whether a loaded engine takes the
//!   viewer's target (`AnyEngineAcceptsCompileTarget` 233-241, over
//!   `IScriptEngineSelection.AcceptsCompileTarget` 41, whose default `false`
//!   no engine in the pin overrides), and with none that does it answers
//!   `Constants.DefaultScriptID` and clears the flags with
//!   `ScriptCompileTargets.WithTarget` (`ScriptCompileTarget.cs` 156-165) —
//!   which over a byte-valued subtype leaves zero. Ferroan's script engine is
//!   the pinned SLua one and takes no compile target, so the branch is that
//!   one road: `DefaultScriptID` and flags 0, whatever subtype the viewer
//!   sent.
//!
//! The landmark branch is the only one that stores an asset (214-215). The pin
//! discards `Store`'s answer and not its effect, and the id the item carries is
//! `asset.FullID` (218): `AssetServicesConnector.Store` writes a differing
//! echoed id to `asset.ID` (372) whenever it parses as a UUID and is not zero
//! (368), `AssetBase.ID` (211-215) forwards to `AssetMetadata.ID`, whose setter
//! (321-330) takes a parseable value into **both** `m_id` and `m_fullid`, and
//! `FullID`'s getter (303-307) returns `m_fullid` (Q911 finding 1, which the
//! review measured against the compiled pin and read the replacement back). So
//! a store that answers an id of its own replaces the one the `UUID.Random()`
//! `CreateAsset` drew (`Scene.Inventory.cs` 1650-1657, which is what 214's
//! `m_Scene.CreateAsset` reaches and not the module's own private one at
//! 1411-1420), and one that answers a zero, an empty string, a document that
//! parses as no UUID or nothing at all leaves it alone — the four outcomes
//! [`AssetClient::store`] answers with an id or a `None`. A region with no
//! asset server configured holds `None` here, which is the pin's null
//! `m_ServerURI` at 347-348: `Store` returns null without a request and the id
//! is unchanged. The asset text is `GenerateLandmark`'s (304-313), whose two
//! `out` parameters are both `string.Empty`, so the name and the description
//! the branch passes on (209-210) are the packet's own; the text is
//! `ferroan_scene::inventory_edits::generate_landmark_text`'s and is pure
//! ASCII, which is what makes `osUTF8.GetASCIIBytes` (208) a copy of it.
//!
//! The folder half is the five scene methods behind packets 273, 274, 275 and
//! 285 (`Scene.PacketHandlers.cs` 639-649, 660-679, 681-696, 703-718 and
//! `PurgeFolderAsync` 720-735). None of them answers the viewer, so a folder
//! job's place in the bound is freed by the worker and not by a delivery, as a
//! removal's is. Only the purge is not run by this worker: 709-712 raises
//! `PurgeFolderAsync` on the thread pool behind a `FireAndForget` and returns, so
//! [`run`] hands a purge to a task of its own under `region.inventory-purges` —
//! four places per region, the fifth refused with the readout — and gives its
//! place in the bound back at the hand-off (Q911 finding 6). Queued with the other
//! three it would have held every later write of every viewer in the region for
//! the length of one `PurgeFolder` call, and the pin does not order a purge
//! against the writes behind it either. Two of the four read each folder back
//! before writing it, and
//! the two that do stop their walk where the pin's does: `UpdateFolder` and
//! `MoveFolder` catch nothing (`XInventoryServicesConnector.cs` 360-366 and
//! 368-373) and `MakePostDicRequest` rethrows at 847 over the parse at 841, so a
//! request that never reached the service or one whose reply the reader cannot
//! parse escapes the per-block raise loop (`LLClientView.cs` 10389-10395 and
//! 10404-10408) and the blocks behind it are never attempted, which is
//! [`perform_folder`]'s `return` on an `Err`. An answered refusal is the other
//! answer and stops nothing: 674-676 and 688 log it and the walk goes on, which
//! is why the two have to stay two. `GetFolder`, which both read with,
//! catches everything and answers null (630-648), so an outage reads there as a
//! missing folder and not as a stopped walk.
//!
//! The three edits are Q912 (P5.118): `Scene.UpdateInventoryItem`
//! (`Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs` 1016-1166),
//! `Scene.CopyInventoryItem` (1592-1645) and the private
//! `Scene.HandleLinkInventoryItem` (1804-1848), the last two of them sharing
//! `CreateNewInventoryItem`'s private core (1745-1786) with it. [`EditGates`]
//! carries what the worker reads from outside the inventory service — the
//! permissions module's two gates, the staff gate and the in-process library —
//! and [`spawn`] takes it, so the two sites that build a worker both name it.
//!
//! Four things the pin does and this worker does not copy, all recorded in
//! [docs/found/Q912.md](../../../docs/found/Q912.md):
//!
//! * A non-zero transaction id stores the item and sends nothing. The pin spends
//!   it on one branch only: 1144-1147 hands it to
//!   `AgentTransactionsModule.HandleItemUpdateFromTransaction` and 1148-1158
//!   sends the `sendUpdate` bulk element only on the zero side. Ferroan has no
//!   asset-transaction machinery, so the write at 1141 runs whatever the id is
//!   and the reply is sent only when the id is zero. The item is stored either
//!   way, which is the half a viewer can see.
//! * `GetItem`'s failure and `UpdateItem`'s are two different things, as the
//!   move's two are. `GetItem`'s connector catches its own request exceptions
//!   (`Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs`
//!   536-561) and answers null, so 1028's `is not null` is false, 1162-1164
//!   logs, the block is skipped and the next one runs. `UpdateItem`'s connector
//!   catches nothing, so its throw escapes `Scene.UpdateInventoryItem` at 1141
//!   and out of the handler's loop (`Source/OpenSim.Region.ClientStack.LindenUDP/
//!   LLClientView.cs` 10485): the blocks behind it are not written and nothing
//!   is sent, which is what [`perform_update`]'s `Err` arm does by returning.
//! * The copy's other-agent arm needs no permissions read. 1634-1636 asks
//!   `m_permissions.BypassPermissions() || m_permissions.CanCopyUserInventory(...)`,
//!   and `m_permissions` is the `ScenePermissions` hub (`SceneBase.cs` 169,
//!   built at `Scene.cs` 1277), whose two gates each walk the subscribed
//!   handlers and answer `true` when there are none
//!   (`Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs` 222-234 and
//!   1225-1237). So the clause is true in all three states a region can be in:
//!   no permissions module at all, the module loaded and bypassing, and the
//!   module loaded and enforcing — under the last, the hub's handler is
//!   `PermissionsModule.CanCopyUserInventory`
//!   (`Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs`
//!   2496-2502, subscribed at 316), which reads neither of its two arguments and
//!   answers `true`. The arm reduces to the `Transfer` bit, so
//!   [`EditGates::bypass`] is read by the link's gate and by no other.
//! * A link's presence gate reads the frame and not the inventory service. 1815's
//!   `TryGetScenePresence` is answered by [`TerrainFrame::presence`], which is a
//!   request on the frame's own channel and not an I/O, and a read that is
//!   refused answers absent with a log line rather than failing the job: the pin
//!   has no failure state there, only false (1844-1847).
//!
//! The gesture half is `GesturesModule.ActivateGesture`
//! (`Source/OpenSim.Region.CoreModules/Avatar/Gestures/GesturesModule.cs` 82-95)
//! and `DeactivateGesture` (97-110) at the same revision, and it is not one call
//! but one per item: the module reads the row at 86, moves bit 1 at 89 or 104
//! and writes the whole item back at 90 or 105. `HandleActivateGestures`
//! (`Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs` 11504-11518)
//! and `HandleDeactivateGestures` (11520-11532) raise one event per block and
//! answer the viewer nothing, so — as with a removal — there is no delivery to
//! post and [`gesture_job`] frees the job's place itself. The walk is
//! [`crate::gesture_save::perform_gesture`], split out because it is the module's
//! and not this worker's.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_edits::generate_landmark_text;
use ferroan_scene::inventory_ops::{
    CopyJob, CreateJob, FolderJob, FolderOp, GestureJob, InventoryCreateFacts, LinkJob, MoveJob,
    MoveTaskItemJob, OpAnswer, OpDelivery, OpJob, RemoveJob, RemoveTaskItemJob, UpdateJob,
};
use ferroan_scene::inventory_transfer::{FOLDER_TYPE_TRASH, GiveCopy, folder_type_defined};
use ferroan_scene::landmark_asset::ASSET_LANDMARK_TYPE_CODE;
use ferroan_services::Asset;
use ferroan_services::library::{Library, LibraryItem};
use ferroan_types::{
    PERM_ALL, PERM_ALL_AND_EXPORT, PERM_ALL_AND_EXPORT_NO_MOD, PERM_COPY, PERM_EXPORT,
    PERM_FOLDED_MASK, PERM_MODIFY, PERM_TRANSFER,
};
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::buy_drive::{create_update_item, moved_item};
use crate::inventory::{InvFolder, InvItem, InventoryClient, InventoryError};
use crate::remote_asset::AssetClient;
use crate::staff::StaffGate;
use crate::take_drive::add_inventory_item;

/// `InventoryItemFlags.ObjectOverwriteNextOwner`, the bit 1104 sets when the
/// stored item's next-owner mask is about to change. The enum is not in
/// `Source/`: it is the `OpenMetaverse` assembly's (1.2.0.0, `UInt32`), and
/// `fixtures/give/cases.json`'s `enums` block with its `underlying` sub-block is
/// the recorded witness of the values below.
const FLAG_OVERWRITE_NEXT_OWNER: u32 = 1 << 20;
/// `InventoryItemFlags.ObjectOverwriteEveryone`, 1108.
const FLAG_OVERWRITE_EVERYONE: u32 = 1 << 19;
/// `InventoryItemFlags.ObjectOverwriteGroup`, 1112.
const FLAG_OVERWRITE_GROUP: u32 = 1 << 18;
/// `InventoryItemFlags.ObjectSlamSale`, 1131.
const FLAG_SALE: u32 = 1 << 12;
/// The mask 1035 keeps of the block's flags: `~(uint)255`, written as the
/// literal so the read is the read.
const FLAG_HIGH_BITS: u32 = !0xff;
/// The other half of 1035's `(itemUpd.Flags & (uint)255)`, named so the merge
/// reads as the pin's two halves and not as a complement of a complement.
const FLAG_LOW_BYTE: u32 = 0xff;
/// The mask 1137 keeps of the stored item's flags: `0xfffffff0`, the same eight
/// bits the pin writes out in full.
const FLAG_KEEP_HIGH_NIBBLE: u32 = 0xffff_fff0;
/// `InventoryType.Wearable`, the type 1135's low-nibble rule is for.
const INV_TYPE_WEARABLE: i32 = 18;
/// `CustomInventoryType.AnimationSet` (`Source/OpenSim.Framework/CustomTypes.cs`
/// 36-40), an `sbyte` and so 96 and not `0x60 & 0x7f`.
const INV_TYPE_ANIMATION_SET: i32 = 0x60;
/// `AnimationSet.createBasePermitions`
/// (`Source/OpenSim.Framework/AnimationSet.cs` 39), the mask 78-79 keeps.
const ANIMATION_BASE_PERMISSIONS: u32 = PERM_ALL;
/// `AnimationSet.createNextPermitions` (40), the mask 81 keeps.
const ANIMATION_NEXT_PERMISSIONS: u32 = PERM_COPY | PERM_MODIFY;
/// The `"HG "` prefix 1038-1042 restores on a landmark whose name lost it.
const LANDMARK_HG_PREFIX: &str = "HG ";
/// The tail marker 1044 searches a landmark description for.
const LANDMARK_URL_TAIL: &str = "@ htt";

/// What the three edits read from outside the inventory service (Q912), built
/// once at the two spawn sites in `startup.rs` and held by the worker for its
/// life. The four fields are the four things a viewer's edit reaches that the
/// service does not answer.
pub struct EditGates {
    /// `PermissionsModule.m_bypassPermissions` (158: `serverside_object_
    /// permissions` inverted, and left at its field default 81 when no
    /// `DefaultPermissionsModule` is loaded), which the region resolves as
    /// `staff_permissions != StaffPermissions::Enforce`, the same way the rez,
    /// buy and save workers do (`fetch_caps.rs` 292-301).
    ///
    /// It is read by [`EditGates::can_create_user_inventory`] and by no other
    /// arm here: the copy's other-agent branch asks it at 1635, but the call
    /// beside it answers the same thing under either state, so that branch
    /// reduces to its `Transfer` bit and names no gate.
    pub bypass: bool,
    /// `m_allowedScriptCreators == UserSet.Administrators` (96, read at 175-176
    /// and tested at 2484), which `config.rs` reads off the same two sections
    /// and the same `ParseUserSetConfigSetting` parse (583-608) as the editors
    /// key, into `RegionConfig::script_creators_admins_only` (329). Only the
    /// LSL inventory type reaches it (2483).
    pub script_creators_admins_only: bool,
    /// `PermissionsModule.IsAdministrator` (617-631), the second half of 2484's
    /// clause. `None` on a region that bound no staff gate, which answers the
    /// question false for every agent — the gate the pin's own `IsAdministrator`
    /// answers for a user id it knows nothing about.
    pub staff: Option<StaffGate>,
    /// The in-process library, which is `LibraryService` at 1600-1601 and
    /// 1621-1623. An absent one holds no items and no owner, so both reads
    /// answer nothing and the copy takes its inventory road whatever the region
    /// was configured with.
    pub library: Library,
}

impl EditGates {
    /// `LibraryService.LibraryRootFolder.FindItem(oldItemID)` (1601): the
    /// library's flat id index, which finds an item wherever in the tree it
    /// sits. `None` when the library is absent or holds no such id.
    fn library_item(&self, id: Uuid) -> Option<&LibraryItem> {
        self.library.item(id)
    }

    /// `Permissions.CanCreateUserInventory(invType, remoteClient.AgentId)`,
    /// which 1812-1813 refuses a link with, and which is two calls at the pin.
    ///
    /// The first is the hub: `m_permissions` is the `ScenePermissions`
    /// (`SceneBase.cs` 169, built at `Scene.cs` 1277) and its gate walks the
    /// subscribed handlers, answering `true` when there are none
    /// (`Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs`
    /// 1185-1197). The second is the handler `PermissionsModule.AddRegion`
    /// subscribes to it (`Source/OpenSim.Region.CoreModules/World/Permissions/
    /// PermissionsModule.cs` 315): the private `CanCreateUserInventory` at
    /// 2478-2488.
    ///
    /// Both halves are here and neither is more than a read. A region with no
    /// permissions module has no handler and the hub answers `true` for every
    /// type, which is what [`EditGates::bypass`] being true gives here too: 2481
    /// answers `m_bypassPermissionsValue`, whose initializer is `true` (82) with
    /// no runtime door in Ferroan (`fetch_caps.rs` 299-300). Under enforcement
    /// 2483-2485 refuses only the LSL type, only under `Administrators`, and
    /// only when the agent is not an administrator — the last of which
    /// [`crate::staff::StaffGate::is_administrator_with_level`] answers, and
    /// which is false for every agent when the region bound no gate.
    ///
    /// `level` is the **present** agent's account level, read off the
    /// `GodController` the frame carries on their viewer link
    /// (`TerrainFrame::viewer_level`), and `None` when no viewer carries that
    /// agent. It is not a second opinion beside the gate's own: 2484's clause
    /// reaches `IsAdministrator`, whose last step is `IsGridAdministrator`, and
    /// that reads the presence first at `PermissionsModule.cs` 650-652 and only
    /// falls through to the account service at 654-656 when there is none. A
    /// grid god therefore has to be admitted on the level in front of the gate
    /// and not on a lookup that expires an hour later and is refused outright
    /// once the cache is full (`staff.rs` 351-356) — Q912 FIX 7. The two estate
    /// clauses of 617-631 and the `m_allowGridAdmins` key stay inside
    /// `is_administrator_with_level`, so nothing here re-derives them.
    fn can_create_user_inventory(&self, inv_type: i8, agent: Uuid, level: Option<i32>) -> bool {
        if self.bypass {
            return true;
        }
        if i32::from(inv_type) != ferroan_scene::INV_TYPE_LSL {
            return true;
        }
        if !self.script_creators_admins_only {
            return true;
        }
        self.staff
            .as_ref()
            .is_some_and(|gate| gate.is_administrator_with_level(agent, level))
    }

    /// 2481-2484's three clauses that read nothing outside this struct,
    /// asked before [`EditGates::can_create_user_inventory`]'s level argument
    /// is gathered. True when a create of this type in this configuration can
    /// be refused, and so the agent's level has to be read.
    ///
    /// The C# short-circuits in the same order: `m_bypassPermissions` at
    /// 2481 returns before the type is tested, `(int)InventoryType.LSL ==
    /// invType` at 2483 returns before the state is tested, and
    /// `m_allowedScriptCreators == UserSet.Administrators` at 2483's second
    /// clause returns before `IsAdministrator(userID)` — the only clause that
    /// reads anything from outside. A create that cannot be refused therefore
    /// never asks for a level, and the default configuration puts no request
    /// on the frame's channel for any create at all. Q911 finding 2.
    ///
    /// This is a question about cost and not about the answer: a false here is
    /// also a true from [`EditGates::can_create_user_inventory`], each of the
    /// three clauses being one of that function's own early returns.
    fn create_gate_may_refuse(&self, inv_type: i8) -> bool {
        !self.bypass
            && i32::from(inv_type) == ferroan_scene::INV_TYPE_LSL
            && self.script_creators_admins_only
    }
}

/// Spawn the one inventory-operations worker. The inbox comes from
/// [`TerrainFrame::inventory_op_inbox`]. Shutdown cancels the task and joins it
/// (`ferroan_region::startup`'s `stage_shutdown`): the task owns the frame while
/// it waits for the next job, and the frame owns the sender, so a start that
/// left it running kept both alive for the life of the runtime.
///
/// `assets` is `None` for a region with no asset service URI, which is the pin's
/// null `m_ServerURI`: the landmark branch's `Store` (215) answers null without
/// a request and the item keeps the id `CreateAsset` gave it
/// (`AssetServicesConnector.cs` 347-348). Every other job kind ignores it.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<OpJob>,
    inventory: InventoryClient,
    assets: Option<AssetClient>,
    gates: EditGates,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, inventory, assets, gates).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<OpJob>,
    inventory: InventoryClient,
    assets: Option<AssetClient>,
    gates: EditGates,
) {
    // The purge hand-off (Q911 finding 6), and the only thing in this loop that
    // is not a job run to completion before the next one is taken.
    let mut purges = PurgePool::new();
    while let Some(job) = inbox.recv().await {
        match job {
            OpJob::Move(job) => move_job(job, &frame, &inventory).await,
            OpJob::Remove(job) => remove_job(job, &inventory).await,
            OpJob::MoveTaskItem(job) => move_task_item_job(job, &frame, &inventory).await,
            OpJob::Create(job) => {
                create_job(job, &frame, &inventory, &gates, assets.as_ref()).await
            }
            // 709-712 raises `PurgeFolderAsync` on the thread pool behind a
            // `FireAndForget` and returns, so the pin orders a purge against
            // nothing that follows it. This loop orders every admitted job
            // against every other so that two writes of one agent to one folder
            // stay in admission order, which makes a purge queued here a stop on
            // every later write of every viewer in the region for the length of
            // one `PurgeFolder` call. Only the purge leaves the queue: it is
            // handed to a task of its own under `region.inventory-purges`, which
            // is the pin's own hand-off and not a second rule.
            OpJob::Folder(job) => match job {
                FolderJob {
                    actor,
                    op: FolderOp::Purge(folder_id),
                    slot,
                } => {
                    let handed = purges.hand_off(actor, folder_id, &inventory);
                    // The job's place in `region.inventory-op-jobs` goes back at
                    // the hand-off and not at the purge's end, because from this
                    // line the purge is not a job waiting on this loop — and it
                    // goes back whether the hand-off was taken or refused, since
                    // a refused purge makes no call at all. The drop is the free,
                    // as it is in [`folder_job`].
                    drop(slot);
                    if !handed {
                        // The trash stays and the viewer is told nothing, which
                        // is what the pin's own fire-and-forget tells them: its
                        // handler returned at 712 whatever the pool did. The
                        // readout is `PurgePool::hand_off`'s and not a second
                        // line here.
                        tracing::debug!(
                            "ferroan-region: the purge of folder {folder_id} for {actor} was refused; {INVENTORY_PURGES} purges are already in flight for this region"
                        );
                    }
                }
                job => folder_job(job, &inventory).await,
            },
            OpJob::RemoveTaskItem(job) => remove_task_item_job(job, &frame, &inventory).await,
            OpJob::Update(job) => update_job(job, &frame, &inventory).await,
            OpJob::Copy(job) => copy_job(job, &frame, &inventory, &gates).await,
            OpJob::Link(job) => link_job(job, &frame, &inventory, &gates).await,
            OpJob::Gesture(job) => gesture_job(job, &inventory).await,
        }
    }
    // The frame's sender is gone, so this loop has no more jobs and the purges
    // handed on so far finish here, the way the pin's thread pool finishes them
    // after its handler has returned. A region's stop does not reach this line:
    // it aborts the worker (`crates/ferroan-region/src/startup.rs` 3843-3846),
    // which drops the set and cancels the purges with it.
    purges.drain().await;
}

/// `region.inventory-purges`: how many purges one region runs beside the ordered
/// worker (Q911 finding 6).
///
/// The pin's ceiling here is no ceiling at all — `Util.FireAndForget`
/// (`Util.cs` 193, 3358 ff.) hands `PurgeFolderAsync` to an unbounded thread
/// pool — so 4 is a Ferroan bound and not a ported one, and its row is
/// `docs/limits/region.inventory-purges.md`. It counts purges in flight per
/// region and not folders, blocks or items: one purge is one
/// `PurgeInventoryDescendents` packet (285) and its one `PurgeFolder` call.
const INVENTORY_PURGES: usize = 4;

/// The region's purge places: the hand-off from the ordered worker to a task of
/// its own (Q911 finding 6).
///
/// Two mechanisms and not one, because they answer two different questions. The
/// counter is the bound and the readout: it is exact, it is what a refusal
/// reports as the places held, and it does not depend on when a finished task is
/// reaped out of the set. The [`JoinSet`] is the lifetime: dropping it cancels
/// every purge still in flight, which is how a region's stop ends the purges as
/// it ends the worker, and nothing outside this struct holds the set. A purge
/// task holds no frame — [`perform_folder`] takes the service and the job's two
/// fields and nothing else — so cancelling one keeps nothing the stop was
/// waiting for alive.
struct PurgePool {
    /// How many of the [`INVENTORY_PURGES`] places are held.
    held: Arc<AtomicUsize>,
    /// The purges handed off and not yet reaped.
    running: JoinSet<()>,
}

impl PurgePool {
    fn new() -> Self {
        Self {
            held: Arc::new(AtomicUsize::new(0)),
            running: JoinSet::new(),
        }
    }

    /// Hand one purge to a task of its own, or refuse and report when all
    /// [`INVENTORY_PURGES`] places are held. `true` is the hand-off, and the
    /// caller gives the job's place in `region.inventory-op-jobs` back with it.
    ///
    /// The reap runs before the count, so a purge that has finished has given
    /// its place back by the time the next packet is handed over: a viewer
    /// emptying its trash one folder at a time never fills the bound on work
    /// that is already done.
    fn hand_off(&mut self, actor: Uuid, folder_id: Uuid, inventory: &InventoryClient) -> bool {
        while self.running.try_join_next().is_some() {}
        let held = self.held.fetch_add(1, Ordering::AcqRel);
        if held >= INVENTORY_PURGES {
            self.held.fetch_sub(1, Ordering::AcqRel);
            // The bound's one readout, as `MoveSlot::take`'s is for
            // `region.inventory-op-jobs`: the configured value is the four
            // places and the observed one is the fifth purge that found them all
            // held. A rule rather than a capacity would report what it measured
            // and what broke it; this is a capacity, so it reports the pair the
            // way every other hard bound in this crate does.
            ferroan_diag::refuse(
                ferroan_diag::REGION_INVENTORY_PURGES,
                ferroan_diag::Kind::Hard,
                INVENTORY_PURGES as u64,
                held as u64 + 1,
                "inventory purges",
            );
            return false;
        }
        let held = Arc::clone(&self.held);
        let inventory = inventory.clone();
        self.running.spawn(async move {
            perform_purge(actor, folder_id, &inventory).await;
            // The place goes back when the purge ends and not before, so a slow
            // service holds it and a region whose purge is stuck is the region
            // that fills the bound.
            held.fetch_sub(1, Ordering::AcqRel);
        });
        true
    }

    /// Every purge handed off finishes here. Only a closed inbox reaches this;
    /// a region's stop aborts the worker and drops the set instead, cancelling
    /// the purges with it, as [`object_cross`](crate::object_cross)'s worker does
    /// for its crossings.
    async fn drain(&mut self) {
        // `join_next` and not `join_all`, which takes the set by value: the pool
        // is the worker's own and outlives this call by one statement.
        while self.running.join_next().await.is_some() {}
    }
}

/// One admitted move: the service half, then the answer posted back. The worker
/// does not wait, as [`response_drive`] does not.
async fn move_job(job: MoveJob, frame: &TerrainFrame, inventory: &InventoryClient) {
    let actor = job.actor;
    let mut delivered = false;
    perform_move(&job, inventory, &mut |update| {
        delivered = true;
        let id = update.id;
        if let Err(error) = frame.move_item_done(actor, update) {
            tracing::error!(
                "ferroan-region: the row the service holds for {id} was not posted to {actor}: {error}; the mover is not told the move landed"
            );
        }
    })
    .await;
    // The job's place in `region.inventory-op-jobs`, reserved by the frame's
    // admission and taken here because the service half borrows the job. The
    // frame frees it when it applies the end-of-job request below, which follows
    // the rows on one channel and so cannot be applied before them: a frame
    // behind on its request channel holds capacity and the viewer's packets stop
    // being admitted, instead of completions accumulating without bound behind
    // it.
    let slot = job.slot;
    if !delivered {
        // A job that delivered no row has nothing for the frame to apply, and
        // this drop frees its place: posting an empty completion would buy a
        // second request for the same accounting.
        return;
    }
    if let Err(error) = frame.move_job_done(slot) {
        tracing::error!(
            "ferroan-region: the end of the move of {actor} was not posted to the frame: {error}"
        );
    }
}

/// The service half of one move: the `MoveItems` call, then the read-backs, in
/// the order and with the calls `Scene.MoveInventoryItem`
/// (`Scene.Inventory.cs` 1685-1700) makes them. Every row the read-backs bring
/// back goes to `send` where the pin sends it, at 1696, and not into a list
/// [`move_job`] posts afterwards — the pin tells the mover about the first row
/// while the second block is still being read. Split from [`move_job`] the way
/// [`response_drive`]'s `response_job` splits from `decline`, so a test drives
/// the calls and the rows without a frame.
async fn perform_move(job: &MoveJob, inventory: &InventoryClient, send: &mut impl FnMut(GiveCopy)) {
    // 1691: `InventoryService.MoveItems(agentId, items)`, one call for the
    // whole list, with the circuit's agent as the principal and not any id the
    // packet carries. The pin discards the answer except for the warning at
    // 1692, and the read-backs run whatever it said.
    let pairs: Vec<(Uuid, Uuid)> = job
        .items
        .iter()
        .map(|item| (item.id, item.folder))
        .collect();
    if !pairs.is_empty() {
        match inventory.move_items(job.actor, &pairs).await {
            // 1691-1692: the pin discards the answer but warns when the
            // service says no, and its read-backs run whatever it said.
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                "ferroan-region: the inventory service refused the move of {} inventory items for {}",
                pairs.len(),
                job.actor
            ),
            // The request never reached the service, or reached it and answered
            // a document the reader cannot parse: the connector's `MoveItems`
            // (487-514) catches nothing, so both the pin's HTTP error and the
            // throw `ServerUtils.ParseXmlResponse(Stream)` (537-545) raises at
            // 477 leave `Scene.MoveInventoryItem` at 1691, and the read-backs
            // at 1694 never run and nothing is sent. Ferroan's client answers
            // `Err` for the transport failure and for the decoding failure
            // alike — `inventory.rs`'s `Decode::Throwing` — so the job ends
            // here either way.
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the move of {} inventory items for {} failed: {error}; the pin's connector rethrows here and 1691 exits before any read-back, so this job ends and sends nothing",
                    pairs.len(),
                    job.actor
                );
                return;
            }
        }
    }
    // 1694-1699: one `GetItem(agentId, it.ID)` per block, in packet order, and
    // a row that came back is one `SendBulkUpdateInventory`. The connector
    // catches its own request exceptions in `GetItem` (536-561) and answers
    // null, so an outage reads as a missing item and the pin skips that block
    // and sends nothing for it; the `Err` arm below is that null.
    for item in &job.items {
        let read = match inventory.get_item(job.actor, item.id).await {
            Ok(read) => read,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the read-back of item {} for {} failed: {error}; the pin's connector answers null and sends nothing for it",
                    item.id,
                    job.actor
                );
                None
            }
        };
        // 1696-1698: `if (n is not null) remoteClient.SendBulkUpdateInventory(n)`.
        // A block the service has nothing for sends nothing, and the pin logs
        // nothing either, so neither does this.
        if let Some(row) = read {
            send(give_copy(&row));
        }
    }
}

/// `SendBulkUpdateInventory`'s element over a row read back after the move
/// (`LLClientView.cs` 2843-2859): every field the event's `ItemData` map
/// carries, from the item as the service holds it. [`GiveCopy`] is the shape
/// [`ferroan_scene::inventory_transfer::bulk_update_element`] takes; its name
/// says where that writer was first recorded, not what it may carry.
fn give_copy(item: &InvItem) -> GiveCopy {
    GiveCopy {
        id: item.id,
        owner: item.owner,
        asset_id: item.asset_id,
        name: item.name.clone(),
        description: item.description.clone(),
        asset_type: item.asset_type,
        inv_type: item.inv_type,
        folder: item.folder,
        flags: item.flags,
        creator_id: item.creator_id.clone(),
        creator_data: item.creator_data.clone(),
        base_permissions: item.base_permissions,
        current_permissions: item.current_permissions,
        next_permissions: item.next_permissions,
        everyone_permissions: item.everyone_permissions,
        group_permissions: item.group_permissions,
        group_id: item.group_id,
        group_owned: item.group_owned,
        sale_price: item.sale_price,
        // `InventoryItemBase.SaleType` is a `byte` (`InventoryItemBase.cs` 345)
        // and the client stores it as an `int`, so the event's `SaleType`
        // element narrows it the way the pin's `AddElem` overloads do.
        sale_type: item.sale_type as u8,
        creation_date: item.creation_date,
        experience_id: item.experience_id,
    }
}

/// One admitted removal: the two deletes, then the job's place given back.
/// There is no answer to post — neither scene method sends the viewer anything,
/// so the frame has no delivery to apply and no end-of-job request to buy — and
/// the worker frees the place itself when the job drops, as a move whose
/// read-backs found no row does ([`MoveJob`]'s own empty-delivery arm).
async fn remove_job(job: RemoveJob, inventory: &InventoryClient) {
    perform_remove(&job, inventory).await;
    // The slot's `Drop` is the free, and the job is the only holder.
    drop(job.slot);
}

/// One admitted gesture toggle (Q929): the module's per-item walk, then the
/// job's place given back. It is [`remove_job`] under another name and for the
/// same reason — neither packet's handler answers the viewer, so there is no
/// delivery to post and no end-of-job request to buy — and it holds the walk in
/// [`crate::gesture_save`] because that walk is `GesturesModule`'s and not this
/// worker's.
async fn gesture_job(job: GestureJob, inventory: &InventoryClient) {
    crate::gesture_save::perform_gesture(&job, inventory).await;
    // The slot's `Drop` is the free, and the job is the only holder.
    drop(job.slot);
}

/// The service half of one removal: the folder delete and then the item delete,
/// in the order `HandleRemoveInventoryObjects` raises the two events
/// (`LLClientView.cs` 10575-10590) and the pin's handler thread runs them in.
/// Split from [`remove_job`] the way [`perform_move`] is split from [`move_job`],
/// so a test drives the calls without a frame.
async fn perform_remove(job: &RemoveJob, inventory: &InventoryClient) {
    // The nil folder ids, before the delete. The pin has no check here: a nil
    // id reaches `DeleteFolders` (`XInventoryService.cs` 598-617), whose walk
    // skips an id `ParentIsTrashOrLost` refuses and the zero UUID has no row,
    // so it is refused at 608-609 and neither purged nor deleted, silently.
    // Ferroan drops them and reports once for the packet, under the rule
    // convention `parcel.divide-walk` records: none is admissible, and the
    // observed value is the count that broke it.
    let nil = job.folders.iter().filter(|id| id.is_nil()).count();
    let folders: Vec<Uuid> = job
        .folders
        .iter()
        .copied()
        .filter(|id| !id.is_nil())
        .collect();
    if nil > 0 {
        ferroan_diag::refuse(
            ferroan_diag::INVENTORY_REMOVE_NIL_FOLDER,
            ferroan_diag::Kind::Hard,
            0,
            nil as u64,
            "inventory removals",
        );
    }
    // 1874: `InventoryService.DeleteFolders(remoteClient.AgentId, folderIDs)`,
    // one call for the whole list and the circuit's agent as its principal, and
    // the answer discarded. The call is made on `folder_event` and not on
    // `folders` being non-empty, because the event this method answers is raised
    // by the packet's handler whatever the list holds: 10581-10583 build the
    // list, 10584 raises `OnRemoveInventoryFolder` with it — the empty one
    // included, no line between 10577 and 10589 testing a list — and only then
    // 10589 raises the item event. An idless `DELETEFOLDERS` therefore still goes
    // out, and the pinned service answers `false` for it rather than `true`: an
    // empty list appends no `FOLDERS` key (`ServerUtils.cs` 368), the remote
    // handler indexes that key at `XInventoryInConnector.cs` 489 and throws, the
    // dispatch catches at 175 and answers `false` at 180 through 204. That `false`
    // is the arm below's and not the `Err` one, so a packet whose folder list the
    // nil filter emptied still reaches its items — which is the whole of what
    // this bit buys, since the pin's 10589 is reached only when 10584 did not
    // throw (Q855's independent review).
    if job.folder_event {
        match inventory.delete_folders(job.actor, &folders).await {
            // 1873-1874: the pin logs the count and discards the answer, so a
            // refusal deletes whatever the walk admits and nothing is told to
            // the remover. A list the nil filter emptied lands here and nowhere
            // else: the service answers `false` for the idless request and the
            // job goes on to the items, as `CheckReturn` (131-134) answers
            // `false` for an empty map and 1874 discards it.
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                "ferroan-region: the inventory service refused the delete of {} inventory folders for {}",
                folders.len(),
                job.actor
            ),
            // The request never reached the service, or reached it and answered
            // a document the reader cannot parse: the connector's
            // `DeleteFolders` (375-404) catches nothing and `MakePostDicRequest`
            // rethrows at 847, so both leave `Scene.RemoveInventoryFolder` at
            // 1874 with the answer discarded, and at the pin the throw escapes
            // `HandleRemoveInventoryObjects` before it raises the item event at
            // 10589 — so the items behind this list are not attempted here
            // either.
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the delete of {} inventory folders for {} failed: {error}; the pin's connector rethrows here and the job ends before the items behind it",
                    folders.len(),
                    job.actor
                );
                return;
            }
        }
    }
    // 1862: `InventoryService.DeleteItems(remoteClient.AgentId, itemIDs)`, the
    // same one call and the same discarded answer, and made on `item_event` for
    // the same reason: 10589 raises the event with whatever list 10587-10588
    // built, and the recording's `remove-no-ids` case runs both pinned scene
    // methods over two empty lists and records `calls: ["deleteFolders",
    // "deleteItems"]` with `removed: []`. Nothing follows this call, so an idless
    // one costs the pin a request and deletes nothing either way; the bit is
    // carried so that the replay compares the calls the pin made and not which
    // of them looked worth making. No nil check sits on these ids:
    // `DeleteItems` (`XInventoryService.cs` 724-753) has no guard on an id
    // — its one branch is `m_AllowDelete`, which narrows what is deleted and not
    // which id — and a nil item id matches no row, in the pin's store and in
    // Ferroan's alike.
    if job.item_event {
        match inventory.delete_items(job.actor, &job.items).await {
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                "ferroan-region: the inventory service refused the delete of {} inventory items for {}",
                job.items.len(),
                job.actor
            ),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the delete of {} inventory items for {} failed: {error}; the pin's connector rethrows here and the job ends",
                    job.items.len(),
                    job.actor
                );
            }
        }
    }
}

/// One admitted task-inventory move (Q915, P5.117): the service add and the
/// reply it owes, then the completion the frame applies the prim-side removal
/// on. The gate, the lookup and the copy are all behind this job —
/// `ferroan_scene`'s `frame/scene_task_inventory_move.rs` ran them on the frame
/// thread — so what is left is `Scene.MoveTaskInventoryItem`'s 2067 and nothing
/// of its 2069, which writes the store.
async fn move_task_item_job(
    job: MoveTaskItemJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
) {
    // `Scene.MoveTaskInventoryItem` 2062-2066: the copy the frame built out of
    // `CreateAgentInventoryItemFromTask` (1950-2023), in the folder the packet
    // named and owned by the mover. `moved_item` is Q683's row builder over the
    // same C# method, so both callers fill one shape: a fresh id, the task
    // item's asset, description, name, type, inv type, flags, experience and
    // creator pair, the mover as owner, and the nil group pair and zero sale
    // fields the C# initializer (1970-1983) names no field for.
    let mut item = moved_item(&job.item, job.folder, job.actor);
    // 2067 → `AddInventoryItem(remoteClient, agentItem)` 711-715, whose first
    // statement is the 614-672 add with its type-folder (628-635) and root
    // (639-643) fallbacks. 713 spends no answer at all — the `bool` is dropped
    // and 714's reply goes whatever it said — so a refusal still owes the mover
    // the reply below. The answer the pin drops is Ferroan's `AddOutcome`, and
    // its `Moved` arm carries the folder 661's three messages read: the arm
    // below spends it ahead of the reply, the order 661-inside-the-add gives
    // (Q941 FIX 2). An `Err` is not a refusal: `AddItem` (413-446), the two
    // folder lookups (190-199, 180-188) and `MakePostDicRequest` (847) each
    // catch nothing and 713's method has no `try`, so the throw ends the handler
    // here — no reply and no 2069 removal — as Q912 FIX 2 established for the
    // create-new road. The job's place in `region.inventory-op-jobs` is given back
    // through the threw completion posted below, which the frame frees before it
    // drains, and not by the job's own drop: the viewer's deferred drags have to be
    // released on this road too, against the row the throw left in the part, and
    // the place freed before the drain so the first re-run that admits takes a
    // freed place rather than reporting a full bound.
    let outcome = match add_inventory_item(inventory, &mut item).await {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::error!(
                "ferroan-region: the add of task item {} moved for {} failed: {error}; the pin rethrows at 847 and 713 catches nothing, so this job ends and the mover is told nothing",
                item.id,
                job.actor
            );
            if let Err(error) = frame.move_task_item_threw(job.actor, job.slot, job.generation) {
                tracing::error!(
                    "ferroan-region: the threw-move notice of task item {} out of prim {} for {} was not posted to the frame: {error}; the viewer's deferred drags are not released and the row stays in the part",
                    item.id,
                    job.local_id,
                    job.actor
                );
            }
            return;
        }
    };
    // 714's reply, built once and shared with the notice below: 682's element
    // and 714's packet are the pin's one `InventoryItemBase` over the row as
    // the add finally placed it.
    let reply = create_update_item(&item);
    // 661 first on the `Moved` answer, ahead of the reply: `ChangePlacement` is
    // inside the 2067 add — the pin's 713 drops the `bool` but not what 661
    // sends — so the trio goes out before 714, both posts riding the frame's
    // one channel in that order. `placement_notice` resolved 676–679's seat
    // before 680's read (Q941 FIX 3); a closed 677 gate answers no notice and
    // posts nothing, as the pin's `return` at 677 does, and the reply below
    // rides regardless, as 714 does.
    if let crate::take_drive::AddOutcome::Moved { folder } = &outcome
        && let Some(notice) =
            crate::take_drive::placement_notice(frame, inventory, &reply, folder).await
        && let Err(error) = frame.inventory_placement(notice)
    {
        tracing::error!(
            "ferroan-region: the placement of task item {} moved for {} was not posted: {error}; the mover is not told which folder it went to",
            item.id,
            job.actor
        );
    }
    // 714: `remoteClient.SendInventoryItemCreateUpdate(item, 0)`, unconditional
    // and over the row as the add finally placed it — the folder a fallback
    // chose when the packet's was refused, as 635 and 642 write into `item.Folder`
    // — so the reply names the folder the item really is in. The frame resolves
    // the recipient off the row: the mover is its owner, 2062 having handed
    // `CreateAgentInventoryItemFromTask` the mover as `destAgent`, so the mover
    // hears it, as the pin's 714 does through `remoteClient`.
    if let Err(error) = frame.inventory_create_update(job.actor, reply) {
        tracing::error!(
            "ferroan-region: the create-update reply for task item {} moved for {} was not posted: {error}; the mover is not told where the item landed",
            item.id,
            job.actor
        );
    }
    // 2069, posted after the reply on the same channel so the frame applies the
    // two in the pin's order and not the other way about. The row leaves the
    // part when 2034-2036 says it does over the row as the completion finds it:
    // the pin re-reads the row, the bypass flag and the copy mask at
    // 2030/2034/2036 after the add, so a write landing between the admission
    // and the completion changes the answer and nothing here decides it. The
    // completion is also the job's place in `region.inventory-op-jobs` given
    // back, as [`move_job`] gives its own back through `move_job_done`.
    if let Err(error) = frame.move_task_item_done(
        job.actor,
        job.local_id,
        job.item_id,
        job.slot,
        job.generation,
    ) {
        tracing::error!(
            "ferroan-region: the completion of the move of task item {} out of prim {} for {} was not posted to the frame: {error}; the item stays in the part",
            job.item_id,
            job.local_id,
            job.actor
        );
    }
}

/// The asset types and the inventory type the create half's two tests name, as
/// the pin reads them: the `switch (assetType)` at 224-287 and the landmark
/// test at 205. The two enums live in the NuGet package the pin's
/// `Directory.Build.props` 31 names and not in its `Source` tree, and the
/// values are the ones `crates/ferroan-scene/src/oar/save_assets.rs` 98-180
/// records from it. Ferroan's convention is one set of local constants per
/// module (`buy_drive.rs` 73-81, `take_drive.rs` 68,
/// `crates/ferroan-scene/src/remote_load.rs` 102-105,
/// `crates/ferroan-scene/src/stored_scene.rs` 162-166), and the width is the
/// `i32` those four use: the switch's subject is widened from the packet's
/// signed byte, which is exact, so the cases read as the enums' own numbers.
const ASSET_TYPE_NOTECARD: i32 = 7;
const ASSET_TYPE_LSL_TEXT: i32 = 10;
const ASSET_TYPE_CLOTHING: i32 = 5;
const ASSET_TYPE_BODYPART: i32 = 13;
const ASSET_TYPE_SETTINGS: i32 = 56;
const ASSET_TYPE_MATERIAL: i32 = 57;

/// `InventoryType.Landmark` (205), the one inventory type the module tests
/// before the switch.
const INV_TYPE_LANDMARK: i32 = 3;

/// `CustomInventoryType.AnimationSet` (`CustomTypes.cs` 30-39, `0x60`), the one
/// The three default assets the switch hands an item instead of a fresh one,
/// from the pin's `Constants.cs` 73, 78 and 82. A new notecard, script or
/// material names the grid's own empty document and none of the three is ever
/// stored here, so every viewer's new notecard carries one asset id.
const DEFAULT_SCRIPT_ID: Uuid = uuid::uuid!("2074003b-8d5f-40e5-8b20-581c1c50aedb");
const EMPTY_NOTECARD_ID: Uuid = uuid::uuid!("4b6a777d-7bcd-4fc4-b06f-929b21e32925");
const DEFAULT_MATERIAL_ID: Uuid = uuid::uuid!("968cbad0-4dad-d64e-71b5-72bf13ad051a");

/// What one create's service half ended in: the three outcomes the pin's
/// module and private body have and nothing else. [`CreateEnd::Made`] is
/// 1775-1778, the item the 267 goes out over; [`CreateEnd::Refused`] is
/// 1779-1785, the alert and the warning; [`CreateEnd::Nothing`] is every road
/// that sent nothing — the Settings branch's null environment module
/// (230-231) and its zero default asset (233-238), the module's own
/// presence-false else (296-301), which [`create_job`] answers before the
/// service half is reached, and an add whose connector threw (Q911 finding 3:
/// 1775 has no `catch`, so the throw leaves the method and the creator is told
/// nothing).
enum CreateEnd {
    Made(InvItem),
    Refused(InvItem),
    Nothing,
}

/// One admitted create (305, Q911): the pin's
/// `InventoryAccessModule.CreateNewInventoryItem` (162-302) in its own order,
/// then the answer a made item earns.
///
/// The order is the pin's and two places in it matter: 170-171's
/// permissions gate and 173-183's folder gate both run before anything is
/// asked of the frame, so a create the pin would refuse costs Ferroan no
/// request, no read and no frame call.
async fn create_job(
    job: CreateJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    gates: &EditGates,
    assets: Option<&AssetClient>,
) {
    let actor = job.actor;
    // The circuit the frame stamped at admission, cloned once per post the job
    // makes, as [`update_job`]'s and [`copy_job`]'s do (Q912 FIX 6). 1777's
    // create-update and 1781's alert are both calls on the client the packet
    // arrived on, so a creator that reconnected while the add was outstanding is
    // not answered on its new circuit and the old one is not answered either
    // (Q911).
    let circuit = job.circuit.clone();
    // 167-168: the request line, over the item's name, the folder the packet
    // asked for and the transaction id.
    tracing::debug!(
        "[INVENTORY ACCESS MODULE]: Received request to create inventory item {name} in folder {folder}, transactionID {transaction}",
        name = job.item.name,
        folder = job.item.folder_id,
        transaction = job.item.transaction_id,
    );
    // 170-171: `if (!m_Scene.Permissions.CanCreateUserInventory(invType,
    // remoteClient.AgentId)) return;` — the configured create gate, and ahead
    // of 173's `GetFolder`, which is the first service call this create makes.
    // Q911 finding 2.
    if !create_gate_admits(frame, gates, actor, job.item.inv_type).await {
        drop(job.slot);
        return;
    }
    // 185-197: the agent-transaction branch is not ported. Ferroan has no
    // counterpart for `IAgentAssetTransactions` and no `AssetUploadRequest`, and
    // Q931 owns creation from a nonzero upload transaction. The pin's own test
    // at 190 passes wherever the module is loaded - it registers the interface at
    // `AssetTransactionModule.cs` 67 and `Scene.cs` 1706 retrieves it - and 192's
    // call ends the create on a true; the shipped startup path leaves it unloaded
    // (`LoadRegionsPlugin.cs` 110-111 commented out), so the null this create
    // falls past is the pin's by configuration and not by nature.
    if !folder_admits(inventory, actor, job.item.folder_id, job.item.inv_type).await {
        drop(job.slot);
        return;
    }
    let Some(facts) = create_facts(frame, &job).await else {
        drop(job.slot);
        return;
    };
    // 199's false and 296-301's else: the error line and no item.
    if !facts.present {
        tracing::error!(
            "[INVENTORY ACCESS MODULE]: ScenePresence for agent uuid {actor} unexpectedly not found in CreateNewInventoryItem"
        );
        drop(job.slot);
        return;
    }
    match perform_create(&job, facts, inventory, assets).await {
        CreateEnd::Made(item) => {
            // 1777: `remoteClient.SendInventoryItemCreateUpdate(item,
            // callbackID)`, the packet's own id carried through unmasked
            // (`LLClientView.cs` 2896). The folder is the one the item ended
            // in, which is not always the one the packet asked for: the add's
            // fallback (628-650) may have moved it.
            let callback_id = job.item.callback_id;
            let id = item.id;
            // One post per thing the pin sends, each holding the job's place
            // cloned in from the job, as [`update_job`]'s posts do (Q912 FIX
            // 5), and each seated by the frame on the circuit the packet
            // arrived on rather than on whichever session holds `actor` when
            // the add lands (Q912 FIX 6, Q911).
            if let Err(error) = frame.op_answer(OpAnswer::sent(
                actor,
                circuit.as_ref(),
                OpDelivery::CreateUpdate {
                    callback_id,
                    item: create_update_item(&item),
                },
                job.slot.clone(),
            )) {
                tracing::error!(
                    "ferroan-region: the 267 for the created item {id} was not posted to {actor}: {error}; the creator is not told the create landed"
                );
            }
            if let Err(error) = frame.op_answer(OpAnswer::ended(actor, circuit.as_ref(), job.slot))
            {
                tracing::error!(
                    "ferroan-region: the end of the create of {actor} was not posted to the frame: {error}"
                );
            }
        }
        CreateEnd::Refused(item) => {
            // 1781: `m_dialogModule.SendAlertToUser(remoteClient, "Failed to
            // create item")`, which is `SendAgentAlertMessage(message, false)`
            // (`DialogModule.cs` 84-87) and so the frame's
            // [`OpDelivery::FailedToCreate`], built from the constant the frame
            // holds and not from text this worker names. A creator with no
            // circuit open at admission receives nothing, as the pin's
            // `OutPacket` with no circuit reaches nobody.
            if let Err(error) = frame.op_answer(OpAnswer::sent(
                actor,
                circuit.as_ref(),
                OpDelivery::FailedToCreate,
                job.slot.clone(),
            )) {
                tracing::error!(
                    "ferroan-region: the create refusal alert was not posted to {actor}: {error}"
                );
            }
            // 1782-1784: the warning, which names `remoteClient.Name` — a
            // field no Ferroan worker read carries, so this line names the
            // agent and the item instead.
            tracing::warn!(
                "ferroan-region: Failed to add item for {actor} in CreateNewInventoryItem! (item {}; the pin names the creator's name here)",
                item.id
            );
            if let Err(error) = frame.op_answer(OpAnswer::ended(actor, circuit.as_ref(), job.slot))
            {
                tracing::error!(
                    "ferroan-region: the end of the create of {actor} was not posted to the frame: {error}"
                );
            }
        }
        // No item was made and the pin sent nothing, so nothing is posted and
        // the worker frees the place itself, as a removal's does.
        CreateEnd::Nothing => drop(job.slot),
    }
}

/// 170-171's gate over the create: `CanCreateUserInventory` answered before
/// the first service call, and its false is 171's bare `return`. Q911 finding
/// 2.
///
/// [`PermissionsModule.CanCreateUserInventory`] (2478-2488) refuses one thing
/// and nothing else: an LSL item (2483's first clause) under
/// `m_allowedScriptCreators == UserSet.Administrators` (2483's second) from an
/// agent who is not an administrator (2484). Every other type reaches 2487 and
/// is admitted whatever the configuration, and so is an LSL item in a region
/// set to `UserSet.All`.
///
/// The pin's clauses short-circuit in that order and so does this: 2481's
/// bypass, 2483's type test and 2483's state test are three field reads of this
/// struct, and only a create that survives all three pays for the frame read
/// 2484's `IsAdministrator` needs. [`EditGates::create_gate_may_refuse`] asks
/// those three, which is what keeps the default configuration — bypass on, and
/// nothing refused — from putting a request on the frame's channel for every
/// item every viewer creates.
///
/// The refusal is 171's and it is silent: no alert, no log line and no item, and
/// the job's place in the bound freed with it. 1781's alert belongs to an add
/// that answered and refused, which a create the gate stopped never reaches,
/// and a creator that is told nothing is what the pin gives.
///
/// The rule itself is Q912's and shared with 1812's link refusal, so what the
/// two call sites differ in is only what follows a false: 1813's is a `return`
/// out of a method that has read nothing, and 171's is the same.
async fn create_gate_admits(
    frame: &TerrainFrame,
    gates: &EditGates,
    actor: Uuid,
    inv_type: i8,
) -> bool {
    if !gates.create_gate_may_refuse(inv_type) {
        return true;
    }
    let level = agent_level(frame, actor).await;
    gates.can_create_user_inventory(inv_type, actor, level)
}

/// 2484's second half, read the way the pin reads it: the **present** agent's
/// account level off the `GodController` the frame carries on their viewer
/// link, and `None` when no viewer carries that agent or the read is refused.
/// `PermissionsModule.IsAdministrator` (617-631) reaches `IsGridAdministrator`
/// last, and that reads the presence first at `PermissionsModule.cs`
/// 650-652 — `ScenePresence sp = m_scene.GetScenePresence(user); if (sp is not
/// null) return (sp.GodController.UserLevel >= 200);` — and only falls through
/// to the account service at 654-656 when there is none. Ferroan's
/// [`crate::staff::StaffGate::cached_level`] is that fallback and no more: its
/// one-hour entry expires and `note_account` refuses to write once the cache is
/// full (`staff.rs` 351-356), so a level read from it alone refuses a grid god
/// the pin admits — Q912 FIX 7.
///
/// A refused or failed read answers `None`, which is the pin's `sp is not
/// null` failing and sends the gate to its 654-656 fallback rather than to a
/// false, so a read that fails cannot itself refuse an edit. Both create
/// (170-171) and link (1812-1813) ask it, which is why it is one function and
/// not two copies of it.
async fn agent_level(frame: &TerrainFrame, actor: Uuid) -> Option<i32> {
    match frame.viewer_level(actor) {
        Ok(pending) => match pending.wait().await {
            Ok(level) => level,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the level read for {actor} failed: {error}; the gate falls back to the account service as 654-656 does"
                );
                None
            }
        },
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the level read for {actor} was refused: {error}; the gate falls back to the account service as 654-656 does"
            );
            None
        }
    }
}

/// 173-183: the folder gate, and the whole of what the pin does with the
/// folder it resolves. `GetFolder` (173) answers null for a missing folder and
/// the connector catches everything to answer it (630-648), so an outage reads
/// as a missing folder here and the type folder is tried next; `GetFolderForType`
/// (177) catches nothing, so its `Err` is the pin's throw at 177 and ends the
/// create as surely as the null does, with a different line.
///
/// The resolved folder never reaches the item: every branch passes the
/// method's own `folderID` parameter on (217, 240, 253, 263, 273, 290), which
/// is the packet's, so a create whose folder id named no folder but whose type
/// folder was found still stores the item under the id the packet carried and
/// leaves the placement to [`add_inventory_item`]'s fallback.
async fn folder_admits(
    inventory: &InventoryClient,
    actor: Uuid,
    folder_id: Uuid,
    inv_type: i8,
) -> bool {
    let folder = match read_folder(inventory, actor, folder_id).await {
        Some(folder) => Some(folder),
        None if folder_type_defined(inv_type) => {
            // 175-180: `folder is null && Enum.IsDefined(typeof(FolderType), invType)`.
            match inventory.folder_for_type(actor, i32::from(inv_type)).await {
                Ok(found) => {
                    if found.is_some() {
                        // 179
                        tracing::debug!(
                            "[INVENTORY ACCESS MODULE]: Requested folder not found but found folder for type {inv_type}"
                        );
                    }
                    found
                }
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the folder-for-type read of type {inv_type} for {actor} failed: {error}; the pin's connector rethrows here and the create ends"
                    );
                    return false;
                }
            }
        }
        // 175's test fails, so the null stands and 182-183 refuse.
        None => None,
    };
    // 182-183: `folder is null || folder.Owner.NotEqual(remoteClient.AgentId)`.
    // A folder another agent holds is refused with no word, as the pin's is.
    folder.is_some_and(|folder| folder.owner == actor)
}

/// `GetFolder`, which 173, 666 and 683 all read with and whose connector
/// catches everything to answer null (630-648): a refusal, a missing folder
/// and a transport failure read alike here, and the pin's error line at 644 is
/// Ferroan's warning.
///
/// Two readers share it: [`folder_admits`]' gate at 173 and
/// [`crate::inventory_category_caps::create_category`]'s double check at 1257,
/// which is the same call over the same connector method.
pub(crate) async fn read_folder(
    inventory: &InventoryClient,
    actor: Uuid,
    folder_id: Uuid,
) -> Option<InvFolder> {
    match inventory.folder(actor, folder_id).await {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the folder read for {folder_id} of {actor} failed: {error}; the pin's connector answers null"
            );
            None
        }
    }
}

/// The frame's answer to the pin's three live scene reads, or `None` when the
/// read was refused or never applied — a stopped frame, which is the pin's
/// `TryGetScenePresence` false (199) with a different cause and a different
/// line. The job's place in the bound goes with the create: nothing was made
/// and no answer comes.
async fn create_facts(frame: &TerrainFrame, job: &CreateJob) -> Option<InventoryCreateFacts> {
    match frame.inventory_create_facts(job.actor, job.item.sub_type) {
        Ok(pending) => match pending.wait().await {
            Ok(facts) => Some(facts),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the create facts for {} were not applied: {error}; no item is made",
                    job.actor
                );
                None
            }
        },
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the create facts for {} were not sent: {error}; no item is made",
                job.actor
            );
            None
        }
    }
}

/// The service half of one create: the landmark branch (205-223) or the
/// asset-type switch (224-287), then the private body's add (1775). Split from
/// [`create_job`] the way [`perform_move`] is split from `move_job`, so a test
/// drives the calls and the item without a frame.
async fn perform_create(
    job: &CreateJob,
    facts: InventoryCreateFacts,
    inventory: &InventoryClient,
    assets: Option<&AssetClient>,
) -> CreateEnd {
    let packet = &job.item;
    // 201-203: the three words every branch starts at zero.
    let mut everyonemask = 0u32;
    let mut groupmask = 0u32;
    let mut flags = 0u32;
    // 291: the tail call's `UUID.Zero`, the asset id of an item no branch gave
    // an asset.
    let mut asset_id = Uuid::nil();
    let asset_type = i32::from(packet.asset_type);
    let inv_type = i32::from(packet.inv_type);

    if inv_type == INV_TYPE_LANDMARK {
        // 205's second half, `presence is not null`, was answered above: the
        // caller returns when the facts say the creator holds no presence.
        // 207-208: the text and its bytes. `GenerateLandmark`'s two `out`
        // parameters are both `string.Empty` (306-307), so 209-210 change
        // nothing, and the text is pure ASCII, which is what makes
        // `osUTF8.GetASCIIBytes` a copy of it.
        let text = generate_landmark_text(facts.region_id, facts.position, facts.region_handle);
        // 211-212: the two masks, set by this branch alone.
        groupmask = PERM_ALL_AND_EXPORT;
        everyonemask = PERM_ALL_AND_EXPORT_NO_MOD;
        // 214-215: `m_Scene.CreateAsset` (`Scene.Inventory.cs` 1650-1657, not
        // the module's private one at 1411-1420, which takes a creator string)
        // and the store whose **return value** 215 discards — but not whose
        // effect it discards, which is the whole of Q911 finding 1. 218 reads
        // `asset.FullID`, and `Store` writes it whenever the service answered an
        // id that parses as a UUID and is not zero: `AssetServicesConnector.cs`
        // 372 assigns `asset.ID`, `AssetBase.ID` forwards to `AssetMetadata.ID`
        // (211-215), and that setter takes a parseable value into **both**
        // `m_id` and `m_fullid` (321-330), which `FullID`'s getter returns
        // (303-307). The two properties are not independent, so an item naming
        // the id `CreateAsset` drew points at an asset the service never took
        // whenever the service answered one of its own.
        let asset = Asset {
            id: Uuid::new_v4(),
            name: packet.name.clone(),
            description: packet.description.clone(),
            type_code: packet.asset_type,
            local: false,
            temporary: false,
            creator_id: job.actor.to_string(),
            flags: 0,
            data: text.into_bytes(),
            upload_attempts: 0,
        };
        // 347-348: a null server URI answers null without a request, and the id
        // is unchanged, so the store is the one call this branch makes and the
        // `None` half of the old match had no body.
        let mut stored = asset.id;
        if let Some(assets) = assets {
            match assets.store(&asset).await {
                // 368-374: the service answered an id of its own, and 218 reads
                // that one and not the drawn one.
                Ok(Some(id)) => stored = id,
                // 362-365's `string.Empty`, which is what the store answers when
                // the service had nothing to say. Two roads reach it and 362 reads
                // them the same way: 357-360's `catch` sets `newID` to null, and
                // so does the deserializer's own null result for a `<string>`
                // element marked `xsi:nil="true"` — `WebUtil.cs` 1674 and 1712
                // answer null without throwing — which is why the nil probe of
                // `codex-review-auto-20261230-2211.md` lands here and not at
                // `Ok(Some)`. 362's `string.IsNullOrEmpty` returns at 364 and
                // never reaches 372, so the pin is silent here and so is this
                // line's subject: the item names the id it was drawn with.
                Ok(None) => tracing::warn!(
                    "ferroan-region: the landmark asset {} of {} was refused by the service; the item still names it, as 215's discarded answer leaves it",
                    asset.id,
                    job.actor
                ),
                // 353-360's `catch`, which answers `null` and which 362 reads
                // the way it reads an empty reply.
                Err(error) => tracing::warn!(
                    "ferroan-region: the landmark asset {} of {} was not stored: {error}; the item still names it, as the pin's discarded answer leaves it",
                    asset.id,
                    job.actor
                ),
            }
        }
        asset_id = stored;
        // 216-222: the create over the stored asset, and the return.
        return finish_create(
            inventory,
            created_item(job, flags, asset_id, everyonemask, groupmask),
        )
        .await;
    }

    // 224-287: the switch. The four cases that return call the private body
    // themselves; the two the switch only narrows fall through to 289.
    match asset_type {
        ASSET_TYPE_SETTINGS => {
            // 228: the viewer's subtype is the item's flags.
            flags = u32::from(packet.sub_type);
            // 229-231: `RequestModuleInterface<IEnvironmentModule>()` answering
            // null stops the branch with no word.
            if !facts.environment {
                return CreateEnd::Nothing;
            }
            // 232-238: the module's default asset, and the zero one's error.
            if facts.settings_asset.is_nil() {
                tracing::error!(
                    "[INVENTORY ACCESS MODULE CreateNewInventoryItem]: failed to create default environment setting asset {name} for agent {actor}",
                    name = packet.name,
                    actor = job.actor,
                );
                return CreateEnd::Nothing;
            }
            asset_id = facts.settings_asset;
        }
        ASSET_TYPE_LSL_TEXT => {
            // 250-251: the subtype is the flags, and
            // `GetDefaultScriptAsset` (`Scene.Inventory.cs` 211-231) reads
            // them, asks whether a loaded engine takes the viewer's target
            // (`AnyEngineAcceptsCompileTarget` 233-241, over
            // `IScriptEngineSelection.AcceptsCompileTarget` 41, whose default
            // `false` no engine in the pin overrides) and clears the word with
            // `WithTarget` (`ScriptCompileTarget.cs` 156-165) whatever it
            // answers. No engine takes one, so the asked target is always
            // `Unspecified`, the flags come back zero — a subtype is one byte
            // and the mask it is cleared with is that byte — and the answer is
            // `Constants.DefaultScriptID` (220). Ferroan's engine is the
            // pinned SLua one and takes no compile target, so this branch is
            // that one road and the viewer's subtype reaches nothing.
            asset_id = DEFAULT_SCRIPT_ID;
        }
        ASSET_TYPE_NOTECARD => asset_id = EMPTY_NOTECARD_ID,
        ASSET_TYPE_MATERIAL => asset_id = DEFAULT_MATERIAL_ID,
        ASSET_TYPE_CLOTHING | ASSET_TYPE_BODYPART => {
            // 281-284: the two wearable types take the subtype into the flags
            // and fall through to 289.
            flags = u32::from(packet.sub_type);
        }
        // 285-286: the default arm changes nothing.
        _ => {}
    }
    // 289-294: the tail call, over `UUID.Zero` unless a branch named an asset.
    finish_create(
        inventory,
        created_item(job, flags, asset_id, everyonemask, groupmask),
    )
    .await
}

/// `Scene.CreateNewInventoryItem`'s item literal (`Scene.Inventory.cs`
/// 1751-1771) over the four words the branch decided, with the fields the
/// literal does not name left at their C# defaults: `GroupID` and
/// `ExperienceID` the zero UUID (the initialisers `crates/ferroan-region/src/
/// inventory.rs` 98-107 records), `GroupOwned` false and the sale pair zero.
///
/// The folder is the packet's and not the one [`folder_admits`] resolved: the
/// private body takes the caller's `folderID` parameter (1746, written at
/// 1763) and every branch passes the module's own parameter on (217, 240, 253,
/// 263, 273, 290).
fn created_item(
    job: &CreateJob,
    flags: u32,
    asset_id: Uuid,
    everyonemask: u32,
    groupmask: u32,
) -> InvItem {
    let packet = &job.item;
    InvItem {
        // 1753: `remoteClient.AgentId`.
        owner: job.actor,
        // 1754: `remoteClient.AgentId.ToString()`, in all six calls.
        creator_id: job.actor.to_string(),
        // 1755: `string.Empty`, in all six.
        creator_data: String::new(),
        // 1756: `UUID.Random()`.
        id: Uuid::new_v4(),
        // 1757: the asset the branch named, or `UUID.Zero` (291).
        asset_id,
        // 1758-1759: the packet's two strings, unchanged by every branch.
        name: packet.name.clone(),
        description: packet.description.clone(),
        // 1760: the branch's flags.
        flags,
        // 1761-1762: the packet's two types, which every branch passes on
        // unchanged — the switch's own cases name the constants they matched
        // (241, 254, 264, 274) and the landmark passes `asset.Type`, the same
        // byte `CreateAsset` was given (1651).
        asset_type: i32::from(packet.asset_type),
        inv_type: i32::from(packet.inv_type),
        // 1763: the packet's folder, as above.
        folder: packet.folder_id,
        // 1764 and 1768: `currentMask` and `baseMask`, both
        // `PermissionMask.AllAndExport` in all six calls (219, 242, 255, 265,
        // 275, 292).
        current_permissions: PERM_ALL_AND_EXPORT,
        // 1765: `nextOwnerMask`, the packet's own.
        next_permissions: packet.next_owner_mask,
        // 1766-1767: the branch's two masks, zero everywhere but the
        // landmark's.
        everyone_permissions: everyonemask,
        group_permissions: groupmask,
        base_permissions: PERM_ALL_AND_EXPORT,
        // 1769: `Util.UnixTimeSinceEpoch()` (10426), captured at the decode.
        creation_date: packet.creation_date,
        // 1770: `experienceID`, `UUID.Zero` from the overload at 1733-1742.
        experience_id: Uuid::nil(),
        // The four the literal does not name.
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 0,
        sale_type: 0,
    }
}

/// 1773-1785: the animation-set narrowing, the add, and the two answers.
/// `AddInventoryItem` here is the one-argument overload (604-607), so the
/// pin's `trigger` is true and it raises `OnNewInventoryItemUploadComplete`
/// (620 and 656) — an event whose only subscriber in the pin is the
/// Hypergrid module's `PostInventoryAsset` (`HGInventoryAccessModule.cs` 134),
/// which Ferroan registers no module behind, so the raise has no observable
/// here and [`add_inventory_item`] does not make it.
async fn finish_create(inventory: &InventoryClient, mut item: InvItem) -> CreateEnd {
    // 1773-1774: `AnimationSet.enforceItemPermitions(item, true)`
    // (`AnimationSet.cs` 59-85), whose creator arm takes `bp` from
    // `createBasePermitions` (39) and `np` from `createNextPermitions` (40).
    if item.inv_type == INV_TYPE_ANIMATION_SET {
        item.base_permissions &= PERM_ALL;
        item.current_permissions &= PERM_ALL;
        item.next_permissions &= PERM_COPY | PERM_MODIFY;
        item.group_permissions = 0;
        item.everyone_permissions = 0;
    }
    // 1775: the add, whose folder may move — `AddInventoryItem`'s fallback
    // (628-650) places the item under the type folder or the root when the
    // service refused the packet's — and 1777's packet carries the folder the
    // item ended in.
    //
    // Q911 finding 3, and Q912 FIX 2 before it: the three roads stay three.
    // `added()` is the item made — `Added`, and the `Moved` 661 earns, both
    // being answers 664 returns true for — `Refused` the service's own refusal at
    // 1779 and the only road to the alert, and `Err` a throw out of the
    // connector's `MakePostDicRequest` (847), which 1775 has no `catch` for and
    // `LLClientView.HandleCreateInventoryItem` (10411-10427) does not either —
    // so it escapes the packet handler and the creator is told nothing at all.
    // Folding the `Err` into the `false` sent an alert for an outage and, while
    // [`add_inventory_item`] still treated it as a refusal, placed the item
    // under the type folder or the root: a 503 on the first add became a
    // second add and a create that landed somewhere the packet never asked
    // for.
    match add_inventory_item(inventory, &mut item).await {
        Ok(outcome) if outcome.added() => CreateEnd::Made(item),
        Ok(_) => CreateEnd::Refused(item),
        Err(error) => {
            tracing::error!(
                "ferroan-region: the add of item {} for {} failed: {error}; the pin rethrows at 847 and neither 1775 nor the packet handler at 10417 catches, so this create ends with no reply and the fallback folders behind it are not asked for",
                item.id,
                item.owner
            );
            CreateEnd::Nothing
        }
    }
}

/// One admitted folder-family packet the ordered worker runs itself (273, 274 or
/// 275, Q911): the scene method behind it, then the job's place given back. None
/// of the three answers the viewer, so there is no delivery for the frame to
/// apply and the worker frees the place itself, as [`remove_job`] does. The
/// fourth, 285's purge, never reaches here: [`run`] hands it to a task of its own
/// under `region.inventory-purges` and frees its place at the hand-off (Q911
/// finding 6), because 709-712 raises it on the thread pool and returns.
async fn folder_job(job: FolderJob, inventory: &InventoryClient) {
    perform_folder(&job, inventory).await;
    // The slot's `Drop` is the free, and the job is the only holder.
    drop(job.slot);
}

/// The service half of one folder op: the five scene methods
/// (`Scene.PacketHandlers.cs` 639-649, 660-679, 681-696 and 703-718 over
/// `PurgeFolderAsync` 720-735) in the order the packet raises them. Split from
/// [`folder_job`] the way [`perform_move`] is split from `move_job`, so a test
/// drives the calls without a frame.
async fn perform_folder(job: &FolderJob, inventory: &InventoryClient) {
    let actor = job.actor;
    match &job.op {
        // 642-648: one `AddFolder` over the row the handler built and the
        // warning its refusal earns. The row is
        // `InventoryFolderBase(folderID, folderName, agentId, (short)folderType,
        // parentID, 1)` (`InventoryFolderBase.cs` 93-98): the packet's id,
        // name and parent, the type as the wire's byte widened, the circuit's
        // agent as its owner, and version 1 the pin's own literal and not a
        // field of the packet.
        FolderOp::Create(block) => {
            let folder = InvFolder {
                id: block.folder_id,
                parent_id: block.parent_id,
                name: block.name.clone(),
                type_code: i32::from(block.type_code),
                version: 1,
                owner: actor,
            };
            match inventory.add_folder(&folder).await {
                Ok(true) => {}
                // 645-647: the warning, which names the user's name and id.
                Ok(false) => tracing::warn!(
                    "[AGENT INVENTORY]: Failed to create folder for user {actor} (folder {}; the pin names the user's name here)",
                    block.folder_id
                ),
                // `AddFolder` (344-358) catches nothing, so this is the throw
                // that leaves 643. One block raises once, so nothing follows it.
                Err(error) => tracing::warn!(
                    "ferroan-region: the create of folder {} for {actor} failed: {error}; the pin's connector rethrows here and the job ends",
                    block.folder_id
                ),
            }
        }
        // 666-678, once per block the packet raised (10389-10395): `GetFolder`,
        // then the three fields the packet names. A folder that is not found is
        // passed over with no word (667), and the write's refusal is an
        // **error** (674-676), the one log line in the four that is not a
        // warning.
        FolderOp::Update(blocks) => {
            for block in blocks {
                let Some(found) = read_folder(inventory, actor, block.folder_id).await else {
                    continue;
                };
                let mut folder = found;
                folder.name = block.name.clone();
                folder.type_code = i32::from(block.type_code);
                folder.parent_id = block.parent_id;
                match inventory.update_folder(&folder).await {
                    Ok(true) => {}
                    Ok(false) => tracing::error!(
                        "[AGENT INVENTORY]: Failed to update folder for user {actor} (folder {}; the pin names the user's name here)",
                        block.folder_id
                    ),
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the update of folder {} for {actor} failed: {error}; the pin's connector rethrows here and the blocks behind it are not attempted",
                            block.folder_id
                        );
                        return;
                    }
                }
            }
        }
        // 683-695, once per block (10404-10408): `GetFolder`, the parent
        // written, and the move. A folder that is not found warns and is passed
        // over (694); a refusal warns (688) and a success logs (690). The row
        // sent carries the owner the service read back, because 686 writes the
        // parent and nothing else.
        FolderOp::Move(blocks) => {
            for block in blocks {
                let Some(mut folder) = read_folder(inventory, actor, block.folder_id).await else {
                    tracing::warn!(
                        "[AGENT INVENTORY]: request to move folder {} but folder not found",
                        block.folder_id
                    );
                    continue;
                };
                folder.parent_id = block.parent_id;
                match inventory.move_folder(&folder).await {
                    Ok(true) => tracing::debug!(
                        "[AGENT INVENTORY]: folder {} moved to parent {}",
                        block.folder_id,
                        block.parent_id
                    ),
                    Ok(false) => tracing::warn!(
                        "[AGENT INVENTORY]: could not move folder {}",
                        block.folder_id
                    ),
                    Err(error) => {
                        tracing::warn!(
                            "ferroan-region: the move of folder {} for {actor} failed: {error}; the pin's connector rethrows here and the blocks behind it are not attempted",
                            block.folder_id
                        );
                        return;
                    }
                }
            }
        }
        // 709-712 hands this one to the thread pool behind a `FireAndForget` and
        // returns, so it is not run here when the worker reached it through
        // [`PurgePool`]: [`run`] hands a purge to a task of its own under
        // `region.inventory-purges` (Q911 finding 6) and this arm is the
        // hand-off's own body. The inner `try` (724-734) is what an `Err` there
        // is — 733's line and not an escape, so unlike the two walks above
        // nothing stops.
        FolderOp::Purge(folder_id) => perform_purge(actor, *folder_id, inventory).await,
    }
}

/// The service half of one purge: 722-734's row over `PurgeFolderAsync`
/// (720-735). Split out of [`perform_folder`] the way [`perform_move`] is split
/// from `move_job`, so a test drives the call without a frame and without the
/// other three folder ops behind it, and so the purge task [`PurgePool::hand_off`]
/// spawns has an entry point of its own.
///
/// `PurgeFolderAsync`'s row is `new InventoryFolderBase(folderID, userID)`
/// (82-85), so the parent is the zero UUID, the type and the version zero and the
/// name empty, and only the id reaches the wire
/// (`XInventoryServicesConnector.cs` 406-411).
async fn perform_purge(actor: Uuid, folder_id: Uuid, inventory: &InventoryClient) {
    let folder = InvFolder {
        id: folder_id,
        parent_id: Uuid::nil(),
        name: String::new(),
        type_code: 0,
        version: 0,
        owner: actor,
    };
    match inventory.purge_folder(&folder).await {
        Ok(true) => tracing::debug!("[AGENT INVENTORY]: folder {folder_id} purged successfully"),
        Ok(false) => tracing::warn!("[AGENT INVENTORY]: could not purge folder {folder_id}"),
        Err(error) => tracing::warn!(
            "[AGENT INVENTORY]: Exception on async purge folder for user {actor}: {error}"
        ),
    }
}

/// One admitted task-inventory delete (Q938): the Trash read, the service add and
/// the reply it owes, then the completion the frame applies 1931-1943 on. The gate,
/// the two lookups and the copy are all behind this job —
/// `ferroan_scene`'s `frame/scene_task_inventory_remove.rs` ran them on the frame
/// thread — so what is left is `Scene.RemoveTaskInventory`'s 1916 and 1922 and
/// nothing of its 1931 onward, which writes the store.
///
/// The two service calls are in the pin's order and for the pin's reason: 1916
/// reads the destination *before* 1922 builds and moves the item, so an agent the
/// service answers no Trash folder for never reaches the add. The pin has no null
/// check between them — `destFolder.ID` at 1922 throws — and Ferroan's worker
/// reads that throw as the threw completion below, which frees the job's place,
/// releases the circuit's queue and runs no removal.
async fn remove_task_item_job(
    job: RemoveTaskItemJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
) {
    // 1916: `InventoryService.GetFolderForType(remoteClient.AgentId,
    // FolderType.Trash)`. Unlike 2067's add this read is the one the pin makes
    // with no `try` of its own and no catch around it either way, so a transport
    // failure and an empty answer both end the handler here; [`response_drive`]'s
    // decline arm makes the same two reads of the same method for the same reason
    // and records the folding of an outage in `docs/found/Q665.md`.
    let trash = match inventory
        .folder_for_type(job.actor, FOLDER_TYPE_TRASH)
        .await
    {
        Ok(Some(folder)) => folder,
        Ok(None) => {
            // The service answered no Trash folder. 1922's `destFolder.ID` throws
            // a `NullReferenceException` on it, the handler ends and the viewer is
            // told nothing: no item is stored, no reply is sent and the row stays
            // in the part.
            tracing::warn!(
                "ferroan-region: the service answered no trash folder for {}; the pin throws at Scene.Inventory.cs 1922 on a null destination, so this delete stores nothing and tells the viewer nothing",
                job.actor
            );
            post_remove_task_threw(job, frame, "no trash folder");
            return;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the trash-folder read failed for {}: {error}; the pin's connector rethrows here, so this delete stores nothing and tells the viewer nothing (docs/found/Q665.md)",
                job.actor
            );
            post_remove_task_threw(job, frame, "the trash-folder read failed");
            return;
        }
    };
    // 1922 → 2066: the same row builder 288's move uses over the same C# method,
    // with the folder the pin reads at 1916 in place of the one its packet named.
    let mut item = moved_item(&job.item, trash.id, job.actor);
    // 2067 → `AddInventoryItem(remoteClient, agentItem)` 711-715, the same add
    // 288's job makes and with the same two answers: a refusal spends no `bool`
    // and still owes the 714 reply below, and an `Err` ends the handler with no
    // reply and no 1931 removal, because 847 rethrows and 713 catches nothing.
    // The answer the pin drops is Ferroan's `AddOutcome`, and its `Moved` arm
    // carries the folder 661's three messages read: the arm below spends it ahead
    // of the reply, the order 661-inside-the-add gives, exactly as on 288's road
    // (Q941 FIX 2 there, and this road's own half of it — Q917's FIX 1).
    let outcome = match add_inventory_item(inventory, &mut item).await {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::error!(
                "ferroan-region: the add of task item {} deleted from prim {} for {} failed: {error}; the pin rethrows at 847 and 713 catches nothing, so this job ends and the remover is told nothing",
                item.id,
                job.local_id,
                job.actor
            );
            post_remove_task_threw(job, frame, "the add threw");
            return;
        }
    };
    // 714's reply, built once and shared with the notice below: 682's element
    // and 714's packet are the pin's one `InventoryItemBase` over the row as
    // the add finally placed it.
    let reply = create_update_item(&item);
    // 661 first on the `Moved` answer, ahead of the reply: `ChangePlacement` is
    // inside the 2067 add — the pin's 713 drops the `bool` but not what 661
    // sends — so the trio goes out before 714, both posts riding the frame's
    // one channel in that order. `placement_notice` resolved 676–679's seat
    // before 680's read (Q941 FIX 3); a closed 677 gate answers no notice and
    // posts nothing, as the pin's `return` at 677 does, and the reply below
    // rides regardless, as 714 does.
    if let crate::take_drive::AddOutcome::Moved { folder } = &outcome
        && let Some(notice) =
            crate::take_drive::placement_notice(frame, inventory, &reply, folder).await
        && let Err(error) = frame.inventory_placement(notice)
    {
        tracing::error!(
            "ferroan-region: the placement of task item {} deleted from prim {} for {} was not posted: {error}; the remover is not told which folder it went to",
            item.id,
            job.local_id,
            job.actor
        );
    }
    // 714: `remoteClient.SendInventoryItemCreateUpdate(item, 0)`, unconditional
    // and over the row as the add finally placed it, so the reply names the Trash
    // folder the item really is in and not the one 1916 read when a fallback moved
    // it. As for 288's move, the frame resolves the recipient off the row: the
    // remover is its owner, 2062 having handed `CreateAgentInventoryItemFromTask`
    // the remover as `destAgent`.
    if let Err(error) = frame.inventory_create_update(job.actor, reply) {
        tracing::error!(
            "ferroan-region: the create-update reply for task item {} deleted for {} was not posted: {error}; the remover is not told where the item landed",
            item.id,
            job.actor
        );
    }
    // 1931, posted after the reply on the same channel so the frame applies the
    // two in the pin's order and not the other way about. The frame re-reads the
    // row it finds there, as the pin re-reads it at 1931 after the add at 1922 and
    // not when the packet arrived, so no decision rides this post.
    if let Err(error) = frame.remove_task_item_done(
        job.actor,
        job.local_id,
        job.item_id,
        job.slot,
        job.generation,
    ) {
        tracing::error!(
            "ferroan-region: the completion of the delete of task item {} from prim {} for {} was not posted to the frame: {error}; the item stays in the part",
            job.item_id,
            job.local_id,
            job.actor
        );
    }
}

/// The threw completion of one admitted task delete: the job's place in
/// `region.inventory-op-jobs` given back and the circuit's deferred operations
/// released, with no removal, because there is no completion's answer to re-read
/// at 1931. The place is freed through this post and not by the job's own drop,
/// as [`move_task_item_job`] does for the same reason: the viewer's deferred
/// deletes have to be released on this road too, against the row the throw left in
/// the part, and the place freed before the drain so the first re-run that admits
/// takes a freed place rather than reporting a full bound.
fn post_remove_task_threw(job: RemoveTaskItemJob, frame: &TerrainFrame, cause: &str) {
    if let Err(error) = frame.remove_task_item_threw(job.actor, job.slot, job.generation) {
        tracing::error!(
            "ferroan-region: the threw-delete notice of task item {} from prim {} for {} ({cause}) was not posted to the frame: {error}; the viewer's deferred deletes are not released and the row stays in the part",
            job.item_id,
            job.local_id,
            job.actor
        );
    }
}

/// One admitted update (Q912): the blocks in packet order, then the job's place
/// given back. Split from [`perform_update`] the way [`move_job`] is split from
/// [`perform_move`], so a test drives the writes and the replies without a
/// frame.
async fn update_job(job: UpdateJob, frame: &TerrainFrame, inventory: &InventoryClient) {
    let actor = job.actor;
    // The circuit the frame stamped at admission, cloned once per post the job
    // makes. The frame seats every delivery on this feed and not on whichever
    // session holds `actor` when the answer lands (Q912 FIX 6).
    let circuit = job.circuit.clone();
    let mut delivered = false;
    perform_update(&job, inventory, &mut |delivery| {
        delivered = true;
        // Every post holds the job's place, cloned in from the job (Q912 FIX
        // 5). The frame frees it with the last holder, so a worker the region's
        // shutdown aborts between two blocks cannot free a place whose answer
        // the frame is still holding.
        if let Err(error) = frame.op_answer(OpAnswer::sent(
            actor,
            circuit.as_ref(),
            delivery,
            job.slot.clone(),
        )) {
            tracing::error!(
                "ferroan-region: an inventory edit of {actor} was not posted to the frame: {error}; the editor is not told the item changed"
            );
        }
    })
    .await;
    if !delivered {
        // The job answered nothing, so it posts nothing and frees its own place
        // when the job drops, as a move whose read-backs found no row does.
        return;
    }
    // The job's last post, which carries the place it has been holding and
    // nothing to seat. The frame frees it after seating, or with the last of the
    // deliveries above if the frame gets to them first.
    if let Err(error) = frame.op_answer(OpAnswer::ended(actor, circuit.as_ref(), job.slot)) {
        tracing::error!(
            "ferroan-region: the end of the update of {actor} was not posted to the frame: {error}"
        );
    }
}

/// The service half of one admitted update: one `Scene.UpdateInventoryItem`
/// (`Scene.Inventory.cs` 1016-1166) per block, in packet order, which is the
/// order `LLClientView.HandleUpdateInventoryItem` (10479-10509) raises the
/// event in. Every block the method writes answers `send` where the pin sends
/// (1157) and nothing where it does not, and a block's reply is posted while the
/// blocks behind it are still being read, as the pin's are.
///
/// The two failures are two different things, as the module doc records. A block
/// whose item the service has nothing for is skipped and the next one runs,
/// because `GetItem`'s connector answers null (536-561) and 1028's `is not null`
/// is then false. A block whose write fails ends the job, because `UpdateItem`'s
/// connector rethrows and the throw escapes the method at 1141 and out of the
/// handler's loop at 10485 — so the blocks behind it are neither written nor
/// answered.
async fn perform_update(
    job: &UpdateJob,
    inventory: &InventoryClient,
    send: &mut impl FnMut(OpDelivery),
) {
    for item in &job.items {
        // 1027: `InventoryService.GetItem(remoteClient.AgentId, itemID)`, with
        // the circuit's agent as the principal and never an id the packet
        // carries. The pin discards nothing here: `item` is the object every
        // line below reads and 1141 writes.
        let read = match inventory.get_item(job.actor, item.id).await {
            Ok(read) => read,
            // The connector catches its own request exceptions and answers
            // null, so an outage reads as a missing item and the same 1162-1164
            // line follows.
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the read of item {} for {} failed: {error}; the pin's connector answers null and the same not-found line follows",
                    item.id,
                    job.actor
                );
                None
            }
        };
        let Some(mut stored) = read else {
            // 1028 and 1160-1165: the item was not found, the pin logs one line
            // naming the item id and the agent's name, and the block is skipped.
            // This loop goes on to the next one, which is what the pin's handler
            // does — it raises the event per block and nothing breaks the loop.
            tracing::warn!(
                "ferroan-region: item id {} not found for an inventory item update for {}",
                item.id,
                job.actor
            );
            continue;
        };
        // 1030-1031: `if (item.Owner.NotEqual(remoteClient.AgentId)) return;` —
        // a bare `return` out of `Scene.UpdateInventoryItem`, and the pin raises
        // that method **once per block** inside the handler's loop (10485-10508,
        // which carries no `try`), so the refusal is this block's and not the
        // packet's: a viewer editing two items, the first of which it does not
        // own, is told nothing about the first and the second is still updated.
        // Nothing is logged, as the pin logs nothing on this arm.
        if stored.owner != job.actor {
            continue;
        }
        // The block, mutable for the same reason the pin's `itemUpd` is: 1040
        // and 1049 write onto it and 1054-1055 copy it onto the stored item.
        let mut upd = item.clone();
        let mut send_update = false;
        // 1035: `item.Flags = (item.Flags & ~(uint)255) | (itemUpd.Flags & (uint)255);`
        // — the one field the merge takes unconditionally, outside the
        // `NextPermissions` block, so an item whose block carries no next-owner
        // mask still has its low byte replaced and nothing is sent for it.
        stored.flags = (stored.flags & FLAG_HIGH_BITS) | (upd.flags & FLAG_LOW_BYTE);
        // 1036-1053: the two landmark rules. Both write onto the block and set
        // `sendUpdate`, which is the whole of what makes 1157 fire for a rename
        // that did not touch a permission.
        if stored.asset_type == i32::from(ASSET_LANDMARK_TYPE_CODE) {
            // 1038-1042: a landmark whose name lost the `"HG "` prefix gets it
            // back. The stored item's name is the one tested and the block's is
            // the one written, because 1054 copies the block over it.
            if stored.name.starts_with(LANDMARK_HG_PREFIX)
                && !upd.name.starts_with(LANDMARK_HG_PREFIX)
            {
                upd.name = format!("{LANDMARK_HG_PREFIX}{}", upd.name);
                send_update = true;
            }
            // 1044-1052: the `"@ htt…"` tail of a landmark description is
            // restored when the new description carries no `'@'` at all, which
            // is the viewer's own way of saying it did not mean to drop it. The
            // pin nests the two tests at 1045 and 1047; one conjunction is the
            // same condition and neither test writes.
            if let Some(index) = stored.description.rfind(LANDMARK_URL_TAIL)
                && !upd.description.contains('@')
            {
                upd.description
                    .push_str(&format!(" {}", &stored.description[index..]));
                send_update = true;
            }
        }
        // 1054-1055: the two names the handler read are the two the item takes.
        stored.name = upd.name.clone();
        stored.description = upd.description.clone();
        // 1062-1142: everything else — the masks, the group, the sale, the type
        // — is written only when the block carries a next-owner mask. 1062's own
        // comment is the pin's: "Use this to determine validity. Can never be 0
        // if valid". A block with no such mask has its low byte merged above and
        // nothing else happens to it and nothing is sent.
        if upd.next_permissions != 0 {
            // 1064-1072: export may not be set by an agent who is not the
            // creator, or whose item carries no export bit already, in either of
            // the two masks 1071 tests.
            let deny_export_change = (stored.base_permissions & (PERM_ALL | PERM_EXPORT))
                != (PERM_ALL | PERM_EXPORT)
                || (stored.current_permissions & PERM_EXPORT) == 0
                || ferroan_scene::omv_uuid(&stored.creator_id) != stored.owner;
            if deny_export_change {
                // 1079-1092: force what the item already had and take export off
                // what it did not. The `All` at 1085 is the pin's own force, not
                // a mask the caller chose.
                if (stored.everyone_permissions & PERM_EXPORT) != 0 {
                    upd.next_permissions = PERM_ALL;
                    upd.everyone_permissions |= PERM_EXPORT;
                } else {
                    upd.everyone_permissions &= !PERM_EXPORT;
                }
            } else if (upd.everyone_permissions & PERM_EXPORT) != 0 {
                // 1093-1101: the other way round — a new state that is exportable
                // forces full permissions, and the pin's log line for it (1098)
                // is commented out.
                upd.next_permissions = PERM_ALL;
            }
            // 1103-1113: the three masks, each compared before it is replaced and
            // each setting its own overwrite bit when the comparison differs. The
            // comparison is against `itemUpd`'s mask **and the stored item's base
            // mask**, which is why a base mask without the bit takes it off
            // whatever the viewer asked for.
            if stored.next_permissions != (upd.next_permissions & stored.base_permissions) {
                stored.flags |= FLAG_OVERWRITE_NEXT_OWNER;
            }
            stored.next_permissions = upd.next_permissions & stored.base_permissions;
            if stored.everyone_permissions != (upd.everyone_permissions & stored.base_permissions) {
                stored.flags |= FLAG_OVERWRITE_EVERYONE;
            }
            stored.everyone_permissions = upd.everyone_permissions & stored.base_permissions;
            if stored.group_permissions != (upd.group_permissions & stored.base_permissions) {
                stored.flags |= FLAG_OVERWRITE_GROUP;
            }
            stored.group_permissions = upd.group_permissions & stored.base_permissions;
            // 1115-1117.
            stored.group_id = upd.group_id;
            stored.group_owned = upd.group_owned;
            // 1118-1123: 1117 assigned the block's date and the two arms below
            // assign the same value back, the zero arm with the run's own time.
            // The zero is the viewer's "newly created" and 1121 stamps it.
            stored.creation_date = if upd.creation_date == 0 {
                wall_clock()
            } else {
                upd.creation_date
            };
            // 1125-1126: the folder move the pin has commented out. `upd.folder`
            // travelled with the job for this reason and is dropped here, as a
            // move's name is dropped at `MoveItems`.
            // 1127: the inventory type. The wire field is a signed byte and the
            // item's an `int`, so the pin's assignment sign-extends.
            stored.inv_type = i32::from(upd.inv_type);
            // 1129-1133: the sale, with its own overwrite bit. `SaleType` is a
            // `byte` on both sides (`InventoryItemBase.cs` 345), so the
            // comparison narrows the stored item's the way [`give_copy`] does.
            if stored.sale_price != upd.sale_price || stored.sale_type as u8 != upd.sale_type {
                stored.flags |= FLAG_SALE;
            }
            stored.sale_price = upd.sale_price;
            stored.sale_type = i32::from(upd.sale_type);
            // 1135-1139: a wearable whose folded nibble was empty and whose block
            // fills it takes the nibble and keeps every other bit, and says so.
            if stored.inv_type == INV_TYPE_WEARABLE
                && (stored.flags & PERM_FOLDED_MASK) == 0
                && (upd.flags & PERM_FOLDED_MASK) != 0
            {
                stored.flags =
                    (stored.flags & FLAG_KEEP_HIGH_NIBBLE) | (upd.flags & PERM_FOLDED_MASK);
                send_update = true;
            }
            // 1141: `InventoryService.UpdateItem(item)`. The pin discards the
            // answer, and the connector's `UpdateItem` (448-485) catches nothing,
            // so a refusal stores nothing and a failure leaves the method.
            match inventory.update_item(&stored).await {
                Ok(true) => {}
                Ok(false) => tracing::warn!(
                    "ferroan-region: the inventory service refused the update of item {} for {}",
                    stored.id,
                    job.actor
                ),
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the update of item {} for {} failed: {error}; the pin's connector rethrows here and 1141 exits the method, so this job ends and the blocks behind it are not written",
                        stored.id,
                        job.actor
                    );
                    return;
                }
            }
        }
        // 1144-1158: the transaction id decides who is told. A non-zero id goes
        // to `AgentTransactionsModule.HandleItemUpdateFromTransaction` (1146),
        // which holds the reply until the upload the viewer attached completes
        // (`AssetXferUploader.cs` 363 and 434-439). Ferroan has no
        // `AssetUploadRequest` yet, so there is no upload here to attach and the
        // id buys nothing: the item is stored above whatever the id is and
        // nothing is sent, with a debug line that names the transaction. Q931 is
        // the item that ports the transaction module and this reply, and this
        // branch claims none of that work; docs/found/Q912.md records the gap.
        if !item.transaction_id.is_nil() {
            tracing::debug!(
                "ferroan-region: item {} was updated for {} under transaction {}; the reply is not sent because the region has no asset transactions",
                item.id,
                job.actor,
                item.transaction_id
            );
        } else if send_update {
            // 1156-1157: `if (sendUpdate) remoteClient.SendBulkUpdateInventory(item);`
            // — the item as it now stands, which is why this is built after the
            // write and not before it.
            send(OpDelivery::Bulk(give_copy(&stored)));
        }
    }
}

/// One admitted copy (Q912): the blocks in packet order, then the job's place
/// given back, as [`update_job`] does.
async fn copy_job(
    job: CopyJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    gates: &EditGates,
) {
    let actor = job.actor;
    let circuit = job.circuit.clone();
    let mut delivered = false;
    perform_copy(&job, frame, inventory, gates, &mut |delivery| {
        delivered = true;
        // Every post holds the job's place, cloned in from the job (Q912 FIX
        // 5). A copy is the job this bites: it posts one answer per block and
        // then reads the blocks behind it, so the region's shutdown aborts it
        // with answers on the frame's channel and no worker left to hold the
        // place for them.
        if let Err(error) = frame.op_answer(OpAnswer::sent(
            actor,
            circuit.as_ref(),
            delivery,
            job.slot.clone(),
        )) {
            tracing::error!(
                "ferroan-region: a copy of {actor} was not posted to the frame: {error}; the copier is not told the new item"
            );
        }
    })
    .await;
    if !delivered {
        // The job answered nothing, so it posts nothing and frees its own place
        // when the job drops.
        return;
    }
    if let Err(error) = frame.op_answer(OpAnswer::ended(actor, circuit.as_ref(), job.slot)) {
        tracing::error!(
            "ferroan-region: the end of the copy of {actor} was not posted to the frame: {error}"
        );
    }
}

/// The service half of one admitted copy: one `Scene.CopyInventoryItem`
/// (`Scene.Inventory.cs` 1592-1645) per block, in packet order, which is the
/// order `LLClientView.HandleCopyInventoryItem` (10511-10523) raises the event
/// in. Each block reads its source, decides between the two arms at 1620-1644
/// and calls `CreateNewInventoryItem`'s private core (1745-1786) at most once.
///
/// A block the method refuses sends nothing and the next one runs: 1609-1614's
/// two bare `return`s and the missing `else` on 1634 all fall out of the method
/// at 1644, and the pin's handler raises the next block's event whatever this
/// one did.
async fn perform_copy(
    job: &CopyJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    gates: &EditGates,
    send: &mut impl FnMut(OpDelivery),
) {
    for item in &job.items {
        // 1599-1615: the library first, and the agent's own inventory after it.
        // The order matters twice over — a library row never reaches 1613's copy
        // test, which sits inside the `item is null` block, and 1621-1623 reads
        // the library root's owner to decide which arm the copy takes.
        let source = match gates.library_item(item.old_item_id) {
            Some(row) => InvItem::from_library(row),
            None => {
                let row = match inventory.get_item(job.actor, item.old_item_id).await {
                    Ok(Some(row)) => row,
                    Ok(None) => {
                        // 1607-1611: `GetItem` answered null, the pin logs one
                        // line and falls out of the method.
                        tracing::warn!(
                            "ferroan-region: failed to find item {} for {} copying it",
                            item.old_item_id,
                            job.actor
                        );
                        continue;
                    }
                    Err(error) => {
                        // The connector's `GetItem` (536-561) catches its own
                        // request exceptions and answers null, so an outage reads
                        // as the same missing item and the same line at 1609.
                        tracing::warn!(
                            "ferroan-region: the read of item {} for {} failed: {error}; the pin's connector answers null and the same not-found line follows",
                            item.old_item_id,
                            job.actor
                        );
                        continue;
                    }
                };
                // 1613-1614: `if ((item.CurrentPermissions & Copy) == 0) return;`,
                // inside the null branch and so asked of the agent's own item and
                // of no library one.
                if row.current_permissions & PERM_COPY == 0 {
                    continue;
                }
                row
            }
        };
        // 1617-1618: an empty new name is the source's. `Util.FieldToString`
        // (`Util.cs` 1658-1662) never answers null, so the empty string is the
        // whole of `string.IsNullOrEmpty`.
        let new_name = if item.new_name.is_empty() {
            source.name.clone()
        } else {
            item.new_name.clone()
        };
        // 1620-1623: the copier's own item, or a library item whose root folder
        // the packet's agent id names. `oldAgentID` is compared and never
        // trusted: the read above used the circuit's agent (1605), so a viewer
        // naming another agent reads nothing it does not own and takes the
        // stricter arm.
        let own = job.actor == item.old_agent_id
            || (gates.library.is_loaded() && item.old_agent_id == gates.library.owner());
        let (base_mask, current_mask, everyone_mask, next_owner_mask, group_mask) = if own {
            // 1625-1629: the copier's own item keeps every mask it has.
            (
                source.base_permissions,
                source.current_permissions,
                source.everyone_permissions,
                source.next_permissions,
                source.group_permissions,
            )
        } else {
            // 1631-1644: another agent's item, and only a transferable one.
            // 1634-1636's second clause reads no gate that can move it — see the
            // module doc — so the arm reduces to the `Transfer` bit and the pin's
            // missing `else` is the `continue`.
            if source.current_permissions & PERM_TRANSFER == 0 {
                continue;
            }
            (
                source.next_permissions,
                source.next_permissions,
                source.everyone_permissions & source.next_permissions,
                source.next_permissions,
                source.group_permissions,
            )
        };
        // 1625-1629 and 1638-1642: the sixteen arguments both arms pass. The two
        // `(sbyte)` casts at 1627 and 1640 are the pin's, and so is the
        // `Util.UnixTimeSinceEpoch()` at 1629 and 1642 — the creation date is
        // this run's and not the source's, which is what makes a copy look
        // freshly made to the viewer.
        let new = NewItem {
            creator_id: source.creator_id.clone(),
            creator_data: source.creator_data.clone(),
            folder: item.new_folder_id,
            name: new_name,
            description: source.description.clone(),
            flags: source.flags,
            asset_id: source.asset_id,
            asset_type: source.asset_type as i8,
            inv_type: source.inv_type as i8,
            base_mask,
            current_mask,
            everyone_mask,
            next_owner_mask,
            group_mask,
            creation_date: wall_clock(),
            // 1629 and 1642 pass `item.ExperienceID`, which the copy's other
            // source — a Nini library row — never carried, so it stays at the
            // zero `UUID.TryParse` leaves (`InvItem::from_library`'s doc).
            experience_id: source.experience_id,
        };
        if create_new_inventory_item(frame, inventory, job.actor, item.callback_id, &new, send)
            .await
            .is_err()
        {
            // Q912 FIX 2: `CopyInventoryItem` (1592-1645) has no `try`, so the
            // throw left the method and the blocks behind this one were never
            // made. The callee logged it.
            break;
        }
    }
}

/// One admitted link (Q912): the one block, then the job's place given back, as
/// [`update_job`] does.
async fn link_job(
    job: LinkJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    gates: &EditGates,
) {
    let actor = job.actor;
    let circuit = job.circuit.clone();
    let mut delivered = false;
    perform_link(&job, frame, inventory, gates, &mut |delivery| {
        delivered = true;
        // Every post holds the job's place, cloned in from the job, as
        // [`update_job`]'s and [`copy_job`]'s do (Q912 FIX 5).
        if let Err(error) = frame.op_answer(OpAnswer::sent(
            actor,
            circuit.as_ref(),
            delivery,
            job.slot.clone(),
        )) {
            tracing::error!(
                "ferroan-region: a link of {actor} was not posted to the frame: {error}; the linker is not told the new item"
            );
        }
    })
    .await;
    if !delivered {
        // The job answered nothing, so it posts nothing and frees its own place
        // when the job drops.
        return;
    }
    if let Err(error) = frame.op_answer(OpAnswer::ended(actor, circuit.as_ref(), job.slot)) {
        tracing::error!(
            "ferroan-region: the end of the link of {actor} was not posted to the frame: {error}"
        );
    }
}

/// The service half of one admitted link: the private
/// `Scene.HandleLinkInventoryItem` (`Scene.Inventory.cs` 1804-1848) over the
/// packet's one block, which is what `LLClientView.HandleLinkInventoryItem`
/// (10429-10442) raises the event with.
///
/// Both of the pin's gates are here, because both read the region and not the
/// inventory service. 1812-1813 asks the permissions module
/// ([`EditGates::can_create_user_inventory`]) and 1815 asks for the agent's
/// presence, which [`TerrainFrame::presence`] answers off the frame's own
/// channel — a request and not an I/O, so the worker does not block the frame
/// and the frame does not block the worker. A read that is refused answers
/// absent with a log line rather than failing the job: the pin has no failure
/// state at 1815, only false, and 1844-1847 logs it.
///
/// 1817-1835's duplicate-link check is commented out at the pin — the viewer
/// sends deletes and creates faster than the two can be ordered — so no folder
/// is read here either, and a repeated link makes a second item.
async fn perform_link(
    job: &LinkJob,
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    gates: &EditGates,
    send: &mut impl FnMut(OpDelivery),
) {
    // The gate's own presence read, hoisted in front of it. The pin's 2484
    // clause reaches `IsAdministrator`, whose last step is `IsGridAdministrator`,
    // and that reads the presence in front of it at `PermissionsModule.cs`
    // 650-652 — `ScenePresence sp = m_scene.GetScenePresence(user); if (sp is
    // not null) return (sp.GodController.UserLevel >= 200);` — before it falls
    // through to the account service at 654-656. 1815 below asks for the same
    // presence again, so one read of the level answers both and the 1845 log
    // stays behind the gate's answer, where the pin's is. Q912 FIX 7: without
    // it the gate asks `StaffGate::cached_level`, whose one-hour entry expires
    // and which `note_account` refuses to write once the cache is full
    // (`staff.rs` 351-356), so an administrator the pin admits is refused here.
    //
    // A refused or failed read answers `None`, which is the pin's `sp is not
    // null` failing and sends the gate to its 654-656 fallback rather than to a
    // false — so this read failing cannot itself refuse a link. 170-171's
    // create gate asks the same question of the same agent, which is why the
    // read is one function and not two copies of it (Q911 finding 2).
    let level = agent_level(frame, job.actor).await;
    // 1812-1813: `if (!Permissions.CanCreateUserInventory(invType, remoteClient.AgentId)) return;`
    if !gates.can_create_user_inventory(job.link.inv_type, job.actor, level) {
        return;
    }
    // 1815: `if (TryGetScenePresence(remoteClient.AgentId, out ScenePresence _))`
    // — the presence is tested and thrown away, so only its answer is kept.
    let present = match frame.presence(job.actor) {
        Ok(pending) => match pending.wait().await {
            Ok(present) => present.is_some(),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the presence read for {} failed: {error}; the link is refused as the pin refuses an absent agent",
                    job.actor
                );
                false
            }
        },
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the presence read for {} was refused: {error}; the link is refused as the pin refuses an absent agent",
                job.actor
            );
            false
        }
    };
    if !present {
        // 1844-1847: `m_log.LogError($"[HandleLinkInventoryItem] ScenePresence for agent {remoteClient.AgentId} not found")`.
        tracing::warn!(
            "ferroan-region: scene presence for agent {} not found",
            job.actor
        );
        return;
    }
    // 1837-1842: the sixteen arguments. `remoteClient.AgentId.ToString()` is the
    // creator id and `string.Empty` the creator data, so a link is its own
    // creator's and carries no `home_url`; the five masks are `All | Export`
    // four times and `All` once, which is the pin's way of saying a link is
    // fully permitted to its owner; and `olditemID` travels as the **asset** id,
    // which the pin's `<remarks>` at 1791-1793 records as what the viewer
    // expects. `false` at 1842 is the `assetUpload` the 1721 overload swallows —
    // it reaches no line of the core (1745-1786) — so it is not carried.
    let new = NewItem {
        creator_id: job.actor.to_string(),
        creator_data: String::new(),
        folder: job.link.folder_id,
        name: job.link.name.clone(),
        description: job.link.description.clone(),
        flags: 0,
        asset_id: job.link.old_item_id,
        asset_type: job.link.item_type,
        inv_type: job.link.inv_type,
        base_mask: PERM_ALL | PERM_EXPORT,
        current_mask: PERM_ALL | PERM_EXPORT,
        everyone_mask: PERM_ALL,
        next_owner_mask: PERM_ALL | PERM_EXPORT,
        group_mask: PERM_ALL | PERM_EXPORT,
        creation_date: wall_clock(),
        // 1741: the two-argument form the 1721 overload delegates through passes
        // `UUID.Zero`, and a link reaches it there.
        experience_id: Uuid::nil(),
    };
    // One block and nothing behind it, so an `Err` ends only this job and the
    // callee has logged it (Q912 FIX 2). The result is dropped rather than
    // tested because this is the last statement of a function returning `()`:
    // an `Err` has nothing left to end and an `Ok` has nothing left to do, so
    // both answers leave the job finished and the callee's own log line as the
    // whole of the difference.
    let _ = create_new_inventory_item(
        frame,
        inventory,
        job.actor,
        job.link.callback_id,
        &new,
        send,
    )
    .await;
}

/// The arguments `CreateNewInventoryItem`'s private core
/// (`Scene.Inventory.cs` 1745-1786) takes beyond the client, the owner and the
/// callback id, which the two callers that reach it — the copy at 1625-1629 and
/// 1638-1642, and the link at 1837-1842 — each fill differently. The core's
/// `remoteClient` supplies the owner (1753) and the `callbackID` never reaches
/// the item, only the reply at 1777, so neither is among these sixteen.
struct NewItem {
    /// `creatorID`, 1754: the source's own creator on the copy's own arm and the
    /// linking agent's text on the link's.
    creator_id: String,
    /// `creatorData`, 1755: the source's, or `string.Empty` at 1838.
    creator_data: String,
    /// `folderID`, 1763: the packet's `NewFolderID` (1626, 1639) or `FolderID`
    /// (1838). `AddInventoryItem` may move it (625-650).
    folder: Uuid,
    /// `name`, 1758.
    name: String,
    /// `description`, 1759: the source's, or the packet's on the link's.
    description: String,
    /// `flags`, 1760: the source's on a copy and `0` at 1839 on a link.
    flags: u32,
    /// `assetID`, 1757: the source's, or the linked item's id on a link.
    asset_id: Uuid,
    /// `assetType`, 1761, as the pin's `(sbyte)` casts at 1627, 1640 and 1839.
    asset_type: i8,
    /// `invType`, 1762, from the same casts and from the link's own field.
    inv_type: i8,
    /// `baseMask`, 1768.
    base_mask: u32,
    /// `currentMask`, 1764.
    current_mask: u32,
    /// `everyoneMask`, 1766.
    everyone_mask: u32,
    /// `nextOwnerMask`, 1765.
    next_owner_mask: u32,
    /// `groupMask`, 1767.
    group_mask: u32,
    /// `creationDate`, 1769: `Util.UnixTimeSinceEpoch()` at 1629, 1642 and 1841.
    creation_date: i32,
    /// `experienceID`, 1770: the source's on a copy and `UUID.Zero` at 1741 on a
    /// link, which reaches the core through the two-argument form.
    experience_id: Uuid,
}

/// `CreateNewInventoryItem`'s private core (`Scene.Inventory.cs` 1745-1786),
/// which the copy and the link both reach and which the three arguments above
/// fill: build the item, force the animation set's masks, add it, and answer
/// with the item as the service now holds it.
///
/// The core sets no `GroupID`, no `GroupOwned`, no `SalePrice` and no `SaleType`
/// — 1751-1771's initializer names neither — so a copy or a link carries the
/// zero id, `false`, `0` and `0` whatever its source had. `ID = UUID.Random()`
/// at 1756 is a fresh v4 and not a derivation of anything.
///
/// `AddInventoryItem`'s answer decides the reply: 1775-1778 sends the
/// create-update when it is true and 1779-1785 raises the dialog module's alert
/// and logs when it is false. [`crate::take_drive::add_inventory_item`] is the
/// port of 614-672, fallback folder included, and 661's `ChangePlacement` is
/// [`crate::take_drive::AddOutcome::Moved`], which this function turns into an
/// [`OpDelivery::Placement`] ahead of the create-update below — the pin's order,
/// because 661 is inside `AddInventoryItem` and 1777 is after the call (Q941).
///
/// Both replies ride the job's own `send`, and that is Q912 FIX 5: the alert is
/// a delivery of the job's own (`OpDelivery::FailedToCreate`) and rides the same
/// `send` the create-update rides, so the place the job holds in
/// `region.inventory-op-jobs` is still held while the alert is in flight instead
/// of being released with it. The frame builds the packet from the constant, as
/// it builds every other alert's, and this function names no text. The
/// placement notice is the one delivery that also reads the frame, Q941's:
/// `placement_notice` resolves 676–679's seat off it **before** 680's read, and
/// the notice then rides this `send` like the others.
///
/// `Err` is a service exception and not a refusal, and the caller stops on it
/// (Q912 FIX 2). `CreateNewInventoryItem`'s core (1745–1786) has no `try`, so
/// the throw `AddInventoryItem` lets out of 1775 leaves the method and the copy's
/// or the link's remaining blocks are never made; the refusal at 1779 is the only
/// road to the alert, and a malformed reply is not one.
async fn create_new_inventory_item(
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    owner: Uuid,
    callback_id: u32,
    new: &NewItem,
    send: &mut impl FnMut(OpDelivery),
) -> Result<(), InventoryError> {
    let mut item = InvItem {
        id: Uuid::new_v4(),
        asset_id: new.asset_id,
        folder: new.folder,
        name: new.name.clone(),
        description: new.description.clone(),
        asset_type: i32::from(new.asset_type),
        inv_type: i32::from(new.inv_type),
        current_permissions: new.current_mask,
        next_permissions: new.next_owner_mask,
        everyone_permissions: new.everyone_mask,
        base_permissions: new.base_mask,
        group_permissions: new.group_mask,
        flags: new.flags,
        creator_id: new.creator_id.clone(),
        creator_data: new.creator_data.clone(),
        owner,
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: 0,
        sale_type: 0,
        creation_date: new.creation_date,
        experience_id: new.experience_id,
    };
    // 1772-1774: the animation set's masks, forced on the way in. `true` is the
    // pin's own argument, so the `IsCreator` arm of `enforceItemPermitions`
    // (`Source/OpenSim.Framework/AnimationSet.cs` 59-85) is the one that runs and
    // the `allowedBasePermitions` pair at 42-43 never does.
    if item.inv_type == INV_TYPE_ANIMATION_SET {
        enforce_animation_set_permissions(&mut item);
    }
    match crate::take_drive::add_inventory_item(inventory, &mut item).await {
        Ok(crate::take_drive::AddOutcome::Added) => {}
        Ok(crate::take_drive::AddOutcome::Moved { folder }) => {
            // 661, inside 652's success arm and ahead of 664's `return true`, so
            // ahead of 1777's reply below. The notice is built from the same
            // `create_update_item` the reply is built from, because 682's element
            // and 1777's packet are the pin's one `InventoryItemBase`.
            //
            // The post carries the job's place like every other delivery here
            // (Q912 FIX 5), and the job's captured circuit plays no part in it:
            // `ChangePlacement` is not one of 1777's two replies and does not
            // take `remoteClient`. `placement_notice` resolved 676–679's seat
            // off the frame **before** 680's read and the notice carries it, so
            // the three write on the seat the owner held before the read and not
            // on whichever seat holds the owner when the delivery lands (Q941
            // FIX 3). A closed 677 gate answers no notice and sends nothing
            // here — 1777's reply below rides regardless, on `remoteClient` as
            // the pin's does.
            if let Some(notice) = crate::take_drive::placement_notice(
                frame,
                inventory,
                &create_update_item(&item),
                &folder,
            )
            .await
            {
                send(OpDelivery::Placement(notice));
            }
        }
        Ok(crate::take_drive::AddOutcome::Refused) => {
            // 1779-1785: the alert first and the warning after, in the pin's
            // order. `DialogModule.SendAlertToUser` (83-86) is
            // `SendAgentAlertMessage(text, false)`, the packet the frame's
            // `AgentAlertModal(text, false)` arm writes; whether the post reaches
            // the frame is the caller's `send` to report, as it reports every
            // other delivery's.
            send(OpDelivery::FailedToCreate);
            tracing::warn!(
                "ferroan-region: failed to add item for {owner} in CreateNewInventoryItem!"
            );
            return Ok(());
        }
        Err(error) => {
            // Q912 FIX 2: a throw at 1775 is not the refusal at 1779. `AddItem`
            // (413-446) catches nothing, `MakePostDicRequest` logs and rethrows
            // at 847, and 1775 has no `catch`, so the method ends here — no
            // create-update, no alert, and no block behind this one.
            tracing::error!(
                "ferroan-region: the add of item {} for {owner} failed: {error}; the pin rethrows at 847 and 1775 catches nothing, so this job ends and the blocks behind it are not made",
                item.id
            );
            return Err(error);
        }
    }
    // 1777: `remoteClient.SendInventoryItemCreateUpdate(item, callbackID)`, over
    // the item as the add left it — the folder a fallback moved it to included,
    // which is why this is built from `item` after the call and not from `new`.
    send(OpDelivery::CreateUpdate {
        callback_id,
        item: create_update_item(&item),
    });
    Ok(())
}

/// `AnimationSet.enforceItemPermitions(it, true)`'s `IsCreator` arm
/// (`Source/OpenSim.Framework/AnimationSet.cs` 67-85), which 1774 calls: the
/// base and current masks keep `createBasePermitions` (39), the next-owner mask
/// keeps `createNextPermitions` (40), and the group and everyone masks are
/// cleared. The three `&=` are the pin's and not assignments — a mask the caller
/// built narrower than `createBasePermitions` stays narrower.
fn enforce_animation_set_permissions(item: &mut InvItem) {
    item.base_permissions &= ANIMATION_BASE_PERMISSIONS;
    item.current_permissions &= ANIMATION_BASE_PERMISSIONS;
    item.next_permissions &= ANIMATION_NEXT_PERMISSIONS;
    item.group_permissions = 0;
    item.everyone_permissions = 0;
}

/// `Util.UnixTimeSinceEpoch()` (1629, 1642, 1841 and 1121), in the seconds the
/// item's `CreationDate` holds. A clock behind the epoch answers zero, which is
/// the creation date 1120-1123 reads as "newly created" and stamps again — the
/// same nothing the pin's own clock would give it.
fn wall_clock() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i32)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU32};
    use std::sync::{Arc, Mutex};

    // The tuple's conversion, which is how a served reply with a `Content-Length`
    // is built; the chunked half builds its `Response` by hand instead, because a
    // body of unknown length is not a tuple.
    use axum::response::IntoResponse;
    use ferroan_http::url_decode;
    use ferroan_scene::create_update::CreateUpdateItem;
    use ferroan_scene::inventory_ops::{
        CopyItem, CopyJob, CreateItem, CreateJob, FolderBlock, FolderJob, FolderMove, FolderOp,
        InventoryCreateFacts, LinkItem, LinkJob, MoveItem, MoveJob, MoveSlot, MoveTaskItemJob,
        OpDelivery, RemoveJob, RemoveTaskItemJob, UpdateItem, UpdateJob,
    };
    use ferroan_scene::inventory_transfer::GiveCopy;
    use ferroan_scene::{
        AvatarLook, AvatarPacket, DeleteRights, Presence, TerrainFrame, ViewerLink,
        terse::ViewerFeed,
    };
    use ferroan_services::library::Library;
    use ferroan_types::{
        PERM_ALL, PERM_ALL_AND_EXPORT, PERM_ALL_AND_EXPORT_NO_MOD, PERM_COPY, PERM_MODIFY,
    };
    use std::time::{SystemTime, UNIX_EPOCH};
    use uuid::Uuid;

    use super::{
        AssetClient, CreateEnd, EditGates, InventoryClient, create_gate_admits, create_job,
        create_update_item, folder_admits, perform_copy, perform_create, perform_folder,
        perform_link, perform_move, perform_remove, perform_update,
    };

    /// [`EditGates`] for a test that is not about a gate: bypass on, so the
    /// link's create gate admits every inventory type, no staff gate bound, and
    /// no library, so a copy takes its inventory road. Q912's gate tests build
    /// their own and name the field they move.
    fn gates() -> EditGates {
        EditGates {
            bypass: true,
            script_creators_admins_only: false,
            staff: None,
            library: Library::absent(),
        }
    }

    /// The rig's mover, `tools/give-oracle/Program.cs` 52: the agent
    /// `Scene.MoveInventoryItem` 1686 reads off `remoteClient.AgentId` and hands
    /// to `MoveItems` and to every read-back. No test takes its actor from here
    /// alone — [`the_principal_is_the_movers_and_never_one_the_packet_named`]
    /// ties this constant to the recording's own `moved` lines.
    const MOVER: &str = "00000000-0000-4000-8000-000000000001";

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().expect("the mock's cell is not poisoned")
    }

    /// A read-back the test holds: the item id it is held for and the answer
    /// that lets it through.
    type Hold = (Uuid, tokio::sync::oneshot::Receiver<()>);

    /// One mock inventory service, over every call the three workers on this
    /// module make: `MOVEITEMS`, whose answer the pin discards apart from one
    /// warning (1691-1692); `GETITEM`, whose row becomes one read-back; Q855's
    /// `DELETEFOLDERS` and `DELETEITEMS`; and Q912's `UPDATEITEM`, `ADDITEM`,
    /// `GETFOLDERFORTYPE` and `GETROOTFOLDER`. Every request body is recorded in
    /// order, and every served request and every delivered row is pushed onto one
    /// timeline, so the assertion is on the order and on the fields and not on a
    /// sequence a test rebuilds after the fact.
    ///
    /// A method with no branch of its own falls into the trailing `MOVEITEMS`
    /// arm, which answers a `bool` and names itself on the timeline. That is why
    /// Q912's four methods each carry one: a request the mock cannot tell apart
    /// from a move would put a `METHOD=MOVEITEMS` line on the timeline the
    /// replays below compare against the pin's own call list.
    #[derive(Clone)]
    struct MockMove {
        /// The `GETITEM` answers by item id; an id the map lacks answers
        /// `RESULT False`, the null the connector folds a missing item into
        /// (536-561).
        items: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The status `GETITEM` carries: `200` on the served and the missing
        /// roads, and `500` in the test that drives the transport failure the
        /// connector catches and answers null with.
        item_status: Arc<Mutex<u16>>,
        /// The status `MOVEITEMS` carries: `200` on every road the recording
        /// holds, and `503` in the test that drives the failure
        /// `XInventoryServicesConnector.MoveItems` (487-514) does not catch.
        move_status: Arc<Mutex<u16>>,
        /// What `MOVEITEMS` answers: the pin's fake returns the case's
        /// `moveRefused` inverted, so a refused move answers `False`.
        move_answer: Arc<Mutex<bool>>,
        /// The literal `MOVEITEMS` body the test injected, which replaces
        /// [`result_reply`] under the same status. `fixtures/give`'s recording
        /// carries no case that answers a malformed document — the pin's fake
        /// answers a `bool` and never writes bytes — so these are the bytes
        /// [`MALFORMED_MOVE_REPLY`] names, and `fixtures/inventory-move-reply`
        /// is where the pin's own connector's answer to them is recorded.
        move_body: Arc<Mutex<Option<String>>>,
        /// Whether the `MOVEITEMS` reply is chunked and names no
        /// `Content-Length`. `fixtures/inventory-move-reply` records the framing
        /// beside the body, because `MakePostDicRequest`'s test at 838 reads the
        /// header before it reads the bytes and one body under two framings is
        /// two answers. The two calls carry their own knob because they are
        /// served different bodies: the move's is the case's injected one and
        /// the read-backs' is the row, and a test that injects a framing into
        /// the move means the move.
        move_chunked: Arc<Mutex<bool>>,
        /// The same, for the `GETITEM` replies, which
        /// `the_client_answers_what_the_pinned_connector_answered` sets from a
        /// recorded `get` case and no worker test leaves on.
        item_chunked: Arc<Mutex<bool>>,
        /// The one read-back the test holds, if it set one. The mock awaits the
        /// answer before serving that id's row, so a test can watch the mover
        /// while a later read-back is outstanding.
        hold: Arc<Mutex<Option<Hold>>>,
        /// Q855's two deletes. The status `DELETEFOLDERS` and `DELETEITEMS`
        /// each carry, and the answer `DELETEFOLDERS` gives. The pin discards
        /// both answers (1862, 1874), so the answer knob turns a served delete
        /// into the refusal and nothing else moves; the two statuses are
        /// separate because the test that drives the folders leg's failure has
        /// to leave the items leg servable, to prove it was never reached.
        folder_status: Arc<Mutex<u16>>,
        item_delete_status: Arc<Mutex<u16>>,
        folder_answer: Arc<Mutex<bool>>,
        /// The literal body the `DELETEFOLDERS` test injected, which replaces
        /// [`result_reply`] under the same status, for the reason [`move_body`]
        /// gives: the two knobs above reach the transport road and the served
        /// answer, and neither reaches the third road this leg's decode is
        /// strict for, a status 200 carrying a document the reader cannot
        /// parse. [`MALFORMED_MOVE_REPLY`] is the body, and the pin's answer to
        /// it is recorded at `MoveItems` and not at `DeleteFolders`.
        folder_body: Arc<Mutex<Option<String>>>,
        /// The same for the `DELETEFOLDERS` reply, and for the same reason
        /// [`move_chunked`] gives: one body under two framings is two answers at
        /// the pin, because `MakePostDicRequest` tests `Content-Length` at 838
        /// before it hands the body to either reader. The folders leg is the one
        /// whose answer can stop the job, so it is the one whose framing Q855's
        /// review posts a chunked reply at.
        folder_chunked: Arc<Mutex<bool>>,
        /// Q912's write. `500` in the one recorded case whose `UpdateItem` throws
        /// at the pin, because the connector's `UpdateItem` (448-485) catches
        /// nothing where `MoveItems` (487-514) and `GetItem` (536-561) do, and a
        /// failure there leaves `Scene.UpdateInventoryItem` at 1141 with the
        /// blocks behind it unwritten. `update_body` is the second road to the
        /// same end and the one Q912 FIX 2 added: a status 200 carrying a
        /// document the reader cannot parse, which the connector's stream
        /// overload throws at 841 and 847 rethrows, and which the string
        /// overload used to answer as the empty map a refusal reads as.
        update_status: Arc<Mutex<u16>>,
        update_body: Arc<Mutex<Option<String>>>,
        /// Q912's add, and the two folder lookups `Scene.AddInventoryItem`
        /// (614-672) falls back to. `add_answer` is the pin's fake refusing the
        /// add, which is the road to 1779-1785's alert. `add_status` and
        /// `add_body` are the two roads to an exception, which Q912 FIX 2 keeps
        /// apart from that refusal: neither falls through to 625's fallback
        /// folder any more, because the pin's 616 has no `try` and a throw there
        /// ends the method. The status is the transport road only — `post` refuses
        /// a 503 whatever decode the call site picks — so each is witnessed by its
        /// own test: `a_failed_add_ends_the_copy_before_the_next_block` sets the
        /// status and `a_malformed_add_reply_ends_the_copy_before_the_next_block`
        /// sets the body, and only the body tells the two decodes apart. The two
        /// folder knobs answer the fallback's lookups,
        /// and a `None` is the empty answer 813's `folder is null` reads. Both the
        /// copy and the link replay set the type knob, because a recorded case's
        /// new item lands in the folder the pin's fake answers `GetFolderForType`
        /// with. The root knob is the one no recorded copy case reaches — every
        /// copy's type lookup answers a folder — so
        /// `a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root` sets it,
        /// and so does `every_recorded_link_replays` for
        /// `link-into-a-nil-folder`, the one recorded case that walks the leg on its
        /// own.
        add_status: Arc<Mutex<u16>>,
        add_body: Arc<Mutex<Option<String>>>,
        add_answer: Arc<Mutex<bool>>,
        type_folder: Arc<Mutex<Option<Uuid>>>,
        root_folder: Arc<Mutex<Option<Uuid>>>,
        /// Q912 FIX 2's second half: the body the two folder lookups answer
        /// instead of [`folder_reply_or_refusal`]'s. Two bodies are set on each,
        /// one per road: [`SUCCESS_WITHOUT_FOLDER_REPLY`] is the review's success
        /// that names no folder, which passes the reader and throws at the pin's
        /// index, and [`MALFORMED_MOVE_REPLY`] is the body the throwing decode is
        /// for, which a reply that parses cannot walk. The two knobs are separate
        /// because the two lookups are two reads of the pin's (187 and 198) and
        /// each throws on its own.
        type_folder_body: Arc<Mutex<Option<String>>>,
        root_folder_body: Arc<Mutex<Option<String>>>,
        /// Q941's 661, and the three knobs the recorded case
        /// `link-the-first-add-is-refused` needs to walk it.
        ///
        /// `refuse_first_add` is the rig's `refuseFirstAdd` counter closing over
        /// `ObserveLink`'s proxy: the first that many `ADDITEM` calls answer
        /// false and every later one answers [`Self::add_answer`], which is 616's
        /// add refused and 652's answering true — the road the recording walks.
        /// Zero leaves every add to `add_answer` alone, so no case but this one
        /// moves.
        ///
        /// `root_folder_name` is the name [`edit_folder_reply`]'s second
        /// argument takes on this one case: `EditRootFolder`
        /// (`tools/give-oracle/Program.cs` 2382-2386) builds the root
        /// `InventoryFolderBase(RootFolder, "root", …)`, and 683 reads `f.Name`
        /// for the alert. The default `"objects"` is `EditFolderForType`'s own
        /// folder name and stays for every case that never reaches 661.
        ///
        /// `parent_folder` is 680's answer, the id and the name `EditGetFolder`
        /// (`tools/give-oracle/Program.cs` 2404-2408) gives — `EditParentFolder`
        /// and `EditParentFolderName`, "the root's parent" — and `None` is the
        /// empty document 813's `folder is null` reads, which is the pin's
        /// `parent is null` and 684-685's `" under "` clause left off.
        refuse_first_add: Arc<Mutex<usize>>,
        root_folder_name: Arc<Mutex<Option<String>>>,
        parent_folder: Arc<Mutex<Option<(Uuid, String)>>>,
        /// Everything that happened, in order: `METHOD=MOVEITEMS` and
        /// `METHOD=GETITEM:<id>` as the mock serves them, `METHOD=DELETEFOLDERS`
        /// and `METHOD=DELETEITEMS` for Q855's two deletes, Q912's
        /// `METHOD=UPDATEITEM`, `METHOD=ADDITEM`, `METHOD=GETFOLDERFORTYPE`,
        /// `METHOD=GETROOTFOLDER` and, since Q941, `METHOD=GETFOLDER` for 680's
        /// read of the fallback folder's own parent, and `bulkUpdate:<id>` as the
        /// worker delivers a row to the mover.
        timeline: Arc<Mutex<Vec<String>>>,
        recorded: Arc<Mutex<Vec<String>>>,
    }

    impl MockMove {
        fn new() -> Self {
            Self {
                items: Arc::new(Mutex::new(HashMap::new())),
                item_status: Arc::new(Mutex::new(200)),
                move_status: Arc::new(Mutex::new(200)),
                move_answer: Arc::new(Mutex::new(true)),
                move_body: Arc::new(Mutex::new(None)),
                move_chunked: Arc::new(Mutex::new(false)),
                item_chunked: Arc::new(Mutex::new(false)),
                hold: Arc::new(Mutex::new(None)),
                folder_status: Arc::new(Mutex::new(200)),
                item_delete_status: Arc::new(Mutex::new(200)),
                folder_answer: Arc::new(Mutex::new(true)),
                folder_body: Arc::new(Mutex::new(None)),
                folder_chunked: Arc::new(Mutex::new(false)),
                update_status: Arc::new(Mutex::new(200)),
                update_body: Arc::new(Mutex::new(None)),
                add_status: Arc::new(Mutex::new(200)),
                add_body: Arc::new(Mutex::new(None)),
                add_answer: Arc::new(Mutex::new(true)),
                type_folder: Arc::new(Mutex::new(None)),
                root_folder: Arc::new(Mutex::new(None)),
                type_folder_body: Arc::new(Mutex::new(None)),
                root_folder_body: Arc::new(Mutex::new(None)),
                refuse_first_add: Arc::new(Mutex::new(0)),
                root_folder_name: Arc::new(Mutex::new(None)),
                parent_folder: Arc::new(Mutex::new(None)),
                timeline: Arc::new(Mutex::new(Vec::new())),
                recorded: Arc::new(Mutex::new(Vec::new())),
            }
        }
        /// The request bodies, in order.
        fn bodies(&self) -> Vec<String> {
            lock(&self.recorded).clone()
        }
        /// The served requests and the delivered rows, in order.
        fn timeline(&self) -> Vec<String> {
            lock(&self.timeline).clone()
        }
    }

    async fn mock_service(mock: MockMove) -> InventoryClient {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let inventory = {
            let mock = mock.clone();
            axum::routing::post(move |request: axum::extract::Request| {
                let mock = mock.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    lock(&mock.recorded).push(body.clone());
                    let (status, reply, chunked) = if body.contains("METHOD=GETITEM") {
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.item_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let id = form_fields(&body)
                            .iter()
                            .find(|(name, _)| name == "ID")
                            .map(|(_, value)| Uuid::parse_str(value).unwrap())
                            .unwrap_or_else(Uuid::nil);
                        lock(&mock.timeline).push(format!("METHOD=GETITEM:{id}"));
                        // The read-back this test holds, if it is this one: the
                        // guard ends before the await, so nothing else is kept
                        // waiting on the mock's cell.
                        let held = {
                            let mut held = lock(&mock.hold);
                            match held.as_ref() {
                                Some((asked, _)) if *asked == id => held.take(),
                                _ => None,
                            }
                        };
                        if let Some((_id, release)) = held {
                            let _ = release.await;
                        }
                        let reply = lock(&mock.items)
                            .get(&id)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false));
                        (status, reply, *lock(&mock.item_chunked))
                    } else if body.contains("METHOD=DELETEFOLDERS") {
                        // Q855's `DELETEFOLDERS` (1874): the answer the pin
                        // discards, turned into a refusal by the `folder_answer`
                        // knob, into the transport failure the connector rethrows
                        // by the `folder_status` one, into a document the reader
                        // cannot parse by the `folder_body` one, and into a body
                        // the pin never reads at all by the `folder_chunked` one.
                        lock(&mock.timeline).push("METHOD=DELETEFOLDERS".to_owned());
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.folder_status))
                            .unwrap_or(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        let answer = *lock(&mock.folder_answer);
                        let injected = lock(&mock.folder_body).clone();
                        (
                            status,
                            injected.unwrap_or_else(|| result_reply(answer)),
                            *lock(&mock.folder_chunked),
                        )
                    } else if body.contains("METHOD=DELETEITEMS") {
                        // Q855's `DELETEITEMS` (1862), the same two roads. The
                        // answer is always `True` here: nothing reads it, and
                        // the refusal road is the folders leg's, which is the
                        // one whose answer can stop the job.
                        lock(&mock.timeline).push("METHOD=DELETEITEMS".to_owned());
                        let status =
                            axum::http::StatusCode::from_u16(*lock(&mock.item_delete_status))
                                .unwrap_or(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        (status, result_reply(true), false)
                    } else if body.contains("METHOD=UPDATEITEM") {
                        // Q912's write, `Scene.UpdateInventoryItem` 1141. The pin
                        // discards the answer and the connector's `UpdateItem`
                        // (448-485) catches nothing, so a refusal stores nothing
                        // and the next block runs, while either failure road
                        // leaves the method: the status one, and — since Q912
                        // FIX 2 — the body one, a 200 carrying a document the
                        // reader cannot parse.
                        lock(&mock.timeline).push("METHOD=UPDATEITEM".to_owned());
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.update_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let injected = lock(&mock.update_body).clone();
                        (
                            status,
                            injected.unwrap_or_else(|| result_reply(true)),
                            false,
                        )
                    } else if body.contains("METHOD=ADDITEM") {
                        // Q912's add, `Scene.AddInventoryItem` 614-672 behind
                        // `CreateNewInventoryItem` 1775. The answer decides the
                        // create-update or the alert at 1779-1785; the status and
                        // body knobs are the two roads to an exception, which
                        // Q912 FIX 2 keeps apart from that refusal instead of
                        // folding into it.
                        lock(&mock.timeline).push("METHOD=ADDITEM".to_owned());
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.add_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let injected = lock(&mock.add_body).clone();
                        // Q941: the rig's `refuseFirstAdd` counter. While it
                        // stands above zero the add answers false and the counter
                        // falls, which is 616's add refused with 652's still to
                        // come; at zero every add answers `add_answer` as before,
                        // so no case but `link-the-first-add-is-refused` moves.
                        let answer = {
                            let mut refusing = lock(&mock.refuse_first_add);
                            if *refusing > 0 {
                                *refusing -= 1;
                                false
                            } else {
                                *lock(&mock.add_answer)
                            }
                        };
                        (
                            status,
                            injected.unwrap_or_else(|| result_reply(answer)),
                            false,
                        )
                    } else if body.contains("METHOD=GETFOLDERFORTYPE") {
                        // 628-637's first fallback, the folder of the item's asset
                        // type. `None` answers the empty document 813's
                        // `folder is null` reads and the walk goes on to the root.
                        // The body knob is Q912 FIX 2's second half and answers
                        // what the pin's 198 cannot read.
                        lock(&mock.timeline).push("METHOD=GETFOLDERFORTYPE".to_owned());
                        let injected = lock(&mock.type_folder_body).clone();
                        (
                            axum::http::StatusCode::OK,
                            injected.unwrap_or_else(|| {
                                folder_reply_or_refusal(
                                    *lock(&mock.type_folder),
                                    DEFAULT_FOLDER_NAME,
                                )
                            }),
                            false,
                        )
                    } else if body.contains("METHOD=GETROOTFOLDER") {
                        // 638-650's second fallback, which
                        // `link-into-a-nil-folder` records and the link replay
                        // walks, and which the copy test below reaches by zeroing a
                        // recorded packet's folder. The body knob is the same one
                        // at the pin's 187.
                        lock(&mock.timeline).push("METHOD=GETROOTFOLDER".to_owned());
                        let injected = lock(&mock.root_folder_body).clone();
                        (
                            axum::http::StatusCode::OK,
                            injected.unwrap_or_else(|| {
                                folder_reply_or_refusal(
                                    *lock(&mock.root_folder),
                                    lock(&mock.root_folder_name)
                                        .as_deref()
                                        .unwrap_or(DEFAULT_FOLDER_NAME),
                                )
                            }),
                            false,
                        )
                    } else if body.contains("METHOD=GETFOLDER&") {
                        // Q941: 680's read, `ChangePlacement`'s one service call
                        // and the only one the pin catches — the connector's
                        // `GetFolder` (`XInventoryServicesConnector.cs`
                        // 630-647) wraps the read in a `try` and answers null on
                        // any exception. The trailing ampersand is what keeps the
                        // arm off 628-629's `GETFOLDERFORTYPE`, whose body
                        // carries the same prefix. `None` answers the empty
                        // document 813's `folder is null` reads, which is the
                        // pin's `parent is null` at 684 and 685's clause left
                        // off the alert.
                        lock(&mock.timeline).push("METHOD=GETFOLDER".to_owned());
                        let parent = lock(&mock.parent_folder).clone();
                        let (id, name) = match parent {
                            Some((id, name)) => (Some(id), name),
                            None => (None, String::new()),
                        };
                        (
                            axum::http::StatusCode::OK,
                            folder_reply_or_refusal(id, &name),
                            false,
                        )
                    } else {
                        // MOVEITEMS and anything else: the answer the pin
                        // discards, which the `move_answer` knob turns into the
                        // refusal the warning at 1692 reads and the
                        // `move_status` knob turns into the failure the
                        // connector rethrows.
                        lock(&mock.timeline).push("METHOD=MOVEITEMS".to_owned());
                        let status = axum::http::StatusCode::from_u16(*lock(&mock.move_status))
                            .unwrap_or(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                        // The injected body under the same status the
                        // connector accepts, so the road is a well-formed
                        // answer carrying a document the reader cannot parse
                        // and not a transport failure.
                        let injected = lock(&mock.move_body).clone();
                        let answer = *lock(&mock.move_answer);
                        (
                            status,
                            injected.unwrap_or_else(|| result_reply(answer)),
                            *lock(&mock.move_chunked),
                        )
                    };
                    serve_reply(status, reply, chunked)
                }
            })
        };
        let app = axum::Router::new().route("/xinventory", inventory);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        InventoryClient::new(&base, http).expect("the mock service has a uri")
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// Q912's two folder lookups' answer: the folder the knob names, or the
    /// refusal `folder_for_type` and `root_folder` fold into `Ok(None)` — which
    /// is the state 813's `folder is null` reads and the state that sends
    /// `add_inventory_item` on to the next lookup.
    fn folder_reply_or_refusal(folder: Option<Uuid>, name: &str) -> String {
        match folder {
            Some(id) => edit_folder_reply(id, name),
            None => result_reply(false),
        }
    }

    /// The name [`edit_folder_reply`] carries when a case does not name one:
    /// `EditFolderForType` (`tools/give-oracle/Program.cs` 2216-2220) takes the
    /// four-argument `InventoryFolderBase` constructor and the name is the asset
    /// type's own folder name, which for the object type every served case adds
    /// is `"objects"`. Q941's root overrides it with `EditRootFolder`'s `"root"`
    /// (2382-2386), the name 683 reads for the alert.
    const DEFAULT_FOLDER_NAME: &str = "objects";

    /// One folder answer, under the keys `build_folder` reads
    /// (`crates/ferroan-region/src/inventory.rs` 786-797). The `type="List"` is
    /// what makes it one: a child element carrying no list attribute is read as
    /// text by `read_children` (`crates/ferroan-http/src/xml.rs` 686-703), and
    /// `read_text` refuses the `<` that opens one. The shape is `give_drive`'s
    /// `folder_reply` (1117-1121) and the five fields `add_inventory_item` does
    /// not read are the ones the oracle's fake gave: `EditFolderForType`
    /// (`tools/give-oracle/Program.cs` 2216-2220) takes the four-argument
    /// `InventoryFolderBase` constructor, so `Type` and `Version` stay at their
    /// defaults and the name is the asset type's own folder name.
    fn edit_folder_reply(id: Uuid, name: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List"><ParentID>00000000-0000-0000-0000-000000000000</ParentID><Type>0</Type><Version>0</Version><Name>{name}</Name><Owner>{MOVER}</Owner><ID>{id}</ID></folder></ServerResponse>"#
        )
    }

    /// One served reply under the framing the case recorded. A `(status, String)`
    /// reply gets its `Content-Length` from axum, which is the recording's
    /// `length` framing; `Body::from_stream` hands hyper a body of unknown
    /// length, which HTTP/1.1 carries as chunked encoding and with no
    /// `Content-Length` at all, and that is the header `MakePostDicRequest`'s
    /// test at `XInventoryServicesConnector.cs` 838 looks for and does not find.
    /// The two framings therefore differ on the wire and not only in the knob,
    /// and a knob that stopped reaching the wire would leave the two runs in
    /// `a_chunked_move_reply_is_a_refusal_and_still_reads_the_rows_back`
    /// answering alike rather than passing quietly.
    fn serve_reply(
        status: axum::http::StatusCode,
        reply: String,
        chunked: bool,
    ) -> axum::response::Response {
        if !chunked {
            return (status, reply).into_response();
        }
        axum::response::Response::builder()
            .status(status)
            .body(axum::body::Body::from_stream(OneBody::new(reply)))
            .expect("a status the builder accepts")
    }

    /// A body that answers one chunk and then ends, so hyper writes chunked
    /// encoding and no `Content-Length`: what `Transfer-Encoding: chunked` looks
    /// like on the wire. The read-failure test in `object_in.rs` builds a stream
    /// by hand for the same reason — `Body::from_stream` wants a
    /// `futures_core::Stream`, and the `once` adapter lives in `futures-util`,
    /// which is not in this crate's graph.
    struct OneBody {
        left: Option<axum::body::Bytes>,
    }

    impl OneBody {
        fn new(reply: String) -> Self {
            Self {
                left: Some(axum::body::Bytes::from(reply.into_bytes())),
            }
        }
    }

    impl futures_core::Stream for OneBody {
        type Item = Result<axum::body::Bytes, std::io::Error>;

        fn poll_next(
            self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            match self.get_mut().left.take() {
                Some(chunk) => std::task::Poll::Ready(Some(Ok(chunk))),
                None => std::task::Poll::Ready(None),
            }
        }
    }

    /// The framing one recorded case was served under, which the responder writes
    /// and not merely records. Every case in `fixtures/inventory-move-reply`
    /// names one, so a case that did not would be a fixture this test cannot
    /// serve honestly.
    fn recorded_framing(name: &str, case: &serde_json::Value) -> bool {
        match case["injected_response"]["framing"].as_str() {
            Some("chunked") => true,
            Some("length") => false,
            other => panic!(
                "{name}: the case records the framing it was served under as {other:?}, and \
                 the responder writes `length` or `chunked`"
            ),
        }
    }

    /// The 24 bytes Q854's independent review posted at a healthy `MOVEITEMS`:
    /// a `ServerResponse` whose `RESULT` is opened and never closed. The
    /// reviewer's bytes, and the pin's fake answers a `bool` and writes none, so
    /// `fixtures/inventory-move-reply` is what pins them: that suite injects
    /// them into the unmodified `XInventoryServicesConnector` and records what
    /// it threw, and
    /// [`the_client_answers_what_the_pinned_connector_answered`] compares
    /// Ferroan's client to that recording. They are the shortest body that
    /// reaches `ScanXmlResponse` (`ServerUtils.cs` 460-493) and throws there at
    /// 477, because `ReadElementContentAsString` meets the end of the stream
    /// where `</RESULT>` should be. `ServerUtils.ParseXmlResponse(Stream)`
    /// (537-545) has no `catch`, so the throw leaves the connector, which
    /// rethrows at `Inventory/XInventoryServicesConnector.cs` 847.
    const MALFORMED_MOVE_REPLY: &str = "<ServerResponse><RESULT>";

    /// Q912 FIX 2's second half: the two folder lookups' answer when the service
    /// says success and names no folder — the review's own bytes, an HTTP 200
    /// under a declared length. `CheckReturn` (`XInventoryServicesConnector.cs`
    /// 132-146) reads it as true, and 187 and 198 then index the reply for a
    /// `folder` that is not there and throw `KeyNotFoundException`.
    ///
    /// It is **not** the document the pin's service answers when it has no folder
    /// of that type. `HandleGetFolderForType` (`XInventoryInConnector.cs`
    /// 296-310) and `HandleGetRootFolder` (280-294) insert `folder` only when the
    /// service answered one and build the reply from the dictionary they have, so
    /// an absent folder is a `<ServerResponse />` with no `RESULT` at all,
    /// `CheckReturn` reads it as false at 134 and the connector returns null. That
    /// is the empty answer [`folder_reply_or_refusal`]'s `None` gives and the one
    /// the walk on to the root reads.
    const SUCCESS_WITHOUT_FOLDER_REPLY: &str =
        "<?xml version=\"1.0\"?><ServerResponse><RESULT>True</RESULT></ServerResponse>";

    /// The other body Q854's independent review posted at a healthy
    /// `MOVEITEMS`: not a document the reader cannot parse but plain text where
    /// a document was owed. `&` opens an entity reference or a character
    /// reference and nothing else is character data, so the reader raises inside
    /// `ReadToFollowing` (`ServerUtils.cs` 541) and `ParseXmlResponse(Stream)`
    /// (537-545) has no `catch` to raise it into; 847 rethrows it and
    /// `Scene.MoveInventoryItem` leaves at 1691.
    /// `fixtures/inventory-move-reply`'s `move-bare-ampersand` records the
    /// pin's own `XmlException` for these bytes, and
    /// `fixtures/http`'s `xml-stream-bare-ampersand` records both overloads'
    /// reading of them.
    const BARE_AMPERSAND_REPLY: &str = "Missing IDLIST & DESTLIST";

    /// The third body Q854's independent review of `3a747819a8` posted at a
    /// healthy `MOVEITEMS`, and the one that reaches the reader's grammar
    /// rather than its character data: the review's paragraph, carrying an
    /// upper-case `&#X`, in front of the refusal `move-refused` records. The
    /// reader has `&#x` and not `&#X`, so it takes the `&#`, looks for a
    /// decimal digit, finds the `X` and raises inside `ReadToFollowing`
    /// (`ServerUtils.cs` 541) — the road `BARE_AMPERSAND_REPLY` takes, and by
    /// a rule of the grammar rather than by one of its strings. 847 rethrows
    /// it, `MoveItems` catches nothing and the scene leaves at 1691.
    ///
    /// The review served the paragraph in front of two `item` rows, and the
    /// pin throws on that body too — `fixtures/http`'s
    /// `xml-stream-uppercase-hex-ref-before-root` records both overloads'
    /// reading of the review's own bytes — but Ferroan refused it as well, and
    /// for a reason that is not the reference: its scan sends a child element
    /// that has child elements to `Cursor::read_text`, which refuses a `<`
    /// that opens neither `</` nor a CDATA section nor a comment, where the pin
    /// raises "ReadElementContentAs() methods cannot be called on an element
    /// that has child elements" at `ServerUtils.cs` 477. Measured on the
    /// unfixed tip, that body ended the job either way and this test passed
    /// without the fix. The paragraph is therefore paired with the refusal
    /// `move-refused` records, where it is the only thing in the body that can
    /// throw and the two cases differ in the paragraph alone. `fixtures/http`'s
    /// `xml-stream-lowercase-hex-ref-in-skipped-text` records the lower-case
    /// `&#x2014;` the review names as still valid.
    const UPPERCASE_HEX_REF_REPLY: &str = concat!(
        "<p>Inventory unavailable &#X2014; retry later</p>",
        "<ServerResponse><RESULT>False</RESULT></ServerResponse>"
    );

    /// The form fields of a posted body, in the order the encoder wrote them and
    /// decoded the way the service reads them. `build_query_string`
    /// writes a space as `+` and every other byte outside
    /// `!()-.*-_0-9A-Za-z` as `%HH` (`crates/ferroan-http/src/query.rs` 48-70),
    /// which is what the pin's `ServerUtils.BuildQueryString` does with
    /// `HttpUtility.UrlEncode`, so a name or a description reaches the wire
    /// encoded and [`url_decode`] — the port of `HttpUtility.UrlDecode` — reads it
    /// back. The list term's brackets go the same way: `IDLIST%5B%5D` is the key
    /// `IDLIST[]`, and `parse_query_string` strips the suffix after decoding
    /// (`crates/ferroan-http/src/query.rs` 241-255).
    ///
    /// A key written with no value is a field holding the empty string and not a
    /// field that is absent. `ServerUtils.BuildQueryString`
    /// (`Source/OpenSim.Server.Base/ServerUtils.cs` 397-410) appends the encoded
    /// key and writes `=` and the value only when the value is neither null nor
    /// empty, and `build_query_string`'s plain arm follows the same rule, so a
    /// link's `CreatorData` — `string.Empty` at `Scene.Inventory.cs` 1838 — goes
    /// over the wire as the bare key. Reading it back as absent would report the
    /// one field a link is expected to leave empty as a field the add never sent.
    fn form_fields(body: &str) -> Vec<(String, String)> {
        body.split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (url_decode(name), url_decode(value))
            })
            .collect()
    }

    fn values<'a>(fields: &'a [(String, String)], key: &str) -> Vec<&'a str> {
        fields
            .iter()
            .filter(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
            .collect()
    }

    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
            .expect("the give fixture parses")
    }

    /// One recorded move case, by the name the oracle gave it.
    fn recorded_move(name: &str) -> serde_json::Value {
        let fixture = fixture();
        fixture["moves"]
            .as_array()
            .expect("the fixture carries a moves array")
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("the fixture carries no move case named {name}"))
    }

    fn every_recorded_move() -> Vec<serde_json::Value> {
        fixture()["moves"]
            .as_array()
            .expect("the fixture carries a moves array")
            .clone()
    }

    fn fixture_uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's uuid {text}: {error}"))
    }

    /// The recorded rows one case's service held, in packet order.
    fn recorded_rows(case: &serde_json::Value) -> Vec<serde_json::Value> {
        case["expected"]["bulkUpdates"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no rows", name(case)))
            .clone()
    }

    fn name(case: &serde_json::Value) -> String {
        case["input"]["name"]
            .as_str()
            .expect("the case names itself")
            .to_owned()
    }

    /// The agent the recording's `moved` lines name as the principal, or `None`
    /// for a packet that carried no blocks: the pin's fake records one line per
    /// pair, so an empty list leaves no line and no principal to read.
    fn recorded_principal(case: &serde_json::Value) -> Option<Uuid> {
        let line = case["expected"]["moved"]
            .as_array()
            .and_then(|moved| moved.first())
            .and_then(serde_json::Value::as_str)?;
        Some(fixture_uuid(line.split(':').nth(1).unwrap_or_else(|| {
            panic!("{}: a moved line has no principal", name(case))
        })))
    }

    /// The job one recorded packet raised: the blocks in packet order, and the
    /// recording's own principal as the actor, as
    /// `LLClientView.HandleMoveInventoryItem` (10525-10545) and
    /// `Scene.MoveInventoryItem` (1686-1687) make it. A packet with no blocks
    /// leaves no principal in the recording, and the actor is then the rig's own
    /// mover — the agent the circuit holds, and the one every other case's lines
    /// name.
    fn job_from(case: &serde_json::Value) -> MoveJob {
        MoveJob {
            actor: recorded_principal(case).unwrap_or_else(|| fixture_uuid(MOVER)),
            items: case["input"]["items"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: the case carries no blocks", name(case)))
                .iter()
                .map(|block| MoveItem {
                    id: fixture_uuid(block["id"].as_str().expect("a block id")),
                    folder: fixture_uuid(block["folder"].as_str().expect("a block folder")),
                    name: block["name"].as_str().expect("a block name").to_owned(),
                })
                .collect(),
            // No place in the bound: these tests drive the service half and not
            // the frame's admission, and the frame is what reserves one. The
            // bound's own witness is
            // `crates/ferroan-scene/src/frame.rs`'s
            // `an_inventory_move_travels_from_the_queue_to_the_movers_viewer`.
            slot: MoveSlot::none(),
        }
    }

    /// Serve one recorded row to the mock's `GETITEM`, under the keys
    /// `build_item` reads (`crates/ferroan-region/src/inventory.rs` 648-676).
    /// The oracle seeds its store with each block already in the folder the
    /// packet asked for (`tools/give-oracle/Program.cs` 927-929, 951), because
    /// at the pin the service and not the scene writes the move, so the row's
    /// folder is the packet's `FolderID`.
    fn serve_row(mock: &MockMove, row: &serde_json::Value) {
        let text = |key: &str| {
            row[key]
                .as_str()
                .unwrap_or_else(|| panic!("the recorded row's {key} is text"))
                .to_owned()
        };
        let body = format!(
            "<AssetID>{asset}</AssetID><AssetType>{asset_type}</AssetType><BasePermissions>{base}</BasePermissions><CreationDate>{date}</CreationDate><CreatorId>{creator}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{owner_mask}</CurrentPermissions><Description>{description}</Description><EveryOnePermissions>{everyone}</EveryOnePermissions><Flags>{flags}</Flags><Folder>{folder}</Folder><GroupID>{group}</GroupID><GroupOwned>{group_owned}</GroupOwned><GroupPermissions>{group_mask}</GroupPermissions><ID>{id}</ID><InvType>{inv_type}</InvType><Name>{name}</Name><NextPermissions>{next}</NextPermissions><Owner>{owner}</Owner><SalePrice>{sale_price}</SalePrice><SaleType>{sale_type}</SaleType>",
            asset = text("asset_id"),
            asset_type = row["asset_type"].as_i64().unwrap(),
            base = row["base_mask"].as_u64().unwrap(),
            date = row["creation_date"].as_i64().unwrap(),
            creator = text("creator_id"),
            owner_mask = row["owner_mask"].as_u64().unwrap(),
            description = text("description"),
            everyone = row["everyone_mask"].as_u64().unwrap(),
            flags = row["flags"].as_u64().unwrap(),
            folder = text("folder"),
            group = text("group_id"),
            group_owned = if row["group_owned"].as_bool().unwrap() {
                "True"
            } else {
                "False"
            },
            group_mask = row["group_mask"].as_u64().unwrap(),
            id = text("item_id"),
            inv_type = row["inv_type"].as_i64().unwrap(),
            name = text("name"),
            next = row["next_mask"].as_u64().unwrap(),
            owner = text("owner"),
            sale_price = row["sale_price"].as_i64().unwrap(),
            sale_type = row["sale_type"].as_i64().unwrap(),
        );
        lock(&mock.items).insert(
            fixture_uuid(&text("item_id")),
            format!(
                r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{body}</item></ServerResponse>"#
            ),
        );
    }

    /// The folder every Q912 edit row sits in: `EditFolderA`
    /// (`tools/give-oracle/Program.cs` 827), which `EditItem` (2277) stamps on
    /// the row whatever folder a packet asked for, and which the recorded
    /// `expected.stored` rows carry as their `folder`.
    const EDIT_FOLDER_A: &str = "00000000-0000-4000-8000-0000000000c0";

    /// Serve one recorded edit row to the mock's `GETITEM`, under the keys
    /// `build_item` reads (`crates/ferroan-region/src/inventory.rs` 800-829).
    /// The row is `tools/give-oracle/Program.cs`'s `EditRow` in its JSON
    /// spelling, so its keys are camelCase and not the connector's, and this is
    /// the one place the two spellings meet; [`serve_row`] above is the give's
    /// own and reads the wire names the move cases carry.
    ///
    /// Two fields the row does not carry are the oracle's constants and are
    /// written here: the folder above, and `GroupOwned`, which `EditItem` (2293)
    /// sets false whatever the row says. The strings are the fixture's own and
    /// none carries a character XML would have to escape — `&`, `<` and `"`
    /// appear in no recorded name, description or creator data — so no escaping
    /// is written here, and a fixture that grew one would fail to parse rather
    /// than parse wrong.
    fn serve_edit_row(mock: &MockMove, row: &serde_json::Value) {
        let text = |key: &str| {
            row[key]
                .as_str()
                .unwrap_or_else(|| panic!("the recorded edit row's {key} is text"))
                .to_owned()
        };
        let number = |key: &str| {
            row[key]
                .as_i64()
                .unwrap_or_else(|| panic!("the recorded edit row's {key} is a number"))
        };
        let body = format!(
            "<AssetID>{asset}</AssetID><AssetType>{asset_type}</AssetType><BasePermissions>{base}</BasePermissions><CreationDate>{date}</CreationDate><CreatorId>{creator}</CreatorId><CreatorData>{creator_data}</CreatorData><CurrentPermissions>{owner_mask}</CurrentPermissions><Description>{description}</Description><EveryOnePermissions>{everyone}</EveryOnePermissions><ExperienceID>{experience}</ExperienceID><Flags>{flags}</Flags><Folder>{folder}</Folder><GroupID>{group}</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>{group_mask}</GroupPermissions><ID>{id}</ID><InvType>{inv_type}</InvType><Name>{name}</Name><NextPermissions>{next}</NextPermissions><Owner>{owner}</Owner><SalePrice>{sale_price}</SalePrice><SaleType>{sale_type}</SaleType>",
            asset = text("assetId"),
            asset_type = number("assetType"),
            base = number("basePermissions"),
            date = number("creationDate"),
            creator = text("creatorId"),
            creator_data = text("creatorData"),
            owner_mask = number("currentPermissions"),
            description = text("description"),
            everyone = number("everyOnePermissions"),
            experience = text("experienceId"),
            flags = number("flags"),
            folder = EDIT_FOLDER_A,
            group = text("groupId"),
            group_mask = number("groupPermissions"),
            id = text("itemId"),
            inv_type = number("invType"),
            name = text("name"),
            next = number("nextPermissions"),
            owner = text("owner"),
            sale_price = number("salePrice"),
            sale_type = number("saleType"),
        );
        lock(&mock.items).insert(
            fixture_uuid(&text("itemId")),
            format!(
                r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{body}</item></ServerResponse>"#
            ),
        );
    }

    /// Serve every row the recording says the service held, minus the ids the
    /// case made missing.
    fn serve_case(mock: &MockMove, case: &serde_json::Value) {
        let missing: Vec<Uuid> = case["input"]["missing"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no missing list", name(case)))
            .iter()
            .map(|id| fixture_uuid(id.as_str().expect("a missing id")))
            .collect();
        for row in recorded_rows(case) {
            if missing.contains(
                &row["item_id"]
                    .as_str()
                    .map(fixture_uuid)
                    .unwrap_or_else(Uuid::nil),
            ) {
                continue;
            }
            serve_row(mock, &row);
        }
    }

    /// One read-back, field by field, against the row the recording says the
    /// service held. The row is the oracle's `DescribeFolderItem`
    /// (`tools/give-oracle/Program.cs` 1342), which carries every field
    /// [`GiveCopy`] holds but the creator data, which the read-back's XML
    /// element does not carry either.
    fn assert_row(copy: &GiveCopy, recorded: &serde_json::Value) {
        let text = |key: &str| {
            recorded[key]
                .as_str()
                .unwrap_or_else(|| panic!("the recorded row's {key} is text"))
        };
        let number = |key: &str| {
            recorded[key]
                .as_i64()
                .unwrap_or_else(|| panic!("the recorded row's {key} is a number"))
        };
        assert_eq!(copy.id, fixture_uuid(text("item_id")), "the id");
        assert_eq!(copy.owner, fixture_uuid(text("owner")), "the owner");
        assert_eq!(copy.asset_id, fixture_uuid(text("asset_id")), "the asset");
        assert_eq!(copy.name, text("name"), "the name");
        assert_eq!(copy.description, text("description"), "the description");
        assert_eq!(
            copy.asset_type,
            number("asset_type") as i32,
            "the asset type"
        );
        assert_eq!(copy.inv_type, number("inv_type") as i32, "the inv type");
        assert_eq!(copy.folder, fixture_uuid(text("folder")), "the folder");
        assert_eq!(copy.flags, number("flags") as u32, "the flags");
        assert_eq!(copy.creator_id, text("creator_id"), "the creator");
        assert_eq!(copy.creator_data, "", "the creator data");
        assert_eq!(
            copy.base_permissions,
            number("base_mask") as u32,
            "the base mask"
        );
        assert_eq!(
            copy.current_permissions,
            number("owner_mask") as u32,
            "the current mask"
        );
        assert_eq!(
            copy.next_permissions,
            number("next_mask") as u32,
            "the next mask"
        );
        assert_eq!(
            copy.everyone_permissions,
            number("everyone_mask") as u32,
            "the everyone mask"
        );
        assert_eq!(
            copy.group_permissions,
            number("group_mask") as u32,
            "the group mask"
        );
        assert_eq!(copy.group_id, fixture_uuid(text("group_id")), "the group");
        assert_eq!(
            copy.group_owned,
            recorded["group_owned"].as_bool().unwrap(),
            "the group-owned flag"
        );
        assert_eq!(
            copy.sale_price,
            number("sale_price") as i32,
            "the sale price"
        );
        assert_eq!(copy.sale_type, number("sale_type") as u8, "the sale type");
        assert_eq!(
            copy.creation_date,
            number("creation_date") as i32,
            "the creation date"
        );
    }

    /// The recording's own `calls` for one case, in full and in the terms the
    /// worker acts in: `METHOD=MOVEITEMS` and `METHOD=GETITEM` for the two
    /// service calls, and `bulkUpdate` for every row the pin sent to the mover,
    /// kept in the position `Scene.MoveInventoryItem` (`Scene.Inventory.cs`
    /// 1694-1699) sent it in — read a block, send the row that came back, then
    /// read the next. A name outside the three fails the test rather than
    /// slipping past the comparison.
    ///
    /// The comparison this feeds does not narrow the recording away to the two
    /// service methods: the mover's own sends answer through the frame and not
    /// through the mock, but they sit *between* the read-backs, so dropping them
    /// would leave the one comparison that reaches the pin's "one send per row
    /// that came back" carrying no send at all. The worker's own sends go onto
    /// the mock's timeline as they are delivered — [`replay`]'s sink for the
    /// service half, and the real frame's for the end-to-end test — so both
    /// kinds sit in one list in the order they happened.
    fn recorded_calls(case: &serde_json::Value) -> Vec<String> {
        case["expected"]["calls"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: the case carries no calls", name(case)))
            .iter()
            .map(|call| {
                let call = call
                    .as_str()
                    .unwrap_or_else(|| panic!("{}: a recorded call is not text", name(case)));
                match call {
                    "moveItems" => "METHOD=MOVEITEMS".to_owned(),
                    "getItem" => "METHOD=GETITEM".to_owned(),
                    "bulkUpdate" => "bulkUpdate".to_owned(),
                    other => panic!(
                        "{}: the recording carries the call {other}, which is neither a service method nor the mover's own send",
                        name(case)
                    ),
                }
            })
            .collect()
    }

    /// The timeline with every id taken off: the recording's own terms.
    fn served(mock: &MockMove) -> Vec<String> {
        mock.timeline()
            .iter()
            .map(|entry| entry.split(':').next().unwrap_or(entry).to_owned())
            .collect()
    }

    /// The mock's timeline split into the two sequences that each happened on one
    /// thread, and so can each be compared with what happened: the service calls
    /// in the worker's order, and the deliveries in the order the worker posted
    /// them and the frame's thread applied them in. The ids stay on the delivery
    /// side, because which row arrived is the point there.
    fn sequences(mock: &MockMove) -> (Vec<String>, Vec<String>) {
        let entries = mock.timeline();
        let calls = entries
            .iter()
            .filter(|entry| !entry.starts_with("bulkUpdate:"))
            .map(|entry| entry.split(':').next().unwrap_or(entry).to_owned())
            .collect();
        let delivered = entries
            .iter()
            .filter_map(|entry| entry.strip_prefix("bulkUpdate:").map(str::to_owned))
            .collect();
        (calls, delivered)
    }

    /// Run one recorded packet through the worker's service half, with a sink
    /// that pushes every row the worker delivers onto the mock's own timeline.
    /// The rows come back too, for the field assertions.
    async fn replay(
        case: &serde_json::Value,
        mock: &MockMove,
        client: &InventoryClient,
    ) -> Vec<GiveCopy> {
        let delivered: Arc<Mutex<Vec<GiveCopy>>> = Arc::new(Mutex::new(Vec::new()));
        perform_move(&job_from(case), client, &mut |copy| {
            lock(&delivered).push(copy.clone());
            // Where 1696 put the send: between this block's read-back and the
            // next block's.
            lock(&mock.timeline).push(format!("bulkUpdate:{}", copy.id));
        })
        .await;
        lock(&delivered).clone()
    }

    /// The worker's own sequence against the C# recording's, entry by entry.
    ///
    /// Both sides of the comparison are what happened and not what a test
    /// rebuilt afterwards: the mock pushes each request as it serves it, and
    /// the sink pushes each row as the worker delivers it, onto one list. A
    /// worker that gathered the rows and posted them together leaves every
    /// `bulkUpdate` after every `GETITEM`, and the second assertion is what
    /// says so — each row's send sits immediately after the read-back that
    /// brought it, which is `Scene.Inventory.cs` 1694-1699's own order and the
    /// order `fixtures/give/cases.json`'s `move-two-items` recorded.
    fn assert_timeline_matches(case: &serde_json::Value, mock: &MockMove) {
        assert_eq!(
            served(mock),
            recorded_calls(case),
            "{}: the worker's calls and sends, in the recording's own order",
            name(case)
        );
        let entries = mock.timeline();
        for (index, entry) in entries.iter().enumerate() {
            let Some(id) = entry.strip_prefix("bulkUpdate:") else {
                continue;
            };
            assert_eq!(
                index.checked_sub(1).and_then(|at| entries.get(at)),
                Some(&format!("METHOD=GETITEM:{id}")),
                "{}: the row for {id} was not sent where 1696 sent it, immediately after the read-back that brought it; the timeline is {entries:?}",
                name(case)
            );
        }
    }

    /// The uuid an element names under `key`, or `None` when it names none. Read
    /// back out of the packet the frame built and not out of the row the worker
    /// said it was sending.
    fn element_uuid(element: &str, key: &str) -> Option<Uuid> {
        let marker = format!("<key>{key}</key><uuid>");
        let at = element.find(&marker)?;
        Uuid::parse_str(element.get(at + marker.len()..at + marker.len() + 36)?).ok()
    }

    /// Wait for the mover's queue to hold at least `count` elements. The frame
    /// runs on its own thread, so the wait is on the queue and not on a log
    /// line, and it gives up rather than hanging a test run.
    async fn wait_for_queued(
        queued: &Mutex<Vec<(Uuid, String)>>,
        count: usize,
    ) -> Vec<(Uuid, String)> {
        for _ in 0..500 {
            if lock(queued).len() >= count {
                return lock(queued).clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "the mover's queue never held {count} element(s) and held {}",
            lock(queued).len()
        );
    }

    /// Wait for one entry to reach the mock's timeline, for the same reason.
    async fn wait_for_entry(mock: &MockMove, entry: &str) {
        for _ in 0..500 {
            if mock.timeline().iter().any(|held| held == entry) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "the mock never served {entry}; its timeline is {:?}",
            mock.timeline()
        );
    }

    /// `Scene.MoveInventoryItem` 1691, 1694-1699: one `MoveItems` for the whole
    /// list, then one `GetItem` per block in packet order, and one send per row
    /// that came back, in the position the pin sent it in.
    #[tokio::test]
    async fn a_recorded_move_makes_one_move_call_then_one_read_back_per_block() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        assert_timeline_matches(&case, &mock);
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), rows.len());
        for (copy, row) in updates.iter().zip(&rows) {
            assert_row(copy, row);
        }
    }

    /// 1691 and `XInventoryServicesConnector.MoveItems` 487-514: the principal
    /// is the mover's, the two lists are parallel and in packet order, and the
    /// name the packet carried is not in the request at all — the connector
    /// reads only `item.ID` and `item.Folder` off each `InventoryItemBase`.
    #[tokio::test]
    async fn the_move_call_names_the_mover_and_the_packets_pairs_in_order() {
        let case = recorded_move("move-two-items");
        let job = job_from(&case);
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        perform_move(&job, &client, &mut |_| {}).await;
        let bodies = mock.bodies();
        let fields = form_fields(&bodies[0]);
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "the first call is the move: {}",
            bodies[0]
        );
        assert_eq!(
            values(&fields, "PRINCIPAL"),
            [MOVER],
            "the principal is the circuit's agent"
        );
        let ids: Vec<Uuid> = case["input"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| fixture_uuid(block["id"].as_str().unwrap()))
            .collect();
        let folders: Vec<Uuid> = case["input"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| fixture_uuid(block["folder"].as_str().unwrap()))
            .collect();
        assert_eq!(
            values(&fields, "IDLIST[]"),
            ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "the moved ids, in packet order"
        );
        assert_eq!(
            values(&fields, "DESTLIST[]"),
            folders.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "the destination folders, in packet order"
        );
        for block in case["input"]["items"].as_array().unwrap() {
            let carried = block["name"].as_str().unwrap();
            assert!(
                !bodies[0].contains(carried),
                "the packet's name {carried} reached the service"
            );
        }
    }

    /// The principal is the mover's in every recorded case, and the rig's own
    /// agent: nothing in a move packet names an agent the scene acts on, so a
    /// worker that took one from the packet could not produce these lines.
    #[test]
    fn the_principal_is_the_movers_and_never_one_the_packet_named() {
        for case in every_recorded_move() {
            let what = name(&case);
            let moved = case["expected"]["moved"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries no moves"));
            let blocks = case["input"]["items"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: the case carries no blocks"));
            assert_eq!(moved.len(), blocks.len(), "{what}: one line per block");
            for (line, block) in moved.iter().zip(blocks) {
                let line = line
                    .as_str()
                    .unwrap_or_else(|| panic!("{what}: a move line is text"));
                let mut parts = line.split(':');
                assert_eq!(parts.next(), Some("moveItems"), "{what}: the call");
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(MOVER)),
                    "{what}: the principal"
                );
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(block["id"].as_str().unwrap())),
                    "{what}: the moved item"
                );
                assert_eq!(
                    parts.next().map(fixture_uuid),
                    Some(fixture_uuid(block["folder"].as_str().unwrap())),
                    "{what}: the destination"
                );
                assert!(parts.next().is_none(), "{what}: a move line has four terms");
            }
        }
    }

    /// 1696-1698: `if (n is not null) remoteClient.SendBulkUpdateInventory(n)`.
    /// A block the service has nothing for is read, answers null and sends
    /// nothing — and the read-back still happens, so the call order carries it.
    #[tokio::test]
    async fn a_block_the_service_has_no_row_for_sends_nothing() {
        let case = recorded_move("move-missing-row");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        assert_timeline_matches(&case, &mock);
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), 1, "the one row the service held");
        assert_eq!(updates.len(), rows.len());
        assert_row(&updates[0], &rows[0]);
        assert_eq!(
            updates[0].id,
            fixture_uuid(rows[0]["item_id"].as_str().unwrap()),
            "the surviving row is the first block's"
        );
    }

    /// 1691-1694: the answer is discarded but the read-backs run whatever it
    /// said, so a refused move still answers with the rows the service holds.
    /// Ferroan logs the refusal under its own name and does the same.
    #[tokio::test]
    async fn a_refused_move_still_reads_the_rows_back() {
        let case = recorded_move("move-refused");
        assert!(case["input"]["moveRefused"].as_bool().unwrap());
        let mock = MockMove::new();
        *lock(&mock.move_answer) = false;
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        assert_timeline_matches(&case, &mock);
        let rows = recorded_rows(&case);
        assert_eq!(updates.len(), rows.len(), "both rows come back");
        for (copy, row) in updates.iter().zip(&rows) {
            assert_row(copy, row);
        }
    }

    /// The divergence, recorded: the pin raises the event with an empty list and
    /// `MoveItems` still runs, sending an idless `MOVEITEMS` that can move
    /// nothing and answers whatever the service answers an idless request, with
    /// the warning at 1692 the only observable. Ferroan skips the call, so the
    /// store and the mover see the same nothing and one request and one warning
    /// line fewer are spent (`inventory_ops_drive`'s module docs,
    /// `docs/found/Q854.md`).
    #[tokio::test]
    async fn a_packet_with_no_blocks_makes_no_call() {
        let case = recorded_move("move-no-blocks");
        assert!(case["input"]["items"].as_array().unwrap().is_empty());
        // The pin does make the call, and the recording says so: one
        // `moveItems` and nothing else. It records no `moved` line either, the
        // fake adding one per pair.
        assert!(case["expected"]["moved"].as_array().unwrap().is_empty());
        assert_eq!(recorded_calls(&case), ["METHOD=MOVEITEMS"]);
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let client = mock_service(mock.clone()).await;
        let job = job_from(&case);
        assert!(job.items.is_empty());
        perform_move(&job, &client, &mut |_| {}).await;
        assert!(mock.bodies().is_empty(), "Ferroan spends no request here");
        assert!(mock.timeline().is_empty(), "and the mover is told nothing");
    }

    /// The connector catches its own request exceptions in `GetItem` (536-561)
    /// and answers null, so an outage reads as a missing item: the pin skips the
    /// block and sends nothing for it. Ferroan's client answers `Err` and the
    /// worker logs and skips the block the same way, and still reads the rest
    /// (`docs/found/Q665.md`).
    #[tokio::test]
    async fn a_read_back_that_fails_sends_nothing_for_that_block() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        *lock(&mock.item_status) = 500;
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        // The recording is the served road and this test drives the outage the
        // pin's connector catches and answers null with, so the recording's two
        // sends are not this worker's to make. They come out of the comparison
        // with the reason stated here and not silently, and `updates` below is
        // what says the worker sent nothing for either read-back.
        let outage: Vec<String> = recorded_calls(&case)
            .into_iter()
            .filter(|call| call != "bulkUpdate")
            .collect();
        assert_eq!(
            served(&mock),
            outage,
            "both read-backs still run on the outage road"
        );
        assert!(updates.is_empty(), "no row came back, so nothing is sent");
    }

    /// Q854's independent review, the finding "a failed move still reads back":
    /// `XInventoryServicesConnector.MoveItems` (487-514) catches nothing, so an
    /// HTTP failure reaches `Scene.MoveInventoryItem` as an exception and 1691
    /// exits before the read-backs at 1694 — no row is read and nothing is
    /// sent. A worker that logged the error and fell through read the rows back
    /// and told the mover about a move that never reached the service.
    #[tokio::test]
    async fn a_move_request_that_fails_ends_the_job_before_any_read_back() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        // The rows are served, so the only thing that stops the read-backs is
        // the move call's own failure.
        *lock(&mock.move_status) = 503;
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "the one request the pin also makes, and no read-back after it: {bodies:?}"
        );
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "and that request is the move: {}",
            bodies[0]
        );
        assert!(
            updates.is_empty(),
            "no row is read back, so nothing is sent"
        );
        assert_eq!(
            served(&mock),
            ["METHOD=MOVEITEMS"],
            "the job ended at 1691, before 1694"
        );
    }

    /// Q854's independent review, the finding "a malformed move reply still
    /// produces viewer updates" — the road beside the 503 above and the valid
    /// `False` in [`a_refused_move_still_reads_the_rows_back`]. `fixtures/give`
    /// cannot carry it, because the pin's fake answers a `bool` and writes no
    /// bytes; `fixtures/inventory-move-reply` does, and an assertion below ties
    /// these bytes to the body that suite injected into the pin's own connector
    /// and recorded throwing.
    ///
    /// `XInventoryServicesConnector.MakePostDicRequest` (791) reads its reply
    /// through `ServerUtils.ParseXmlResponse(Stream)` (`ServerUtils.cs`
    /// 537-545), which has no `catch`, so [`MALFORMED_MOVE_REPLY`] throws at
    /// 477 inside `ScanXmlResponse` and the connector rethrows at 847. `Scene.
    /// MoveInventoryItem` has nothing around 1691, so the read-backs at 1694
    /// never run and nothing is sent.
    ///
    /// Ferroan's `parse_xml_response` ports the *string* overload (509-526),
    /// which catches and answers an empty map, and `check_return` reads an
    /// empty map as `False` — so the worker took the refusal road at 1692 and
    /// then read both rows back and sent them, telling the mover a move had
    /// landed for a service that never answered. `move_items` now decodes
    /// through `parse_xml_response_stream`, and the job ends here as the 503
    /// road does. The refusal road is the one this must not break: a *valid*
    /// `False` still reads both rows back, and that test is unchanged.
    #[tokio::test]
    async fn a_malformed_move_reply_ends_the_job_before_any_read_back() {
        assert_eq!(
            injected_body(&pinned_move_replies(), "move-truncated"),
            MALFORMED_MOVE_REPLY,
            "the body below is the one the pin's own connector answered; a drift \
             would leave this test proving bytes no recording names"
        );
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        // Both rows are in the store, so a worker that went on to read them
        // back would have delivered two: the assertions below are not passing
        // on a service that had nothing to give.
        assert_eq!(lock(&mock.items).len(), 2, "both rows were served-able");
        *lock(&mock.move_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "the one request the pin also makes, and no read-back after it: {bodies:?}"
        );
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "and that request is the move: {}",
            bodies[0]
        );
        assert!(
            updates.is_empty(),
            "no row is read back, so nothing is sent to the mover"
        );
        assert_eq!(
            served(&mock),
            ["METHOD=MOVEITEMS"],
            "the job ended at 1691, before 1694"
        );
    }

    /// Q854's independent review, its first finding: a service that answers a
    /// plain-text error where a document was owed, and the mover is told the move
    /// landed anyway. [`BARE_AMPERSAND_REPLY`] is the reviewer's body and
    /// `fixtures/inventory-move-reply`'s `move-bare-ampersand` records what the
    /// pin's own connector made of it — an `XmlException` out of
    /// `ReadToFollowing` (`ServerUtils.cs` 541), rethrown at 847 — so
    /// `Scene.MoveInventoryItem` leaves at 1691 and the read-backs at 1694 never
    /// run.
    ///
    /// Ferroan's scan read the `&` past as ordinary text, reached the end of the
    /// body, answered the empty map and read that as [`check_return`]'s false — a
    /// refusal, which is the road the warning at 1692 costs nothing on — and then
    /// delivered both rows for a move that never reached the service. The scan
    /// now refuses the byte where the reader refuses it, so the move fails as the
    /// 503 road above does and the job ends before 1694.
    #[tokio::test]
    async fn a_bare_ampersand_move_reply_ends_the_job_before_any_read_back() {
        assert_eq!(
            injected_body(&pinned_move_replies(), "move-bare-ampersand"),
            BARE_AMPERSAND_REPLY,
            "the body below is the one the pin's own connector threw on; a drift \
             would leave this test proving bytes no recording names"
        );
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        // Both rows are in the store, so a worker that went on to read them
        // back would have delivered two: the assertions below are not passing on
        // a service that had nothing to give.
        assert_eq!(lock(&mock.items).len(), 2, "both rows were served-able");
        *lock(&mock.move_body) = Some(BARE_AMPERSAND_REPLY.to_owned());
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "the one request the pin also makes, and no read-back after it: {bodies:?}"
        );
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "and that request is the move: {}",
            bodies[0]
        );
        assert!(
            updates.is_empty(),
            "no row is read back, so nothing is sent to the mover"
        );
        assert_eq!(
            served(&mock),
            ["METHOD=MOVEITEMS"],
            "the job ended at 1691, before 1694"
        );
    }

    /// Q854's independent review of `3a747819a8`, its one FIX: a character
    /// reference whose syntax the reader does not have, served at a healthy move
    /// with both rows in the store behind it. `UPPERCASE_HEX_REF_REPLY` is the
    /// review's paragraph over the refusal `move-refused` records, and
    /// `fixtures/inventory-move-reply`'s `move-uppercase-hex-ref` records what
    /// the pin's own connector made of it — an `XmlException` out of
    /// `ReadToFollowing` (`ServerUtils.cs` 541), rethrown at 847 — so the job
    /// ends where the pin's does and neither row is read back.
    ///
    /// Before the fix the scan read the `&#X` past as a reference it resolved,
    /// took the refusal behind the paragraph for the service's answer and went on
    /// to the read-backs at 1694, so the mover was told of two rows for a move
    /// the service had thrown on. The reference is refused now, and refused in
    /// the reader and not in the scan alone: `fixtures/http`'s
    /// `xml-stream-uppercase-hex-ref-in-element-text` records the same spelling
    /// inside the element the pin reads, where `ReadElementContentAsString` (477)
    /// meets it, and `xml-stream-lowercase-hex-ref-in-skipped-text` records the
    /// lower-case `&#x2014;` the review names as still valid, which must keep
    /// reading past.
    #[tokio::test]
    async fn an_uppercase_hex_character_reference_ends_the_job_before_any_read_back() {
        assert_eq!(
            injected_body(&pinned_move_replies(), "move-uppercase-hex-ref"),
            UPPERCASE_HEX_REF_REPLY,
            "the body below is the one the pin's own connector threw on; a drift \
             would leave this test proving bytes no recording names"
        );
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        // Both rows are in the store, so a worker that went on to read them
        // back would have delivered two: the assertions below are not passing on
        // a service that had nothing to give.
        assert_eq!(lock(&mock.items).len(), 2, "both rows were served-able");
        *lock(&mock.move_body) = Some(UPPERCASE_HEX_REF_REPLY.to_owned());
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            1,
            "the one request the pin also makes, and no read-back after it: {bodies:?}"
        );
        assert!(
            bodies[0].starts_with("METHOD=MOVEITEMS"),
            "and that request is the move: {}",
            bodies[0]
        );
        assert!(
            updates.is_empty(),
            "no row is read back, so nothing is sent to the mover"
        );
        assert_eq!(
            served(&mock),
            ["METHOD=MOVEITEMS"],
            "the job ended at 1691, before 1694"
        );
    }

    /// Q854's independent review, its second finding, and the pair that names it:
    /// the same twenty-four bytes under two framings with both rows in the store.
    /// `MakePostDicRequest` tests `Content-Length` at 838 before it hands the
    /// body to either `ParseXmlResponse` overload and answers the empty
    /// dictionary at 862 when the header is absent, so the pin's `MoveItems`
    /// returns [`check_return`]'s false without throwing, the warning at 1692 is
    /// the only thing the false costs, and the read-backs at 1694 run whatever it
    /// said. Under a length the same body is the document `move-truncated`
    /// records: the reader throws at 477, 847 rethrows it, and 1691 exits.
    ///
    /// Ferroan read and strictly decoded every body whatever the framing, so both
    /// runs ended the job and the mover was told nothing about a move the service
    /// had answered — the chunked run lost both viewer updates to a header the
    /// pin never reads. The length check now sits where the pin's does, and the
    /// two runs below differ only in the framing the responder writes, so a
    /// framing that stopped reaching the wire reddens one half or the other
    /// rather than passing quietly.
    #[tokio::test]
    async fn a_chunked_move_reply_is_a_refusal_and_still_reads_the_rows_back() {
        assert_eq!(
            injected_body(&pinned_move_replies(), "move-truncated-chunked"),
            MALFORMED_MOVE_REPLY,
            "the chunked case carries `move-truncated`'s own body, so the two \
             runs below differ in the framing and not in the bytes"
        );
        let case = recorded_move("move-two-items");
        let blocks: Vec<Uuid> = job_from(&case).items.iter().map(|item| item.id).collect();
        assert_eq!(blocks.len(), 2, "the case moves two blocks");
        // The ids the worker read back, in the packet order the case moved them
        // in: `sequences`' delivery side, which carries the id and nothing else.
        let wanted: Vec<String> = blocks.iter().map(Uuid::to_string).collect();

        // Chunked: no `Content-Length`, so 838's test fails, the body is never
        // read, and the refusal the empty dictionary answers costs the mover
        // nothing but the warning.
        let mock = MockMove::new();
        serve_case(&mock, &case);
        assert_eq!(lock(&mock.items).len(), 2, "both rows were served-able");
        *lock(&mock.move_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        *lock(&mock.move_chunked) = true;
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        let (calls, delivered) = sequences(&mock);
        assert_eq!(
            calls,
            ["METHOD=MOVEITEMS", "METHOD=GETITEM", "METHOD=GETITEM"],
            "1691 answers a refusal and 1694 still reads one row per block"
        );
        assert_eq!(
            delivered, wanted,
            "each row delivered in the order the worker read them back"
        );
        assert_eq!(
            updates.iter().map(|copy| copy.id).collect::<Vec<Uuid>>(),
            blocks,
            "and both rows reached the mover"
        );

        // The same bytes under a length: the reader throws, so the job ends at
        // 1691 and nothing is sent.
        let mock = MockMove::new();
        serve_case(&mock, &case);
        assert_eq!(lock(&mock.items).len(), 2, "both rows were served-able");
        *lock(&mock.move_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        *lock(&mock.move_chunked) = false;
        let client = mock_service(mock.clone()).await;
        let updates = replay(&case, &mock, &client).await;
        assert_eq!(
            served(&mock),
            ["METHOD=MOVEITEMS"],
            "and with a length the same body is the document that throws"
        );
        assert!(
            updates.is_empty(),
            "no row is read back, so nothing is sent to the mover"
        );
    }

    /// Every case `fixtures/inventory-move-reply` recorded, by the name the
    /// suite gave it and in the manifest's order. `cargo xtask http
    /// move-reply-generate` runs the unmodified
    /// `XInventoryServicesConnector` over a loopback responder that injects one
    /// reply at status 200 and records what the method returned or threw, so
    /// what each case holds is the pin's own answer and not a restatement of
    /// one.
    fn pinned_move_replies() -> Vec<(String, serde_json::Value)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/inventory-move-reply");
        let manifest = std::fs::read_to_string(root.join("manifest.txt"))
            .unwrap_or_else(|error| panic!("the move-reply fixture is committed: {error}"));
        manifest
            .lines()
            .filter(|line| {
                !line.is_empty()
                    && !line.starts_with("format ")
                    && !line.starts_with("revision ")
                    && !line.starts_with("source ")
            })
            .map(|name| {
                let path = root.join(format!("{name}.json"));
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{name} is committed: {error}"));
                let case: serde_json::Value = serde_json::from_str(&text)
                    .unwrap_or_else(|error| panic!("{name} parses: {error}"));
                (name.to_owned(), case)
            })
            .collect()
    }

    /// The body the responder injected for one named case.
    fn injected_body(cases: &[(String, serde_json::Value)], name: &str) -> String {
        cases
            .iter()
            .find(|(case, _)| case == name)
            .unwrap_or_else(|| panic!("the fixture carries no case named {name}"))
            .1["injected_response"]["body"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: the case records an injected body"))
            .to_owned()
    }

    /// Q854's FIX measured against the pin's own connector and not against the
    /// review's prose: for every reply `fixtures/inventory-move-reply` records,
    /// Ferroan's client answers what `XInventoryServicesConnector` answered for
    /// the same bytes at the same status under the same framing, and posts the
    /// body the pin's posted.
    ///
    /// The five `MoveItems` cases are the finding's roads and the one that must
    /// not be confused with them. A document the reader cannot parse throws out
    /// of `MoveItems` — 487-514 catches nothing, and the connector rethrows at
    /// 847 — so Ferroan's `move_items` is an `Err` and the worker stops before
    /// 1694. A valid `False` is `CheckReturn`'s false: a refusal, and the
    /// read-backs still run, which is
    /// [`a_refused_move_still_reads_the_rows_back`]' road. A `True` is an
    /// acceptance. And a `ServerResponse`-less document reads as an empty map,
    /// which is also a refusal and not a failure — the two roads the bug took
    /// for one are told apart here, by the pin's own answers to each.
    ///
    /// The framing is part of each case, and `move-truncated-chunked` and
    /// `move-truncated` are the same twenty-four bytes answered two ways: the
    /// connector tests `Content-Length` at 838 before it hands the body to
    /// either overload, so a reply that names no length is never read and 862
    /// answers the empty dictionary — `MoveItems`' false and no exception. The
    /// bare ampersand is the first review finding's body and the road the
    /// scanner used to read past: `&` opens a reference and nothing else is
    /// character data, so the reader throws inside `ReadToFollowing` (541).
    ///
    /// The three `GetItem` cases are the other half, and they are why the strict
    /// decode stays off the read-back. `GetItem` (536-561) wraps the same
    /// request in a `catch` that answers null, so the bytes that throw out of
    /// the move come back here as nothing at all — and Ferroan's swallowing
    /// decode reaches that same null without an error, an empty map read as
    /// `CheckReturn`'s false. A move that fails is not a move that was refused,
    /// and a read-back that finds nothing is not a read-back that failed.
    /// `getitem-truncated-chunked` is the same body under the same absent
    /// length, and it records where the two roads meet: the length check sits in
    /// `MakePostDicRequest` (791) and not in the move, so it is the read-back
    /// that reads nothing, and `GetItem` answers null for a document it never
    /// read exactly as it does for one it could not.
    #[tokio::test]
    async fn the_client_answers_what_the_pinned_connector_answered() {
        let cases = pinned_move_replies();
        assert!(!cases.is_empty(), "the fixture carries cases to compare");
        for (name, case) in &cases {
            let injected = injected_body(&cases, name);
            assert_eq!(
                case["injected_response"]["status"].as_i64(),
                Some(200),
                "{name}: the responder answers 200, so the body is the only difference"
            );
            let text = |key: &str| {
                case[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: the case names a {key}"))
            };
            let principal = fixture_uuid(text("principal"));
            let item = fixture_uuid(text("item"));
            let folder = fixture_uuid(text("folder"));
            let mock = MockMove::new();
            // The framing the responder wrote for the pin, served the same way
            // here: 838 reads the header before it reads the body, so a case
            // recorded chunked and served with a length would compare two
            // different replies and pass for the wrong reason.
            let chunked = recorded_framing(name, case);
            if case["call"].as_str() == Some("move") {
                *lock(&mock.move_body) = Some(injected.to_owned());
                *lock(&mock.move_chunked) = chunked;
            } else {
                lock(&mock.items).insert(item, injected.to_owned());
                *lock(&mock.item_chunked) = chunked;
            }
            let client = mock_service(mock.clone()).await;
            let threw = case["outcome"]["threw"]
                .as_bool()
                .unwrap_or_else(|| panic!("{name}: the outcome says whether it threw"));
            if case["call"].as_str() == Some("move") {
                let answer = client.move_items(principal, &[(item, folder)]).await;
                if threw {
                    assert!(
                        answer.is_err(),
                        "{name}: the pinned MoveItems threw {} on {injected:?} and Ferroan answered {answer:?}",
                        case["outcome"]["exception"]
                            .as_str()
                            .unwrap_or("an exception it does not name")
                    );
                } else {
                    let returned = case["outcome"]["returned"].as_str().unwrap_or_else(|| {
                        panic!("{name}: a MoveItems that did not throw records what it returned")
                    });
                    assert_eq!(
                        answer.expect("the pinned MoveItems did not throw"),
                        returned == "true",
                        "{name}: the pinned MoveItems returned {returned} on {injected:?}"
                    );
                }
            } else {
                // The read-back's road, and the reason the strict decode is the
                // move's alone: `GetItem`'s catch at 550-555 is what the move
                // does not have. A recording that ever said otherwise would mean
                // the pin changed and the read-back has to follow it.
                assert!(
                    !threw,
                    "{name}: the pinned GetItem threw, which its catch at 550-555 does not allow"
                );
                assert_eq!(
                    case["outcome"]["returned"].as_str().unwrap_or("null"),
                    "null",
                    "{name}: a GetItem the pin caught returned a row, and this fixture carries no row"
                );
                let answer = client.get_item(principal, item).await;
                assert!(
                    matches!(answer, Ok(None)),
                    "{name}: the pinned GetItem answered null on {injected:?} and Ferroan answered {answer:?}"
                );
            }
            // The other end of the same post, so the comparison is on the wire
            // and not on Ferroan's own encoder read back by Ferroan's own
            // decoder: what the pin's connector posted for this call, field for
            // field and in its own order, against what Ferroan's client posted
            // for the same call.
            let posted = mock.bodies();
            assert_eq!(
                posted.len(),
                1,
                "{name}: one request, the read-back being no part of this comparison"
            );
            assert_eq!(
                posted[0],
                case["request"]["body"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: the case records what the pin posted")),
                "{name}: Ferroan did not post what the pinned connector posted"
            );
        }
    }

    /// Q854's independent review, the finding "the reply order the recording
    /// shows", driven end to end: the real worker, the real frame and the real
    /// sink, with the second read-back held. `Scene.MoveInventoryItem` sends
    /// each successful read where it reads it (1696, and
    /// `fixtures/give/cases.json`'s `move-two-items` records the order), so the
    /// first row is on the mover's queue while the second block is still being
    /// read. A worker that collected the rows and posted them together left the
    /// queue empty until the hold was released, which is what this reddens.
    ///
    /// What this does not compare is the two threads' interleaving. The mock
    /// records a request as the worker's task serves it and the sink records a
    /// delivery as the frame's thread applies the post, and the worker is on the
    /// next block before the frame has applied the last one, so an order across
    /// the two is the schedule and not the pin's. Each thread's own sequence is
    /// compared below, and the interleaving is compared where one task makes
    /// both: [`replay`]'s sink, in
    /// `a_recorded_move_makes_one_move_call_then_one_read_back_per_block`.
    #[tokio::test]
    async fn a_row_reaches_the_mover_before_the_next_read_back_is_answered() {
        let case = recorded_move("move-two-items");
        let mock = MockMove::new();
        serve_case(&mock, &case);
        let job = job_from(&case);
        let actor = job.actor;
        let blocks: Vec<Uuid> = job.items.iter().map(|item| item.id).collect();
        let items = job.items;
        assert_eq!(blocks.len(), 2, "the case moves two blocks");
        let (release, let_through) = tokio::sync::oneshot::channel();
        *lock(&mock.hold) = Some((blocks[1], let_through));

        let frame = Arc::new(ferroan_scene::TerrainFrame::start_without_map().expect("the frame"));
        let queued: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&queued);
        let timeline = Arc::clone(&mock.timeline);
        frame
            .set_give_sender(Arc::new(move |agent, bytes| {
                let element = String::from_utf8_lossy(bytes).into_owned();
                // The id is read back out of the packet the frame built, so the
                // witness is what reached the mover and not what the worker
                // meant to send.
                let id = element_uuid(&element, "ItemID").unwrap_or_else(Uuid::nil);
                // The timeline first and the queue second, because the wait below
                // is on the queue and the comparison is on the timeline: a queue
                // that holds n rows then holds a timeline carrying all n
                // deliveries, and not one of them in the air. The reverse order
                // left the comparison reading a delivery the frame had posted and
                // not yet recorded, which is a schedule and not a behaviour.
                timeline
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push(format!("bulkUpdate:{id}"));
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((agent, element));
            }))
            .expect("the sink is installed")
            .wait()
            .await
            .expect("the frame installed the sink");
        let inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let worker = super::spawn(
            Arc::clone(&frame),
            inbox,
            mock_service(mock.clone()).await,
            None,
            gates(),
        );

        frame
            .inventory_move_items(actor, ferroan_scene::inventory_ops::MoveItems { items })
            .expect("the packet is admitted");

        // 1696: the first row is on the mover's queue.
        let first = wait_for_queued(&queued, 1).await;
        assert_eq!(first[0].0, actor, "the mover's own queue");
        assert_eq!(
            element_uuid(&first[0].1, "ItemID"),
            Some(blocks[0]),
            "and it carries the first block's row"
        );

        // The second read-back is on the wire and held, and the mover has not
        // been told anything about it.
        wait_for_entry(&mock, &format!("METHOD=GETITEM:{}", blocks[1])).await;
        assert!(
            !mock
                .timeline()
                .iter()
                .any(|entry| entry == &format!("bulkUpdate:{}", blocks[1])),
            "the mover was told about the second row before the service answered its read-back; the timeline is {:?}",
            mock.timeline()
        );

        // Released: the second row arrives, and both of this test's sequences are
        // the ones the recording made.
        release.send(()).expect("the held read-back is released");
        let both = wait_for_queued(&queued, 2).await;
        assert_eq!(both[0].0, actor, "the mover's own queue");
        assert_eq!(both[1].0, actor, "and the mover's own queue for the second");
        assert_eq!(
            element_uuid(&both[0].1, "ItemID"),
            Some(blocks[0]),
            "the first element carries the first block's row"
        );
        assert_eq!(
            element_uuid(&both[1].1, "ItemID"),
            Some(blocks[1]),
            "and the second the second block's"
        );
        assert_ne!(both[0].1, both[1].1, "the two elements are not one draw");

        // The service calls in the worker's order and the deliveries in the order
        // it posted them. Neither is compared against the other's place in one
        // list: the two threads run independently, as D39 has them, and the
        // worker is on the next block before the frame has applied the last post.
        let (calls, delivered) = sequences(&mock);
        assert_eq!(
            calls,
            ["METHOD=MOVEITEMS", "METHOD=GETITEM", "METHOD=GETITEM"],
            "one move for the whole list and one read-back per block, in packet order"
        );
        assert_eq!(
            delivered,
            [blocks[0].to_string(), blocks[1].to_string()],
            "each row delivered in the order the worker posted them, which is the packet's"
        );
        worker.abort();
        let _ = worker.await;
    }

    /// Seat the mover over a feed carrying `session`, the value
    /// [`TerrainFrame::new_feed_for`] stamps at the region's attach site in
    /// `circuit_dispatch.rs` — the buy road's helper rebuilt here, because this
    /// worker posts to the frame and the frame's delivery doors are observable
    /// only over a seat. 13574 writes the session into 681's element, and a nil
    /// there is the seam's default and not a circuit's.
    async fn attach_mover_seated(frame: &TerrainFrame, session: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed_for(session);
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Mover".to_owned(),
                last_name: "Resident".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![2],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(fixture_uuid(MOVER), link)
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// Q941 FIX 2: the drag out of an object's contents tells its mover where
    /// the item landed **before** it tells it the item exists.
    /// `MoveTaskInventoryItem` (`Scene.Inventory.cs` 2056-2073) runs the 2067
    /// add before the 2069 removal, and 661's `ChangePlacement` is *inside*
    /// that add, so the pin's three go out ahead of 711-715's reply. This is
    /// the drag road's half of that order: 616's add refused for the packet's
    /// folder, 658–662's fallback taking it, and the trio posted ahead of 714.
    /// The worker's pre-fix shape discarded the outcome and compiled, which is
    /// the divergence the review named: without the arm above, nothing reads
    /// 680, no element reaches the mover and the alert is absent, and this test
    /// reddens on all three counts at once.
    ///
    /// The job is hand-built because the admission's own walk needs a part in
    /// the scene and this test is about the worker's half: the gate, the copy
    /// and the reply's recipient are `scene_task_inventory_move.rs`'s and
    /// Q915's, walked over a real circuit by
    /// `a_packet_288_over_a_real_circuit_is_answered_and_taken_out_of_the_prim`
    /// in `main.rs`, and the prim-side removal is Q915's completion's, which
    /// this frame's barrier applies over a part that is not there and drops.
    /// The type pair is the recorded fixture row's (`asset_type` 3, `inv_type`
    /// 7, as `scene_task_inventory_move.rs`'s own row carries); 3 is defined in
    /// `FolderType`, so 628 asks for the type folder before the root, as the
    /// take's and buy's items ask.
    ///
    /// What is pinned is the road and not the bytes, as the take's and buy's
    /// cases say: the two elements' contents are `placement.rs`'s own tests,
    /// and the alert is read for the folder 683 names because this mock answers
    /// every folder under one name.
    #[tokio::test]
    async fn a_refused_first_drag_add_tells_the_mover_where_it_landed_before_the_reply() {
        let mock = MockMove::new();
        // 616's add refused for the packet's folder alone; every later add
        // answers `add_answer`, which stands true — 652's store taking the
        // fallback's folder, as the rig's `refuseFirstAdd` counter does on the
        // recording's link case.
        *lock(&mock.refuse_first_add) = 1;
        let root_folder = Uuid::from_u128(0x9152);
        *lock(&mock.root_folder) = Some(root_folder);
        *lock(&mock.root_folder_name) = Some("root".to_owned());
        let inventory = mock_service(mock.clone()).await;

        let mover = fixture_uuid(MOVER);
        let packet_folder = Uuid::from_u128(0xC3);
        let job = MoveTaskItemJob {
            actor: mover,
            local_id: 7,
            item_id: Uuid::from_u128(0xB7),
            item: ferroan_scene::AgentTaskItem {
                creator_id: MOVER.to_owned(),
                creator_data: String::new(),
                owner_id: mover,
                asset_id: Uuid::from_u128(0xA5),
                description: String::new(),
                name: "Dragged Task".to_owned(),
                asset_type: 3,
                inv_type: 7,
                flags: 0,
                experience_id: Uuid::nil(),
                base_mask: 0x1FFF_FFFF,
                current_mask: 0x1FFF_FFFF,
                next_owner_mask: 0x1FFF_FFFF,
                everyone_mask: 0x1FFF_FFFF,
                group_mask: 0x1FFF_FFFF,
            },
            // The packet's folder (`AgentData.FolderID`, 10647), which 616's
            // add refuses and 2066 set on the copy.
            folder: packet_folder,
            slot: MoveSlot::none(),
            generation: Uuid::new_v4(),
        };

        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame"));
        // The sink the region installs at startup, without which
        // `Scene::emit_event` logs the drop and neither element goes anywhere.
        let elements: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&elements);
        frame
            .set_give_sender(Arc::new(move |to, bytes| {
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((to, String::from_utf8_lossy(bytes).into_owned()));
            }))
            .expect("the sink is installed")
            .wait()
            .await
            .expect("the frame installed the sink");
        let session = Uuid::from_u128(0x942);
        let feed = attach_mover_seated(&frame, session).await;

        super::move_task_item_job(job, &frame, &inventory).await;
        // The barrier over the frame's one channel: every post the job made has
        // been applied when this answers.
        frame.frames().unwrap().wait().await.unwrap();

        // 616's refused add, the two lookups 629 and 641 make, 658's add and
        // 680's read of the parent the alert's folder sits under — the read is
        // the road's own witness, as on the give's: only `placement_notice`
        // makes it, and it makes it between the second store and the frame's
        // delivery of the trio.
        assert_eq!(
            served(&mock),
            vec![
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETROOTFOLDER",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDER",
            ],
            "the fallback chain and 680's read of the parent"
        );

        let recorded = elements
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            recorded.len(),
            2,
            "681's removal and 682's bulk update, and no third element: {recorded:?}"
        );
        assert_eq!(recorded[0].0, mover, "681's element is the mover's own");
        assert_eq!(recorded[1].0, mover, "682's element is the mover's own");
        let (removal, bulk) = (&recorded[0].1, &recorded[1].1);
        assert!(
            removal.contains("<string>RemoveInventoryItem</string>"),
            "the first element is 13575's removal and not the bulk: {removal}"
        );
        assert!(
            removal.contains(&format!("<key>SessionID</key><uuid>{session}</uuid>")),
            "13574's SessionID is the seated mover's own and not nil: {removal}"
        );
        assert!(
            bulk.contains("<string>BulkUpdateInventory</string>"),
            "the second element is 13618's bulk update: {bulk}"
        );
        assert!(
            bulk.contains(&format!("<key>FolderID</key><uuid>{root_folder}</uuid>")),
            "682's element carries the folder the fallback resolved and not the packet's: {bulk}"
        );
        // The id the element carries is the copy the fallback stored — a fresh
        // id `moved_item` gave it, which the source row never held — read back
        // off the second `ADDITEM` the service was asked.
        let stored = bodies_for(&mock, "ADDITEM")
            .pop()
            .expect("the fallback store");
        let stored_id = body_values(&stored, "ID")
            .into_iter()
            .next()
            .expect("the fallback store names the copy");
        assert!(
            bulk.contains(&format!("<key>ItemID</key><uuid>{stored_id}</uuid>")),
            "682's element carries the one item the fallback stored: {bulk}"
        );
        assert!(
            !bulk.contains(&packet_folder.to_string()),
            "neither element names the folder 616's add refused: {removal} {bulk}"
        );

        let packets = feed.take_avatar_packets(usize::MAX);
        assert_eq!(
            packets.len(),
            2,
            "686's alert and 714's reply, and nothing else on the mover's feed"
        );
        let AvatarPacket::AgentAlertModal(alert, modal) = &packets[0] else {
            panic!(
                "686's alert is the first packet on the mover's feed, ahead of the reply: \
                 {:?}",
                packets
            );
        };
        assert!(!modal, "686 passes `false`, as 3232's modal caller does");
        assert_eq!(
            alert.as_str(),
            "The item was placed in folder root",
            "683 names the folder the fallback resolved, and the mock's null parent \
             leaves 684-685's clause off as the pin's does"
        );
        assert!(
            matches!(packets[1], AvatarPacket::CreateUpdate(_)),
            "714's reply follows the three and is not one of them: {packets:?}"
        );
    }

    /// Q917 FIX 1: the delete out of an object's contents tells its remover where
    /// the item landed **before** it tells it the item exists — the delete road's
    /// half of the order Q941 FIX 2 closed on the drag's.
    /// `RemoveTaskInventory` (`Scene.Inventory.cs` 1899-1944) reads the Trash
    /// folder at 1916 and calls `MoveTaskInventoryItem` at 1922, which reaches
    /// the same 2067 add the drag does, and 661's `ChangePlacement` is *inside*
    /// that add, so the pin's three go out ahead of 711-715's reply and ahead of
    /// 1931's removal. The worker's pre-fix shape tested only the add's `Err` and
    /// dropped its `Ok`, which is why it compiled and why neither the join nor the
    /// repair after it noticed: without the arm above nothing reads 680, no
    /// element reaches the remover and the alert is absent, and this test reddens
    /// on all three counts at once.
    ///
    /// The job is hand-built for the reason the drag twin's gives — the admission's
    /// own walk needs a part in the scene and this test is about the worker's half,
    /// the gate and the reply's recipient being `scene_task_inventory_remove.rs`'s
    /// — and the prim-side removal is the frame's `remove_task_item_done`, which
    /// over this bare frame finds no part and drops, as on the drag's. The type
    /// pair is the recorded fixture row's, as the drag twin's is.
    ///
    /// One mock knob answers both `GETFOLDERFORTYPE` reads, 1916's Trash and 628's
    /// type folder, so the item is refused for the Trash folder alone and the
    /// fallback stores it in the same folder; the alert is read for the folder 683
    /// names under that one default name, and the root knobs stay unset because
    /// 639-643 is never reached while 628 answers a folder. What is pinned is the
    /// road and not the bytes, as the drag twin's says: the two elements' contents
    /// are [`placement.rs`](../../../ferroan-scene/src/placement.rs)'s own tests.
    #[tokio::test]
    async fn a_refused_first_delete_add_tells_the_remover_where_it_landed_before_the_reply() {
        let mock = MockMove::new();
        // 616's add refused for the Trash folder 1916 read alone; every later add
        // answers `add_answer`, which stands true — 652's store taking the
        // fallback's folder, as the rig's `refuseFirstAdd` counter does on the
        // recording's link case.
        *lock(&mock.refuse_first_add) = 1;
        // The Trash folder 1916 asks for, and the folder 628's type lookup answers
        // for the item's own asset type out of the same knob.
        let trash_folder = Uuid::from_u128(0x287);
        *lock(&mock.type_folder) = Some(trash_folder);
        let inventory = mock_service(mock.clone()).await;

        let remover = fixture_uuid(MOVER);
        let job = RemoveTaskItemJob {
            actor: remover,
            local_id: 11,
            item_id: Uuid::from_u128(0xB7),
            item: ferroan_scene::AgentTaskItem {
                creator_id: MOVER.to_owned(),
                creator_data: String::new(),
                owner_id: remover,
                asset_id: Uuid::from_u128(0xA5),
                description: String::new(),
                name: "Deleted Task".to_owned(),
                asset_type: 3,
                inv_type: 7,
                flags: 0,
                experience_id: Uuid::nil(),
                base_mask: 0x1FFF_FFFF,
                current_mask: 0x1FFF_FFFF,
                next_owner_mask: 0x1FFF_FFFF,
                everyone_mask: 0x1FFF_FFFF,
                group_mask: 0x1FFF_FFFF,
            },
            slot: MoveSlot::none(),
            generation: Uuid::new_v4(),
        };

        let frame = Arc::new(TerrainFrame::start_without_map().expect("the frame"));
        // The sink the region installs at startup, without which
        // `Scene::emit_event` logs the drop and neither element goes anywhere.
        let elements: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&elements);
        frame
            .set_give_sender(Arc::new(move |to, bytes| {
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((to, String::from_utf8_lossy(bytes).into_owned()));
            }))
            .expect("the sink is installed")
            .wait()
            .await
            .expect("the frame installed the sink");
        let session = Uuid::from_u128(0x917);
        let feed = attach_mover_seated(&frame, session).await;

        super::remove_task_item_job(job, &frame, &inventory).await;
        // The barrier over the frame's one channel: every post the job made has
        // been applied when this answers.
        frame.frames().unwrap().wait().await.unwrap();

        // 1916's Trash read, 616's refused add, 628's type-folder read of the
        // fallback, 658's add and 680's read of the parent the alert's folder sits
        // under — the read is the road's own witness, as on the drag's: only
        // `placement_notice` makes it, and it makes it between the second store and
        // the frame's delivery of the trio.
        assert_eq!(
            served(&mock),
            vec![
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=ADDITEM",
                "METHOD=GETFOLDER",
            ],
            "1916's Trash read, the fallback chain and 680's read of the parent"
        );

        let recorded = elements
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            recorded.len(),
            2,
            "681's removal and 682's bulk update, and no third element: {recorded:?}"
        );
        assert_eq!(recorded[0].0, remover, "681's element is the remover's own");
        assert_eq!(recorded[1].0, remover, "682's element is the remover's own");
        let (removal, bulk) = (&recorded[0].1, &recorded[1].1);
        assert!(
            removal.contains("<string>RemoveInventoryItem</string>"),
            "the first element is 13575's removal and not the bulk: {removal}"
        );
        assert!(
            removal.contains(&format!("<key>SessionID</key><uuid>{session}</uuid>")),
            "13574's SessionID is the seated remover's own and not nil: {removal}"
        );
        assert!(
            bulk.contains("<string>BulkUpdateInventory</string>"),
            "the second element is 13618's bulk update: {bulk}"
        );
        assert!(
            bulk.contains(&format!("<key>FolderID</key><uuid>{trash_folder}</uuid>")),
            "682's element carries the folder the add finally placed the item in: {bulk}"
        );
        // The id the element carries is the copy the fallback stored — a fresh
        // id `moved_item` gave it, which the source row never held — read back
        // off the second `ADDITEM` the service was asked.
        let stored = bodies_for(&mock, "ADDITEM")
            .pop()
            .expect("the fallback store");
        let stored_id = body_values(&stored, "ID")
            .into_iter()
            .next()
            .expect("the fallback store names the copy");
        assert!(
            bulk.contains(&format!("<key>ItemID</key><uuid>{stored_id}</uuid>")),
            "682's element carries the one item the fallback stored: {bulk}"
        );

        let packets = feed.take_avatar_packets(usize::MAX);
        assert_eq!(
            packets.len(),
            2,
            "686's alert and 714's reply, and nothing else on the remover's feed"
        );
        let AvatarPacket::AgentAlertModal(alert, modal) = &packets[0] else {
            panic!(
                "686's alert is the first packet on the remover's feed, ahead of the reply: \
                 {:?}",
                packets
            );
        };
        assert!(!modal, "686 passes `false`, as 3232's modal caller does");
        assert_eq!(
            alert.as_str(),
            "The item was placed in folder objects",
            "683 names the folder the fallback resolved, and the mock's null parent \
             leaves 684-685's clause off as the pin's does"
        );
        assert!(
            matches!(packets[1], AvatarPacket::CreateUpdate(_)),
            "714's reply follows the three and is not one of them: {packets:?}"
        );
    }

    /// Q855's remover: the circuit's authenticated agent, which
    /// `Scene.RemoveInventoryItem` (1862) and `Scene.RemoveInventoryFolder`
    /// (1874) each hand the service as the principal off `remoteClient.AgentId`.
    /// Distinct from `MOVER` and from every id a removal job below carries, so a
    /// principal read off a list, or off the move rig's constant, fails.
    fn remover() -> Uuid {
        Uuid::parse_str("00000000-0000-4000-8000-000000000002").expect("the test's own uuid")
    }

    /// One admitted removal, built outside the frame's admission and so holding
    /// no place in the bound: [`MoveSlot::none`] frees nothing when it drops.
    /// The two event bits are the packet's own and not read off the lists, so
    /// every job below says which of the three packets it models; the three
    /// wrappers under it name them.
    fn removal(
        folders: &[Uuid],
        items: &[Uuid],
        folder_event: bool,
        item_event: bool,
    ) -> RemoveJob {
        RemoveJob {
            actor: remover(),
            folders: folders.to_vec(),
            items: items.to_vec(),
            folder_event,
            item_event,
            slot: MoveSlot::none(),
        }
    }

    /// `RemoveInventoryItem` (270): `HandleRemoveInventoryItem` (10547-10559)
    /// raises the item event alone, so no folder request is spent whatever
    /// `folders` holds.
    fn removal_item(folders: &[Uuid], items: &[Uuid]) -> RemoveJob {
        removal(folders, items, false, true)
    }

    /// `RemoveInventoryFolder` (276): `HandleRemoveInventoryFolder`
    /// (10561-10573) raises the folder event alone and builds no item list.
    fn removal_folder(folders: &[Uuid]) -> RemoveJob {
        removal(folders, &[], true, false)
    }

    /// `RemoveInventoryObjects` (284): `HandleRemoveInventoryObjects`
    /// (10575-10590) raises both events, folders first at 10584 and items at
    /// 10589.
    fn removal_objects(folders: &[Uuid], items: &[Uuid]) -> RemoveJob {
        removal(folders, items, true, true)
    }

    /// The `ferroan_limit_hits_total` count for `inventory.remove-nil-folder`
    /// under the refuse action.
    fn nil_folder_hits() -> u64 {
        let prefix = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
            ferroan_diag::INVENTORY_REMOVE_NIL_FOLDER
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The probes that move that counter serialise on this, because the
    /// diagnostics counters are process-global and `cargo test` runs its tests in
    /// parallel threads by default.
    static NIL_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// 1862 and 1874, in 10575-10590's order: one `DeleteFolders` for the whole
    /// folder list and then one `DeleteItems` for the whole item list, each with
    /// the circuit's agent as its principal and the packet's ids in packet order.
    /// The pin sends the viewer nothing from either method, so the served
    /// requests and their bodies are the whole of the answer.
    #[tokio::test]
    async fn a_removal_deletes_the_folders_and_then_the_items() {
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        let folder_ids = [
            Uuid::from_u128(0x855_0010),
            Uuid::from_u128(0x855_0011),
            Uuid::from_u128(0x855_0012),
        ];
        let item_ids = [
            Uuid::from_u128(0x855_0040),
            Uuid::from_u128(0x855_0041),
            Uuid::from_u128(0x855_0042),
        ];
        perform_remove(&removal_objects(&folder_ids, &item_ids), &client).await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS", "METHOD=DELETEITEMS"],
            "folders first and items after, the order 10584 and 10589 raise the two events in"
        );
        let bodies = mock.bodies();
        assert_eq!(bodies.len(), 2, "one call per list and not one per id");
        let folders = form_fields(&bodies[0]);
        assert!(
            bodies[0].starts_with("METHOD=DELETEFOLDERS"),
            "the first call is the folder delete: {}",
            bodies[0]
        );
        assert_eq!(
            values(&folders, "PRINCIPAL"),
            [remover().to_string()],
            "the circuit's agent and not any id the packet carried"
        );
        assert_eq!(
            values(&folders, "FOLDERS[]"),
            folder_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "every folder id, in packet order"
        );
        let items = form_fields(&bodies[1]);
        assert!(
            bodies[1].starts_with("METHOD=DELETEITEMS"),
            "the second call is the item delete: {}",
            bodies[1]
        );
        assert_eq!(
            values(&items, "PRINCIPAL"),
            [remover().to_string()],
            "the same agent as the folder delete's"
        );
        assert_eq!(
            values(&items, "ITEMS[]"),
            item_ids.iter().map(Uuid::to_string).collect::<Vec<_>>(),
            "every item id, in packet order"
        );
    }

    /// The nil folder ids, checked before the delete and reported once for the
    /// packet. The pin has no such check: a nil id reaches `DeleteFolders`
    /// (`XInventoryService.cs` 598-617), whose walk skips an id
    /// `ParentIsTrashOrLost` refuses and the zero UUID has no row, so it is
    /// refused at 608-609 and neither purged nor deleted, silently — the loop's
    /// one log line at 610 is commented out. Ferroan deletes the same nothing and
    /// leaves a readout saying so.
    #[tokio::test]
    async fn a_nil_folder_id_is_dropped_reported_and_never_deleted() {
        let _serial = NIL_SERIAL.lock().await;
        let before = nil_folder_hits();
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        let real = Uuid::from_u128(0x855_0010);
        // An admissible packet moves the counter not at all, which is what makes
        // the count below a measurement and not a constant.
        perform_remove(
            &removal_objects(&[real], &[Uuid::from_u128(0x855_0040)]),
            &client,
        )
        .await;
        assert_eq!(
            nil_folder_hits(),
            before,
            "a packet with no nil folder id reports nothing"
        );
        perform_remove(
            &removal_objects(
                &[Uuid::nil(), real, Uuid::nil(), Uuid::nil()],
                &[Uuid::from_u128(0x855_0041)],
            ),
            &client,
        )
        .await;
        assert_eq!(
            nil_folder_hits(),
            before + 1,
            "one report for the packet and not one per nil id, which would be three"
        );
        let served = mock
            .timeline()
            .iter()
            .filter(|call| call.starts_with("METHOD=DELETE"))
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(
            served,
            [
                "METHOD=DELETEFOLDERS".to_owned(),
                "METHOD=DELETEITEMS".to_owned(),
                "METHOD=DELETEFOLDERS".to_owned(),
                "METHOD=DELETEITEMS".to_owned()
            ],
            "both packets delete, and the second one's nil ids cost it no extra call"
        );
        let second = mock.bodies()[2].clone();
        assert!(
            !second.contains(&Uuid::nil().to_string()),
            "the nil id reached the service: {second}"
        );
        assert_eq!(
            form_fields(&second)
                .iter()
                .filter(|(name, _)| name == "FOLDERS[]")
                .count(),
            1,
            "the one folder id that was not nil, and in its packet place"
        );
    }

    /// A folder list the nil filter emptied still spends the folder request,
    /// because the packet raises `OnRemoveInventoryFolder` at 10584 with whatever
    /// list it carried and not with one its length decides (Q855's independent
    /// review). The request Ferroan spends for it is the pin's own down to the
    /// bytes: `ServerUtils.BuildQueryString`
    /// (`Source/OpenSim.Server.Base/ServerUtils.cs` 355-414, its `List<string>`
    /// arm 365-376) appends one `KEY[]=` term per list item at 373 and so appends
    /// nothing for an empty list, which is what `build_query_string`
    /// (`crates/ferroan-http/src/query.rs` 312-348) writes, so the body carries
    /// `METHOD` and `PRINCIPAL` and no `FOLDERS` key at all. The pinned service
    /// answers `false` for such a request rather than `true` — its handler
    /// (`Source/OpenSim.Server.Handlers/Inventory/XInventoryInConnector.cs`)
    /// indexes the key at 489 and throws, the dispatch catches at 175 and answers
    /// `false` at 180 through `FailureResult` at 204 — and that answer is the
    /// refusal arm and not the failure one, so the items behind it still delete.
    #[tokio::test]
    async fn a_folder_list_the_nil_filter_emptied_still_spends_the_folder_request() {
        let _serial = NIL_SERIAL.lock().await;
        let before = nil_folder_hits();
        let mock = MockMove::new();
        // What the pinned service answers for a request with no `FOLDERS` key.
        *lock(&mock.folder_answer) = false;
        let client = mock_service(mock.clone()).await;
        perform_remove(
            &removal_objects(&[Uuid::nil(), Uuid::nil()], &[Uuid::from_u128(0x855_0040)]),
            &client,
        )
        .await;
        assert_eq!(
            nil_folder_hits(),
            before + 1,
            "the report is made before the filter empties the list"
        );
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS", "METHOD=DELETEITEMS"],
            "the idless folder request is spent, 10584 raised the event with the empty list, and a refusal does not stop the items"
        );
        let bodies = mock.bodies();
        assert_eq!(
            bodies.len(),
            2,
            "one request per event raised, and not one per id"
        );
        assert!(
            bodies[0].starts_with("METHOD=DELETEFOLDERS"),
            "the folder delete goes first, as 10584 precedes 10589: {}",
            bodies[0]
        );
        let folder = form_fields(&bodies[0]);
        assert_eq!(
            values(&folder, "PRINCIPAL"),
            [remover().to_string()],
            "the circuit's agent and not an id the packet carried"
        );
        assert!(
            values(&folder, "FOLDERS[]").is_empty(),
            "an empty list writes no term, which is `ServerUtils.cs` 368's loop not running: {}",
            bodies[0]
        );
    }

    /// Q855's independent review's own scenario, and the reason the two event
    /// bits exist: a 284 whose `FolderData` holds nothing but a nil placeholder
    /// and whose `ItemData` holds one item, against a service that refuses the
    /// folder delete and would accept the item one. At the pin 10584 raises the
    /// folder event, `DeleteFolders` throws out of the connector
    /// (`XInventoryServicesConnector.cs` 385-404 catches nothing), the throw
    /// escapes the handler before 10589 raises the item event, and the item is
    /// never sent for deletion. A worker that skipped the folder request because
    /// the nil filter had emptied the list went straight to `DELETEITEMS` and
    /// deleted what the pin preserved.
    #[tokio::test]
    async fn a_single_item_behind_a_nil_folder_survives_a_failed_folder_delete() {
        let _serial = NIL_SERIAL.lock().await;
        let before = nil_folder_hits();
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        // The items leg is left servable, so the only thing that stops it is the
        // folder request's own failure.
        *lock(&mock.folder_status) = 503;
        perform_remove(
            &removal_objects(&[Uuid::nil()], &[Uuid::from_u128(0x855_0040)]),
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS"],
            "the item behind the nil placeholder is not deleted: the pin's throw escapes 10584 before 10589"
        );
        assert_eq!(
            nil_folder_hits(),
            before + 1,
            "the nil diagnostic is kept, and the request is still made for the nil id's folder"
        );
    }

    /// A packet that carried no ids at all still spends the requests for the
    /// events it raises, because each handler builds its list outside its
    /// `foreach` and raises whatever it built. The recording is the reference:
    /// `fixtures/give/cases.json`'s `remove-no-ids` case runs both pinned scene
    /// methods over two empty lists and records `calls: ["deleteFolders",
    /// "deleteItems"]` with `removed: []`. The three packets differ only in which
    /// of the two events they raise, so each spends exactly its own here, and
    /// none of the three idless requests carries a list term.
    #[tokio::test]
    async fn a_removal_with_no_ids_spends_the_requests_its_events_raise() {
        let _serial = NIL_SERIAL.lock().await;
        let before = nil_folder_hits();
        let packets: [(RemoveJob, Vec<String>); 3] = [
            (
                removal_objects(&[], &[]),
                vec![
                    "METHOD=DELETEFOLDERS".to_owned(),
                    "METHOD=DELETEITEMS".to_owned(),
                ],
            ),
            (
                removal_item(&[], &[]),
                vec!["METHOD=DELETEITEMS".to_owned()],
            ),
            (removal_folder(&[]), vec!["METHOD=DELETEFOLDERS".to_owned()]),
        ];
        for (job, expected) in packets {
            let mock = MockMove::new();
            let client = mock_service(mock.clone()).await;
            perform_remove(&job, &client).await;
            assert_eq!(
                mock.timeline(),
                expected,
                "the requests the events this packet raises make, and no others"
            );
            assert!(
                mock.bodies().iter().all(|body| !body.contains("[]=")),
                "no idless request carries a list term"
            );
        }
        assert_eq!(
            nil_folder_hits(),
            before,
            "an empty list carries no nil id, so there is nothing to report"
        );
    }

    /// Q855's third road, the folders leg's: the connector's `DeleteFolders`
    /// (375-404) catches nothing and `MakePostDicRequest` rethrows at 847, so at
    /// the pin the throw escapes `HandleRemoveInventoryObjects` before it raises
    /// the item event at 10589 and the items behind the folders are never
    /// attempted. A worker that logged and fell through deleted items for a
    /// packet whose folders never reached the service.
    #[tokio::test]
    async fn a_folder_delete_that_fails_ends_the_job_before_the_items() {
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        // The items leg is left servable, so the only thing that stops it is the
        // folders call's own failure.
        *lock(&mock.folder_status) = 503;
        perform_remove(
            &removal_objects(
                &[Uuid::from_u128(0x855_0010)],
                &[Uuid::from_u128(0x855_0040)],
            ),
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS"],
            "the job ends where the pin's throw escapes"
        );
    }

    /// A refusal the service *answers* is the other road, and it is not the one
    /// above. At the pin `XInventoryService.DeleteFolders` (598-617) answers
    /// false on one condition only, `!m_AllowDelete`, and answers true for every
    /// id the walk admits however many it skips; `Scene.RemoveInventoryFolder`
    /// (1874) discards the answer either way, so a refusal tells no one and
    /// stops nothing. The items behind a refused folder delete are therefore
    /// still attempted, which is what `folder_answer` injects and what a worker
    /// that returned on `Ok(false)` would skip.
    #[tokio::test]
    async fn a_folder_delete_the_service_refuses_still_reaches_the_items() {
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        *lock(&mock.folder_answer) = false;
        perform_remove(
            &removal_objects(
                &[Uuid::from_u128(0x855_0010)],
                &[Uuid::from_u128(0x855_0040)],
            ),
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS", "METHOD=DELETEITEMS"],
            "the refusal deletes what the walk admits and is told to no one, and the job carries on to the items"
        );
    }

    /// The third road, and the one this leg's decode is strict for. A status 200
    /// carrying a document the reader cannot parse is neither the transport
    /// failure above nor the served refusal: `delete_folders` reads the reply
    /// through `post_raw_stream`, so the body leaves it an `Err` and the job ends
    /// before the items, as it does at the pin, where `DeleteFolders` (385-404)
    /// calls `MakeRequest` (697), which calls `MakePostDicRequest` (791), whose
    /// `catch` (844) logs at 846 and rethrows at 847 over the parse at 841. A leg
    /// that took `post_raw` instead would swallow the body into an
    /// empty map, answer `Ok(false)` — the served refusal — and carry on to the
    /// items, which is the one thing this test says did not happen. The bytes are
    /// [`MALFORMED_MOVE_REPLY`]'s, which `fixtures/inventory-move-reply` recorded
    /// against the pin's own connector at `MoveItems` and not at `DeleteFolders`:
    /// what this test pins is Ferroan's strict decode and its consequence for the
    /// job, and not the pin's recorded answer to these bytes at this call site,
    /// which nothing records. The framing is named and not left to the knob's
    /// default: the reply declares a length, which is the one case the gate at
    /// 838 lets through to the reader at 841, and
    /// [`a_chunked_folder_reply_is_a_refusal_and_still_reaches_the_items`] holds
    /// the same bytes under the other framing.
    #[tokio::test]
    async fn a_folder_reply_the_reader_cannot_parse_ends_the_job_before_the_items() {
        let mock = MockMove::new();
        // The items leg is left servable, so the only thing that stops it is the
        // folders call's own undecodable reply at a healthy status.
        *lock(&mock.folder_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        *lock(&mock.folder_chunked) = false;
        let client = mock_service(mock.clone()).await;
        perform_remove(
            &removal_objects(
                &[Uuid::from_u128(0x855_0010)],
                &[Uuid::from_u128(0x855_0040)],
            ),
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS"],
            "the job ends where the pin's rethrow escapes, before the items"
        );
    }

    /// Q855's review, its second finding, at the folders leg and with the pin's
    /// own recorded bytes. `MakePostDicRequest` tests `Content-Length` at 838
    /// before it hands a body to either `ParseXmlResponse` overload and answers
    /// the empty dictionary at 862 when the header is absent, so a chunked reply
    /// is never read and cannot throw: `CheckReturn` (131-146) reads the empty
    /// map as false, `Scene.RemoveInventoryFolder` (1874) discards the false, and
    /// `HandleRemoveInventoryObjects` goes on to raise the item event at 10589.
    /// The items behind it are therefore deleted.
    ///
    /// Ferroan read the body whatever the header said and put it through the
    /// decode its call site picked, so the same bytes answered the pin's
    /// exception under a length and its refusal chunked, and Ferroan's folders
    /// leg answered the exception both ways — ending the job at the `Err` arm and
    /// skipping an item delete the pin performs. The gate now sits in `post`
    /// where the pin's sits, and the pair below differs only in the framing the
    /// responder writes, so a framing that stopped reaching the wire reddens one
    /// half or the other rather than passing quietly.
    ///
    /// The bytes are `fixtures/inventory-move-reply`'s `move-truncated-chunked`,
    /// which is `move-truncated`'s own twenty-four and the framing that suite
    /// recorded beside it; they were recorded against the pin's connector at
    /// `MoveItems` and not at `DeleteFolders`, and what this test holds is the
    /// gate's answer for a reply that names no length, which is the same
    /// dictionary at 862 for either call. The pin's answer to these bytes at
    /// `DeleteFolders` under a declared length nothing records, and the test
    /// above is Ferroan's strict decode rather than a recorded fact.
    #[tokio::test]
    async fn a_chunked_folder_reply_is_a_refusal_and_still_reaches_the_items() {
        assert_eq!(
            injected_body(&pinned_move_replies(), "move-truncated-chunked"),
            MALFORMED_MOVE_REPLY,
            "the chunked case carries `move-truncated`'s own body, so the two \
             framings differ in the header and not in the bytes"
        );
        let mock = MockMove::new();
        *lock(&mock.folder_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        *lock(&mock.folder_chunked) = true;
        // The items leg is left servable, so the only thing that could stop it is
        // the folders call's own reply.
        let client = mock_service(mock.clone()).await;
        perform_remove(
            &removal_objects(
                &[Uuid::from_u128(0x855_0010)],
                &[Uuid::from_u128(0x855_0040)],
            ),
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            ["METHOD=DELETEFOLDERS", "METHOD=DELETEITEMS"],
            "838 finds no header, 862 answers the empty dictionary, 131-146 reads \
             it as a refusal and 1874 discards it, so 10589 still runs"
        );
        let bodies = mock.bodies();
        assert_eq!(bodies.len(), 2, "one request per leg, and no third");
        assert!(
            bodies[0].contains("METHOD=DELETEFOLDERS"),
            "the folders leg was the one served: {}",
            bodies[0]
        );
        assert!(
            bodies[1].contains("METHOD=DELETEITEMS"),
            "and the items leg went out after it: {}",
            bodies[1]
        );
    }

    /// No nil check sits on the item ids, and this is where that is held:
    /// `DeleteItems` (`XInventoryService.cs` 724-753) has no guard on an id —
    /// its one branch is `m_AllowDelete`, which narrows what is deleted and not
    /// which id — so a nil item id goes to the service as the packet carried it
    /// and matches no row, in the pin's store and in Ferroan's alike.
    #[tokio::test]
    async fn a_nil_item_id_is_carried_to_the_delete_unchanged() {
        let _serial = NIL_SERIAL.lock().await;
        let before = nil_folder_hits();
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        perform_remove(
            &removal_item(&[], &[Uuid::nil(), Uuid::from_u128(0x855_0040)]),
            &client,
        )
        .await;
        let bodies = mock.bodies();
        assert_eq!(bodies.len(), 1, "only the item delete is served");
        assert!(
            bodies[0].contains(&Uuid::nil().to_string()),
            "the nil item id was dropped on the way: {}",
            bodies[0]
        );
        assert_eq!(
            nil_folder_hits(),
            before,
            "and nothing is reported for it, which is the rule's own edge"
        );
    }

    /// Every recorded removal, in the order the oracle wrote them.
    fn every_recorded_removal() -> Vec<serde_json::Value> {
        fixture()["removals"]
            .as_array()
            .expect("the fixture carries a removals array")
            .clone()
    }

    /// One `verb:<principal>:<id>` line of a recorded removal, split. The verb is
    /// which of the two deletes the id came from, which is what `Deleted`'s
    /// `principal:id` shape cannot say and what the rig's own list is for
    /// (`tools/give-oracle/Program.cs`'s `Rig.Removed`).
    fn recorded_removed_line(line: &str) -> (String, Uuid, Uuid) {
        let mut parts = line.split(':');
        let verb = parts
            .next()
            .unwrap_or_else(|| panic!("a removed line names a call"))
            .to_owned();
        let principal = fixture_uuid(parts.next().expect("a removed line names a principal"));
        let id = fixture_uuid(parts.next().expect("a removed line names an id"));
        assert!(parts.next().is_none(), "a removed line has three terms");
        (verb, principal, id)
    }

    /// Q855 (P5.102): every recorded removal replayed against the recording's own
    /// facts — what the pinned `Scene.RemoveInventoryItem` (1855-1863) and
    /// `Scene.RemoveInventoryFolder` (1871-1875) asked the inventory service for,
    /// id by id — and the one divergence `docs/found/Q855.md` records asserted
    /// rather than passed over.
    ///
    /// The pin makes a call for every event the packet raises, empty lists
    /// included, and carries every id it was given; Ferroan makes a call for
    /// every event its job's two bits say the packet raised — which is the same
    /// set, because the recording's own `raiseFolder` and `raiseItem` inputs are
    /// what each case's `calls` were recorded from — and drops the nil folder ids
    /// the pin's trash walk passes over silently. Everything else — the principal,
    /// which calls are made at all, the order of the two, the ids and their packet
    /// order — is the recording's own and compared as such.
    ///
    /// The packet's decode is `crates/ferroan-client/src/circuit_tests.rs`'s, the
    /// frame's admission and bound are `crates/ferroan-scene/src/frame.rs`'s and
    /// the recording's own shape is `every_recorded_removal_replays` in
    /// `crates/ferroan-scene/src/inventory_transfer.rs`.
    #[tokio::test]
    async fn every_recorded_removal_replays() {
        // The replay carries the nil-folder case, so it reports the same
        // process-global counter as the tests above, which read it before and
        // after their own call under this lock. The replay takes the lock in
        // turn with them, or one of those reads can land between a `before` and
        // an `after` and take this replay's increment for its own.
        let _serial = NIL_SERIAL.lock().await;
        let cases = every_recorded_removal();
        // The recording's exact case set and not a floor, for the reason the
        // scene's move replay states: a dropped or renamed case must redden the
        // replay instead of silently dropping its comparison.
        let mut names: Vec<String> = cases.iter().map(name).collect();
        let mut expected = [
            "remove-two-folders-and-two-items",
            "remove-items-only",
            "remove-folders-only",
            "remove-a-nil-folder-id",
            "remove-no-ids",
        ];
        expected.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, expected, "the fixture's removal cases");

        for case in &cases {
            let name = name(case);
            let ids = |key: &str| -> Vec<Uuid> {
                case["input"][key]
                    .as_array()
                    .unwrap_or_else(|| panic!("{name}: the case carries no {key} list"))
                    .iter()
                    .map(|id| fixture_uuid(id.as_str().expect("an id is text")))
                    .collect()
            };
            let folders = ids("folders");
            let items = ids("items");
            let lines: Vec<(String, Uuid, Uuid)> = case["expected"]["removed"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the case carries no removed lines"))
                .iter()
                .map(|line| recorded_removed_line(line.as_str().expect("a removed line is text")))
                .collect();
            let pin_calls: Vec<&str> = case["expected"]["calls"]
                .as_array()
                .unwrap_or_else(|| panic!("{name}: the case carries no calls"))
                .iter()
                .map(|call| call.as_str().expect("a call is text"))
                .collect();

            // The recording's own inputs: which of the two events this case
            // raised. `ObserveRemove` (`tools/give-oracle/Program.cs` 1179-1222)
            // reflects the two pinned scene methods for exactly these two flags,
            // and `expected.calls` is what those methods asked the recording rig
            // for, so the two halves of the fixture have to agree before either
            // can be compared with Ferroan.
            let raised = |key: &str| -> bool {
                case["input"][key]
                    .as_bool()
                    .unwrap_or_else(|| panic!("{name}: the case carries no {key}"))
            };
            let raise_folder = raised("raiseFolder");
            let raise_item = raised("raiseItem");

            // 10575-10590: folders first and items after, so the recording's own
            // call order is the order Ferroan's worker keeps, and a call is made
            // for an event that was raised whatever the list held — the pin's
            // scene methods look at no list, and the recording says so for the
            // empty one in `remove-no-ids`.
            let nils = folders.iter().filter(|id| id.is_nil()).count();
            let raised_calls: Vec<&str> = [raise_folder, raise_item]
                .into_iter()
                .zip(["deleteFolders", "deleteItems"])
                .filter_map(|(raised, call)| raised.then_some(call))
                .collect();
            assert_eq!(
                raised_calls, pin_calls,
                "{name}: the events this case raised are the calls the pin made for them, empty lists included"
            );
            let served: Vec<String> = raised_calls
                .iter()
                .map(|call| {
                    let method = if *call == "deleteFolders" {
                        "DELETEFOLDERS"
                    } else {
                        "DELETEITEMS"
                    };
                    format!("METHOD={method}")
                })
                .collect();

            let mock = MockMove::new();
            let client = mock_service(mock.clone()).await;
            // The recording's own principal, which is `remoteClient.AgentId`
            // (1862, 1874) and the circuit's agent and not one the packet named.
            // A case with no ids leaves no line to read one from, and makes no
            // call for Ferroan to read it off either, so this crate's own name
            // for the agent stands in — and the assertion binds it to the
            // recording on every case that has a line, so the stand-in is the
            // recorded agent and not a second one.
            let actor = lines
                .first()
                .map(|(_, principal, _)| *principal)
                .unwrap_or_else(|| fixture_uuid(MOVER));
            if !lines.is_empty() {
                assert_eq!(
                    actor,
                    fixture_uuid(MOVER),
                    "{name}: the rig's agent and the circuit's are one agent"
                );
            }
            perform_remove(
                &RemoveJob {
                    actor,
                    folders: folders.clone(),
                    items: items.clone(),
                    folder_event: raise_folder,
                    item_event: raise_item,
                    slot: MoveSlot::none(),
                },
                &client,
            )
            .await;

            assert_eq!(
                mock.timeline(),
                served,
                "{name}: Ferroan's calls are the ones this packet's events raise, in the order they are raised in"
            );

            let bodies = mock.bodies();
            assert_eq!(
                bodies.len(),
                served.len(),
                "{name}: one request body per call"
            );
            for (body, call) in bodies.iter().zip(&served) {
                let fields = form_fields(body);
                let (verb, key) = if call == "METHOD=DELETEFOLDERS" {
                    ("deleteFolders", "FOLDERS[]")
                } else {
                    ("deleteItems", "ITEMS[]")
                };
                assert_eq!(
                    values(&fields, "PRINCIPAL"),
                    [actor.to_string()],
                    "{name}: the circuit's agent and not an id the packet carried"
                );
                // The recording's lines for this call, in order, and — for the
                // folders only — without the nil ids Ferroan filters out and the
                // pin passes over at `XInventoryService.cs` 608-609.
                let recorded = lines
                    .iter()
                    .filter(|(line_verb, _, _)| line_verb == verb)
                    .filter(|(_, _, id)| verb != "deleteFolders" || !id.is_nil())
                    .map(|(_, _, id)| id.to_string())
                    .collect::<Vec<_>>();
                assert_eq!(
                    values(&fields, key),
                    recorded,
                    "{name}: the ids the service was asked for, in packet order"
                );
            }

            // The second divergence, counted rather than described: the pin's
            // recording carries every nil folder id the packet sent and Ferroan's
            // request carries none of them, on any case.
            let pin_nils = lines
                .iter()
                .filter(|(line_verb, _, id)| line_verb == "deleteFolders" && id.is_nil())
                .count();
            assert_eq!(
                pin_nils, nils,
                "{name}: the pin's recording carries every nil folder id"
            );
            let ferroan_nils = bodies
                .iter()
                .filter(|body| body.contains(&Uuid::nil().to_string()))
                .count();
            assert_eq!(
                ferroan_nils, 0,
                "{name}: and Ferroan's requests carry none of them"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Q911: the create (305) and the four folder ops (273, 274, 275, 285)
    // -----------------------------------------------------------------------

    /// `Constants.EmptyNotecardID` (Pin10 `Constants.cs` 78) and
    /// `Constants.DefaultScriptID` (73), written out here rather than read from
    /// the module's own constants so the assertion is about the pin's numbers and
    /// not about Ferroan's copy of them. A new notecard, script or material names
    /// one of the grid's own documents and none of the three is ever stored.
    const EMPTY_NOTECARD: Uuid = uuid::uuid!("4b6a777d-7bcd-4fc4-b06f-929b21e32925");
    const DEFAULT_SCRIPT: Uuid = uuid::uuid!("2074003b-8d5f-40e5-8b20-581c1c50aedb");

    /// The id the mock asset service answers with when it answers one of its own
    /// ([`AssetAnswer::Replaced`]), and which is never the id a create drew.
    ///
    /// Q911 finding 1: this **is** taken. 218 reads `asset.FullID`, and
    /// `AssetServicesConnector.Store` writes it at 372 whenever the reply parses
    /// as a UUID and is not zero — `AssetBase.ID` forwards to `AssetMetadata.ID`
    /// (211-215) and that setter takes a parseable value into `m_fullid` (321-330),
    /// which `FullID`'s getter returns (303-307). So the item and the 267 name
    /// the service's id, and a worker that kept the drawn one points the item at
    /// an asset nothing holds.
    const REPLACED_ASSET: Uuid = uuid::uuid!("00000000-0000-0000-0000-000009110dea");

    /// What the mock asset service answers a store with, one of the pin's five
    /// outcomes and not Ferroan's.
    #[derive(Clone)]
    enum AssetAnswer {
        /// `AssetService.Store` 188's `return asset.ID`: the database took the
        /// document and the service answers the id it was given, so 368's
        /// `newID != asset.ID` is false and nothing is assigned.
        Echo,
        /// An id of the service's own, which 372 assigns and `AssetBase.cs` 323
        /// takes into `m_fullid`.
        Replaced(Uuid),
        /// 177-180's `UUID.Zero`, the refusal 362-365 reads and returns
        /// `string.Empty` for without assigning anything.
        Zero,
        /// A `<string>` that parses as no UUID. It reaches 368 and is assigned,
        /// but the setter's `UUID.TryParse` at 323 fails and takes it into
        /// `m_id` alone, leaving `FullID` — and 218 — on the drawn id.
        Garbage,
        /// A status that is not a success, which the connector's 353-360 `catch`
        /// turns into the same `null` an empty reply gives.
        Outage,
        /// A `<string>` carrying a default namespace, with an id that would
        /// otherwise be assigned. `WebUtil.cs` 1674 and 1712 deserialize the
        /// reply as a `string` and throw on that namespace however valid the id
        /// inside it is, so the connector's 355 sees no reply and 372 assigns
        /// nothing. This is the shape every mock in the crate answered with
        /// before Q911 finding 1, and the one the review measured against the
        /// pinned serializer.
        Namespaced(Uuid),
        /// A `<string>` carrying an id of the service's own, written in UTF-16LE
        /// with no byte-order mark under a declaration naming `utf-16`. This is
        /// the review's first probe body: `WebUtil.cs` 1712 deserializes the
        /// response stream and .NET's reader takes the encoding from the
        /// document, so 372 assigns the id however the bytes are written.
        Utf16(Uuid),
        /// A `<string>` marked `xsi:nil="true"` and carrying an id of the
        /// service's own, which is the review's second probe body. The reference
        /// answers null from it, 362 reads that as `string.IsNullOrEmpty` and
        /// returns `string.Empty`, and 372 assigns nothing — so the item keeps
        /// the drawn id and not the one inside the element.
        Nil(Uuid),
    }

    /// The creator Q911's tests use. Distinct from [`MOVER`] and from
    /// [`remover`], so a principal read off either of those two constants fails.
    fn creator() -> Uuid {
        Uuid::parse_str("00000000-0000-4000-8000-000000000003").expect("the test's own uuid")
    }

    /// The folder the packet names, which is also the folder the service holds
    /// unless a test seeds another.
    fn packet_folder() -> Uuid {
        Uuid::from_u128(0x911_0100)
    }

    /// The facts a create asks the frame for: a seated creator at a known place
    /// in a region whose id and handle are the test's own, and no environment
    /// module — the pin's null at 229-231, which is what the Settings branch's
    /// first refusal below is reached by.
    fn facts() -> InventoryCreateFacts {
        InventoryCreateFacts {
            present: true,
            position: [256.0, 128.0, 30.0],
            region_id: Uuid::from_u128(0x911_0200),
            region_handle: 1_234_567_890,
            environment: false,
            settings_asset: Uuid::nil(),
        }
    }

    /// One admitted create, built outside the frame's admission and so holding no
    /// place in the bound: [`MoveSlot::none`] frees nothing when it drops, as the
    /// removal jobs above are built.
    fn create(asset_type: i8, inv_type: i8, sub_type: u8) -> CreateJob {
        CreateJob {
            actor: creator(),
            item: CreateItem {
                callback_id: 0x911,
                folder_id: packet_folder(),
                transaction_id: Uuid::nil(),
                next_owner_mask: 0x82_000,
                asset_type,
                inv_type,
                sub_type,
                name: "Q911Item".to_owned(),
                description: "made-by-Q911".to_owned(),
                creation_date: 1_700_000_000,
            },
            // No viewer is attached in this rig, so the job carries no circuit
            // and every post the worker makes is dropped by the frame, as the
            // pin's `OutPacket` with no circuit is (Q912 FIX 6). The tests below
            // read the worker's service calls and the item it built, not the
            // packet.
            circuit: None,
            slot: MoveSlot::none(),
        }
    }

    /// Q911's rig: one mock inventory service over the seven methods a create
    /// and the four folder ops reach, and one mock asset service over the
    /// landmark's store, both on one listener so a test needs one address. Every
    /// request body is recorded in order and every method served is pushed onto
    /// one timeline, as [`MockMove`] does for the two it was built for; an id
    /// read off a body that will not parse is the zero UUID and not a panic
    /// inside the server task.
    #[derive(Clone)]
    struct MockCreate {
        /// The `GETFOLDER` row by folder id. An id the map lacks answers
        /// `RESULT False`, the null the connector folds a missing folder into
        /// (630-648).
        folders: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The folder `GETFOLDERFORTYPE` answers, or none.
        typed: Arc<Mutex<Option<String>>>,
        /// The folder `GETROOTFOLDER` answers, or none.
        root: Arc<Mutex<Option<String>>>,
        /// What every write answers: the knob that turns a served call into the
        /// refusal the pin's warnings and [`CreateEnd::Refused`] read.
        answer: Arc<Mutex<bool>>,
        /// The statuses the served writes answer with, in order, the last of them
        /// repeating once the list runs out and the 200 the connector accepts
        /// when it is empty. Q911 finding 3: a status that is not a success is
        /// the connector's 847 rethrow and not [`MockCreate::answer`]'s `false`,
        /// and the create's three roads stay three only while the mock can tell
        /// them apart. A queue and not one status because an outage that has
        /// recovered by the next request is what turned a failed add into a
        /// second add in another folder.
        write_status: Arc<Mutex<Vec<u16>>>,
        /// The literal body the served writes answer with, which replaces
        /// [`result_reply`] under the same status. Q911 finding 4: a status 200
        /// carrying a document the reader cannot parse is the third road to an
        /// exception and the one `move_folder`'s strict decode is for — the
        /// status road never reaches the reader at all, because `post` refuses a
        /// reply whose status is not a success before it reads a byte.
        write_body: Arc<Mutex<Option<String>>>,
        /// The status `GETFOLDERFORTYPE` answers, `None` for the 200 every
        /// other test in this rig gets. Q911 finding 3's second line: the type
        /// read at 629 throws out of `AddInventoryItem` the way the add at 616
        /// does, because the connector's `GetFolderForType` (190-199) catches
        /// nothing, and a status is the one thing the mock has for saying so.
        type_status: Arc<Mutex<Option<u16>>>,
        timeline: Arc<Mutex<Vec<String>>>,
        recorded: Arc<Mutex<Vec<String>>>,
        /// The assets the landmark's store posted, decoded.
        assets: Arc<Mutex<Vec<ferroan_services::Asset>>>,
        /// What the asset service answers a store with. [`AssetAnswer::Echo`] by
        /// default, which is `AssetService.Store`'s 188 answer on the road where
        /// the database took the document.
        asset_answer: Arc<Mutex<AssetAnswer>>,
        /// The `PURGEFOLDER` every purge waits for, which is the slow or hung
        /// inventory store `region.inventory-purges` is for (Q911 finding 6).
        /// `None` on every test that does not hold one, so the timeline the
        /// replays below compare against the pin's own call list is unchanged.
        /// A watch and not the [`Hold`] a read-back uses, because this bound is
        /// filled by four purges at once and one release has to let all four
        /// through.
        purge_hold: Arc<Mutex<Option<tokio::sync::watch::Receiver<bool>>>>,
    }

    impl MockCreate {
        fn new() -> Self {
            Self {
                folders: Arc::new(Mutex::new(HashMap::new())),
                typed: Arc::new(Mutex::new(None)),
                root: Arc::new(Mutex::new(None)),
                answer: Arc::new(Mutex::new(true)),
                write_status: Arc::new(Mutex::new(Vec::new())),
                write_body: Arc::new(Mutex::new(None)),
                type_status: Arc::new(Mutex::new(None)),
                timeline: Arc::new(Mutex::new(Vec::new())),
                recorded: Arc::new(Mutex::new(Vec::new())),
                assets: Arc::new(Mutex::new(Vec::new())),
                asset_answer: Arc::new(Mutex::new(AssetAnswer::Echo)),
                purge_hold: Arc::new(Mutex::new(None)),
            }
        }

        /// Hold every `PURGEFOLDER` at the service until the sender flips the
        /// watch, or drops, which ends the hold the way a process death would
        /// (Q911 finding 6).
        fn hold_purges(&self) -> tokio::sync::watch::Sender<bool> {
            let (send, held) = tokio::sync::watch::channel(false);
            *lock(&self.purge_hold) = Some(held);
            send
        }

        /// What the asset service answers the landmark's store (Q911 finding 1).
        fn answer_asset_with(&self, answer: AssetAnswer) {
            *lock(&self.asset_answer) = answer;
        }
        /// The folder the service holds for `id`, owned by `owner`.
        fn seed(&self, id: Uuid, owner: Uuid) {
            lock(&self.folders).insert(id, folder_row(id, owner, Uuid::nil(), 3, 1, "Q911Fixture"));
        }
        /// The folder the service holds for `id`, with the row the caller built.
        /// [`MockCreate::seed`] is Q911's own fixed row and serves Q911's own
        /// cases; a fixture replay seats the row the recording names, because 666
        /// and 683 read it and 669-671 and 686 mutate what they read, so the row a
        /// write carries is the seeded one with three fields over it.
        fn seed_row(&self, id: Uuid, row: String) {
            lock(&self.folders).insert(id, row);
        }
        /// The request bodies, in order.
        fn bodies(&self) -> Vec<String> {
            lock(&self.recorded).clone()
        }
        /// The methods served, in order, each carrying the id it read when it
        /// read one.
        fn timeline(&self) -> Vec<String> {
            lock(&self.timeline).clone()
        }
        /// One method's request bodies, in order.
        fn of_method(&self, method: &str) -> Vec<String> {
            self.bodies()
                .into_iter()
                .filter(|body| field_of(&form_fields(body), "METHOD") == method)
                .collect()
        }
        /// The one asset the landmark's store posted.
        fn stored_asset(&self) -> ferroan_services::Asset {
            lock(&self.assets).first().cloned().expect("the store")
        }
    }

    /// The `GETFOLDER`, `GETFOLDERFORTYPE` and `GETROOTFOLDER` row the connector
    /// reads at 630-648, 190-199 and 180-188: the six fields `build_folder`
    /// takes, in the document's own order.
    fn folder_row(
        id: Uuid,
        owner: Uuid,
        parent: Uuid,
        type_code: i32,
        version: i32,
        name: &str,
    ) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List"><ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>{version}</Version><Name>{name}</Name><Owner>{owner}</Owner><ID>{id}</ID></folder></ServerResponse>"#
        )
    }

    /// One field of a parsed body, empty when the body does not carry it.
    fn field_of(fields: &[(String, String)], key: &str) -> String {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }

    /// The two mock services, and the clients the module is given.
    async fn create_service(mock: MockCreate) -> (InventoryClient, AssetClient) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let assets = {
            let mock = mock.clone();
            axum::routing::post(move |request: axum::extract::Request| {
                let mock = mock.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let decoded = ferroan_services::decode_asset(&bytes)
                        .unwrap_or_else(|error| panic!("the stored asset decodes: {error}"));
                    lock(&mock.timeline).push("METHOD=STOREASSET".to_owned());
                    lock(&mock.assets).push(decoded.asset.clone());
                    // The answers `AssetServicesConnector.Store` can read, each
                    // in the document `AssetServerPostHandler.cs` 108-112 writes
                    // for it — and the three that are not that document at all,
                    // whose whole point is a reply the pin's serializer reads
                    // differently or throws on.
                    let (status, body) = match lock(&mock.asset_answer).clone() {
                        AssetAnswer::Echo => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::serializer_document(&decoded.asset.id.to_string())
                                .into_bytes(),
                        ),
                        AssetAnswer::Replaced(id) => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::serializer_document(&id.to_string()).into_bytes(),
                        ),
                        AssetAnswer::Zero => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::serializer_document(&Uuid::nil().to_string())
                                .into_bytes(),
                        ),
                        AssetAnswer::Garbage => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::serializer_document("not-a-uuid").into_bytes(),
                        ),
                        AssetAnswer::Outage => (
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            Vec::new(),
                        ),
                        // The namespaced root `XmlSerializer(typeof(string))`
                        // refuses, carrying an id that is valid and would
                        // otherwise be assigned at 372.
                        AssetAnswer::Namespaced(id) => (
                            axum::http::StatusCode::OK,
                            format!(
                                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<string xmlns=\"http://schemas.microsoft.com/2003/10/Serialization/\">{id}</string>"
                            )
                            .into_bytes(),
                        ),
                        // The review's first probe: the same document the pin's
                        // writer writes, encoded UTF-16LE under a declaration
                        // naming `utf-16`, with no byte-order mark. The builder
                        // is `remote_asset`'s and the bytes it writes are tied to
                        // the recorded row by
                        // `the_fixture_carries_the_two_bodies_the_review_names`.
                        AssetAnswer::Utf16(id) => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::utf16le(&crate::remote_asset::probe_utf16_document(
                                &id.to_string(),
                            )),
                        ),
                        // The review's second probe: a UTF-8 `<string>` marked
                        // `xsi:nil="true"`, carrying an id that is valid and
                        // would otherwise be assigned at 372.
                        AssetAnswer::Nil(id) => (
                            axum::http::StatusCode::OK,
                            crate::remote_asset::probe_nil_document(&id.to_string()).into_bytes(),
                        ),
                    };
                    (status, body).into_response()
                }
            })
        };
        let inventory = {
            let mock = mock.clone();
            axum::routing::post(move |request: axum::extract::Request| {
                let mock = mock.clone();
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    lock(&mock.recorded).push(body.clone());
                    let fields = form_fields(&body);
                    let asked = |key: &str| {
                        Uuid::parse_str(&field_of(&fields, key)).unwrap_or_else(|_| Uuid::nil())
                    };
                    let (status, reply) = match field_of(&fields, "METHOD").as_str() {
                        "GETFOLDER" => {
                            let id = asked("ID");
                            lock(&mock.timeline).push(format!("METHOD=GETFOLDER:{id}"));
                            let row = lock(&mock.folders).get(&id).cloned();
                            (
                                axum::http::StatusCode::OK,
                                row.unwrap_or_else(|| result_reply(false)),
                            )
                        }
                        "GETFOLDERFORTYPE" => {
                            lock(&mock.timeline).push("METHOD=GETFOLDERFORTYPE".to_owned());
                            let row = lock(&mock.typed).clone();
                            // 629's read is on `post_raw_stream`, so a status
                            // that is not a success is `InventoryError::Transport`
                            // and not `Ok(None)` — the throw the pin's 190-199
                            // lets escape and not 630's null folder.
                            let status = match *lock(&mock.type_status) {
                                Some(code) => axum::http::StatusCode::from_u16(code)
                                    .unwrap_or(axum::http::StatusCode::SERVICE_UNAVAILABLE),
                                None => axum::http::StatusCode::OK,
                            };
                            (status, row.unwrap_or_else(|| result_reply(false)))
                        }
                        "GETROOTFOLDER" => {
                            lock(&mock.timeline).push("METHOD=GETROOTFOLDER".to_owned());
                            let row = lock(&mock.root).clone();
                            (
                                axum::http::StatusCode::OK,
                                row.unwrap_or_else(|| result_reply(false)),
                            )
                        }
                        served => {
                            lock(&mock.timeline).push(format!("METHOD={served}"));
                            // The purge this test holds open at the service
                            // (Q911 finding 6): the request is on the timeline
                            // before the wait and its end is marked after it, so
                            // a test can tell a purge that reached the store from
                            // one the store has answered. The marker is pushed
                            // only under a hold, which is why the timeline every
                            // other test in this module compares carries
                            // `METHOD=PURGEFOLDER` alone. The guard ends before
                            // the await, as `MockMove`'s read-back hold ends its
                            // own, so no other request waits on the mock's cell.
                            if served == "PURGEFOLDER" {
                                let held = lock(&mock.purge_hold).clone();
                                if let Some(mut held) = held {
                                    while !*held.borrow_and_update() {
                                        if held.changed().await.is_err() {
                                            break;
                                        }
                                    }
                                    lock(&mock.timeline).push("METHOD=PURGEFOLDER:DONE".to_owned());
                                }
                            }
                            // 503 and every other failure the connector's
                            // `MakePostDicRequest` rethrows at 847, against the
                            // 200 a `<RESULT>False</RESULT>` rides. One entry
                            // answers every write with itself and two answer the
                            // first and then the second for the rest.
                            let code = {
                                let mut queue = lock(&mock.write_status);
                                if queue.len() > 1 {
                                    Some(queue.remove(0))
                                } else {
                                    queue.first().copied()
                                }
                            };
                            let status = match code {
                                Some(code) => axum::http::StatusCode::from_u16(code)
                                    .unwrap_or(axum::http::StatusCode::SERVICE_UNAVAILABLE),
                                None => axum::http::StatusCode::OK,
                            };
                            // The injected body, when there is one, under the
                            // same status and the same framing: axum gives a
                            // `(status, String)` reply its `Content-Length`,
                            // which is the length framing the pin's gate at 838
                            // lets through to the reader at 841 and the one
                            // `fixtures/inventory-move-reply`'s
                            // `move-truncated` recorded.
                            let body = lock(&mock.write_body)
                                .clone()
                                .unwrap_or_else(|| result_reply(*lock(&mock.answer)));
                            (status, body)
                        }
                    };
                    (status, reply).into_response()
                }
            })
        };
        let app = axum::Router::new()
            .route("/xinventory", inventory)
            .route("/assets/", assets);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        (
            InventoryClient::new(&base, http.clone()).expect("the mock service has a uri"),
            AssetClient::new(&base, http).expect("the mock asset service has a uri"),
        )
    }

    /// Q911 finding 3: a service exception is not a refusal, and the create's
    /// roads stay three.
    ///
    /// `Scene.AddInventoryItem` (`Scene.Inventory.cs` 613-672) asks the service at
    /// 616 and walks 625's fallback only when that answers — 628-629's type folder,
    /// 639's root — and asks a second time at 652. Nothing between them catches:
    /// the connector's `AddItem` (413-446) catches nothing, `MakePostDicRequest`
    /// logs and rethrows at 847, and a throw from 616 escapes the method before 625
    /// is reached. The create's own body has no `catch` either — 1775's `if`
    /// (`Scene.Inventory.cs` 1774-1786) is bare — and neither does
    /// `HandleCreateInventoryItem` (`LLClientView.cs` 10411-10427), so the throw
    /// leaves the packet handler and the creator is told nothing at all.
    ///
    /// What folding the two together cost is what the review saw: a 503 on the
    /// first add became a second add and a create that landed in a folder the
    /// packet never asked for — the root, and over an asset type whose
    /// `Enum.IsDefined` 628 answers false for, which is why the first half's job
    /// carries 4 and not 7. The control in the second half is the road that has
    /// to keep working — a 200 carrying `<RESULT>False</RESULT>`, which is 616's
    /// false and the one answer 625 follows — over the same rig and the same inv
    /// type, so what the first half shows is the exception's effect and not the
    /// rig's.
    ///
    /// The expectation is the pin's source read at the lines above, not a
    /// recording: nothing in `tools/` covers an add whose service threw, and a
    /// capture would carry one grid's outage and no second add to compare with.
    /// The reply half is `create_job`'s `CreateEnd::Nothing` arm, which posts
    /// nothing and frees the job's place; that a 267 does arrive on the road that
    /// makes one is `main.rs`'s `a_packet_305_over_a_real_circuit_stores_the_item_
    /// and_answers_the_267`.
    #[tokio::test]
    async fn a_service_failure_ends_the_create_and_a_refusal_walks_the_fallback() {
        let root = Uuid::from_u128(0x911_0102);

        // The exception, in the shape the review measured: an outage on the
        // first request that has recovered by the second, over an asset type 628's
        // `Enum.IsDefined` is false for, so the walk the pin makes goes straight
        // to the root at 639. The root is seeded and would be found, and the
        // second write would be answered, so a worker that folded the throw into
        // a refusal makes the second add and places the item in a folder the
        // packet never asked for.
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        *lock(&mock.root) = Some(folder_row(root, creator(), Uuid::nil(), 0, 1, "Root"));
        *lock(&mock.write_status) = vec![503, 200];
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(4, 7, 0), facts(), &client, None).await {
            CreateEnd::Nothing => {}
            CreateEnd::Made(item) => {
                panic!(
                    "the service threw at 616 and the item was made in {}",
                    item.folder
                )
            }
            CreateEnd::Refused(item) => {
                panic!(
                    "the service threw at 616, which is not 1779's refusal, and the item was placed in {}",
                    item.folder
                )
            }
        }
        assert_eq!(
            mock.timeline(),
            vec!["METHOD=ADDITEM".to_owned()],
            "616's throw escaped before 625, so neither 629's type folder nor 639's root was asked for and there was no second add at 652"
        );

        // The refusal: the same rig and the same job with the service answering
        // what it answers when its database would not take the document. 616 is
        // false, 625 is reached, the type folder is found and the item is placed
        // there — and 1779-1785's alert is the answer the creator gets.
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        *lock(&mock.root) = Some(folder_row(root, creator(), Uuid::nil(), 0, 1, "Root"));
        let typed = Uuid::from_u128(0x911_0103);
        *lock(&mock.typed) = Some(folder_row(typed, creator(), Uuid::nil(), 3, 1, "Typed"));
        *lock(&mock.answer) = false;
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(7, 7, 0), facts(), &client, None).await {
            CreateEnd::Refused(item) => {
                assert_eq!(
                    item.folder, typed,
                    "629's type folder, which 631-634 moves the item into"
                )
            }
            CreateEnd::Made(item) => panic!("the service refused the add: {}", item.id),
            CreateEnd::Nothing => panic!("a refused add is not a `Nothing`"),
        }
        assert_eq!(
            mock.timeline(),
            vec![
                "METHOD=ADDITEM".to_owned(),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=ADDITEM".to_owned(),
            ],
            "616's false walks 628-629's type folder and 652's second add, and the root at 639 is never reached because 630's folder is not null"
        );
    }

    /// Q911 finding 3's second line: the type folder's failure ends the create
    /// before 639's root is asked for.
    ///
    /// 629's `GetFolderForType` sits inside 625's fallback and the connector's
    /// `GetFolderForType` (190-199) catches nothing, so its throw escapes
    /// `AddInventoryItem` exactly as 616's add does — before the root at 639,
    /// before the second add at 652, and out of the packet handler behind it.
    /// The reviewed shape folded it into `None` with a warning, which is 630's
    /// `folder is null` state and not the pin's: the create went on to the root
    /// and placed the item there, in a folder the packet never asked for.
    ///
    /// The first add is answered `false` and not thrown at, because 625 is
    /// reached only when 616 answers — a throw at 616 never gets as far as 629,
    /// and the test above is that road. The typed folder is seeded anyway: under
    /// a mutation that dropped the status and kept the fold, the item would land
    /// in it rather than in the root, and the assertion below reddens either way
    /// instead of one carrying the whole witness.
    ///
    /// The expectation is the pin's source read at those lines, not a recording:
    /// nothing in `tools/` covers a folder read that threw inside a create's
    /// fallback.
    #[tokio::test]
    async fn a_type_folder_failure_ends_the_create_before_the_root_is_asked() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let root = Uuid::from_u128(0x911_0102);
        *lock(&mock.root) = Some(folder_row(root, creator(), Uuid::nil(), 0, 1, "Root"));
        *lock(&mock.typed) = Some(folder_row(
            Uuid::from_u128(0x911_0103),
            creator(),
            Uuid::nil(),
            3,
            1,
            "Typed",
        ));
        // Asset type 7 is inside `folder_type_defined`'s table, so 629 is asked.
        *lock(&mock.answer) = false;
        *lock(&mock.type_status) = Some(503);
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(7, 7, 0), facts(), &client, None).await {
            CreateEnd::Nothing => {}
            CreateEnd::Made(item) => panic!(
                "the type folder threw at 629 and the item was made in {}; the pin reached neither the root nor a second add",
                item.folder
            ),
            CreateEnd::Refused(item) => panic!(
                "the type folder threw at 629, which is not 1779's refusal, and the item was placed in {}",
                item.folder
            ),
        }
        assert_eq!(
            mock.timeline(),
            vec![
                "METHOD=ADDITEM".to_owned(),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
            ],
            "629's throw escaped before 639, so the root was never asked for and 652's second add was never made"
        );
    }

    /// 254's branch: a new notecard names the grid's empty document, takes no
    /// flags and no masks of its own, and is stored under the folder the packet
    /// named. [`perform_create`] is the switch and the tail call and nothing
    /// before them, so the gate's read is not among the requests below; the test
    /// that holds the gate and the create together is
    /// [`a_missing_folder_falls_back_to_the_folders_of_its_type_and_the_item_keeps_the_packets`].
    #[tokio::test]
    async fn a_notecard_create_names_the_empty_document_and_stores_under_the_packets_folder() {
        let mock = MockCreate::new();
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(7, 7, 0), facts(), &client, None).await {
            CreateEnd::Made(item) => {
                assert_eq!(
                    item.asset_id, EMPTY_NOTECARD,
                    "254: `Constants.EmptyNotecardID`"
                );
                assert_eq!(item.folder, packet_folder(), "1763: the packet's folder");
                assert_eq!(item.owner, creator(), "1753");
                assert_eq!(
                    item.creator_id,
                    creator().to_string(),
                    "1754, in all six calls"
                );
                assert!(item.creator_data.is_empty(), "1755, in all six");
                assert_eq!(item.name, "Q911Item", "1758");
                assert_eq!(item.description, "made-by-Q911", "1759");
                assert_eq!(
                    item.flags, 0,
                    "224-287's switch leaves a notecard's at zero"
                );
                assert_eq!(item.asset_type, 7, "1761");
                assert_eq!(item.inv_type, 7, "1762");
                assert_eq!(item.current_permissions, PERM_ALL_AND_EXPORT, "1764");
                assert_eq!(item.next_permissions, 0x82_000, "1765, the packet's own");
                assert_eq!(
                    item.everyone_permissions, 0,
                    "1766, zero outside the landmark branch"
                );
                assert_eq!(
                    item.group_permissions, 0,
                    "1767, zero outside the landmark branch"
                );
                assert_eq!(item.base_permissions, PERM_ALL_AND_EXPORT, "1768");
                assert_eq!(item.creation_date, 1_700_000_000, "1769, the decode's date");
                assert_eq!(item.experience_id, Uuid::nil(), "1770");
                assert_eq!(item.group_id, Uuid::nil(), "the literal does not name it");
                assert!(!item.group_owned, "the literal does not name it");
                assert_eq!(item.sale_price, 0);
                assert_eq!(item.sale_type, 0);
            }
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a notecard create always makes an item"),
        }
        assert_eq!(
            mock.timeline(),
            vec!["METHOD=ADDITEM".to_owned()],
            "1775's add and nothing before it, the gate being the caller's"
        );
        let stored = form_fields(&mock.bodies()[0]);
        assert_eq!(values(&stored, "AssetID"), [EMPTY_NOTECARD.to_string()]);
        assert_eq!(values(&stored, "Name"), ["Q911Item"]);
        assert_eq!(values(&stored, "Owner"), [creator().to_string()]);
        assert_eq!(values(&stored, "Folder"), [packet_folder().to_string()]);
        assert_eq!(values(&stored, "CurrentPermissions"), ["647168"]);
        assert_eq!(values(&stored, "BasePermissions"), ["647168"]);
        assert_eq!(values(&stored, "NextPermissions"), ["532480"]);
    }

    /// 250-251's branch: a new script names the grid's default script asset, and
    /// the viewer's `WearableType` reaches nothing. The pin asks whether a loaded
    /// engine takes the viewer's compile target and clears the word with
    /// `WithTarget` whatever it answers (233-241 over `ScriptCompileTarget.cs`
    /// 156-165), and no engine in the pin takes one, so the flags come back zero
    /// for every subtype.
    #[tokio::test]
    async fn a_script_create_names_the_default_script_and_ignores_the_viewers_subtype() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        // A subtype of 3, which the pin would read as a compile target were any
        // engine to take one.
        match perform_create(&create(10, 10, 3), facts(), &client, None).await {
            CreateEnd::Made(item) => {
                assert_eq!(
                    item.asset_id, DEFAULT_SCRIPT,
                    "250: `Constants.DefaultScriptID`"
                );
                assert_eq!(item.flags, 0, "233-241 clears the asked target");
                assert_eq!(item.asset_type, 10, "1761");
                assert_eq!(item.inv_type, 10, "1762");
            }
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a script create always makes an item"),
        }
    }

    /// 205-223's branch, the one that stores: the asset is drawn, stored and
    /// named by the item, the two masks are the branch's alone, and the text is
    /// the pin's format string over the three facts the frame answered.
    ///
    /// The expectation is the pin's source at Pin10 `7dbaf74dd6`, read at the
    /// lines named below and not decoded from anything Ferroan wrote:
    /// `AssetServicesConnector.cs` 352-377, `AssetBase.cs` 202-215 and
    /// 303-331, `AssetService.cs` 170-189 and `InventoryAccessModule.cs`
    /// 214-221. This case is the echo — `AssetService.Store` 188's
    /// `return asset.ID` — where 368's `newID != asset.ID` is false, nothing is
    /// assigned at 372, and the item names the id `CreateAsset` drew. The two
    /// cases below it cover the answers that do assign.
    #[tokio::test]
    async fn a_landmark_create_stores_the_asset_and_names_the_id_the_service_took() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, assets) = create_service(mock.clone()).await;
        let made = match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
            CreateEnd::Made(item) => item,
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a landmark create always makes an item"),
        };
        assert_eq!(
            mock.timeline(),
            vec!["METHOD=STOREASSET".to_owned(), "METHOD=ADDITEM".to_owned()],
            "214's store and then 1775's add, the gate's read having been made by the caller"
        );
        let drawn = mock.stored_asset().id;
        assert_ne!(
            made.asset_id,
            Uuid::nil(),
            "218's drawn id, not `UUID.Zero`"
        );
        assert_ne!(
            made.asset_id, REPLACED_ASSET,
            "the service echoed the id it was given (188), so 368 assigns nothing and 218 reads the drawn id"
        );
        let stored = mock.stored_asset();
        assert_eq!(
            String::from_utf8_lossy(&stored.data),
            "Landmark version 2\nregion_id 00000000-0000-0000-0000-000009110200\nlocal_pos 256 128 30\nregion_handle 1234567890\n",
            "207-210's text: the pin's format string over the region id, the position and the handle"
        );
        assert_eq!(
            stored.name, "Q911Item",
            "209-210's two `out` parameters are both empty, so the name is the packet's"
        );
        assert_eq!(stored.description, "made-by-Q911");
        assert_eq!(stored.creator_id, creator().to_string(), "214's key scope");
        assert_eq!(stored.type_code, 12, "1651: the packet's asset type");
        assert_eq!(made.everyone_permissions, PERM_ALL_AND_EXPORT_NO_MOD, "212");
        assert_eq!(made.group_permissions, PERM_ALL_AND_EXPORT, "211");
        assert_eq!(made.current_permissions, PERM_ALL_AND_EXPORT, "1764");
        assert_eq!(made.base_permissions, PERM_ALL_AND_EXPORT, "1768");
        assert_eq!(made.asset_type, 12, "1761, passed on unchanged");
        assert_eq!(made.inv_type, 3, "1762");
        let added = form_fields(&mock.of_method("ADDITEM")[0]);
        assert_eq!(
            values(&added, "AssetID"),
            [drawn.to_string()],
            "the add carries the id the service took"
        );
        assert_eq!(
            values(&added, "AssetID"),
            [create_update_item(&made).asset_id.to_string()],
            "and the 267's block carries the same, `create_update_item` copying the item's own"
        );
    }

    /// Q911 finding 1: a service that answers an id of its own replaces the one
    /// `CreateAsset` drew, and 218 reads the replacement.
    ///
    /// The pin's lines are `AssetServicesConnector.cs` 362-377 — 368's
    /// `newID != asset.ID` true, 372's `asset.ID = newID` under the comment at
    /// 370-371 about old asset servers — and `AssetBase.cs` 303-331, where
    /// `AssetMetadata.ID`'s setter takes a value that parses as a UUID into
    /// `m_fullid` (323-327) and `FullID`'s getter returns that field (305).
    /// `AssetBase.ID` and `AssetBase.FullID` forward to the same metadata
    /// (202-215), so the two are not independent and an item left on the drawn id
    /// points at an asset the service never took.
    #[tokio::test]
    async fn a_landmark_create_names_the_id_the_service_replaced() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        mock.answer_asset_with(AssetAnswer::Replaced(REPLACED_ASSET));
        let (client, assets) = create_service(mock.clone()).await;
        let made = match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
            CreateEnd::Made(item) => item,
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a landmark create always makes an item"),
        };
        assert_eq!(
            made.asset_id, REPLACED_ASSET,
            "218 reads `asset.FullID`, which 372's assignment moved onto the service's id"
        );
        assert_ne!(
            made.asset_id,
            mock.stored_asset().id,
            "the asset that was stored carries the drawn id, and the item does not name it"
        );
        let added = form_fields(&mock.of_method("ADDITEM")[0]);
        assert_eq!(
            values(&added, "AssetID"),
            [REPLACED_ASSET.to_string()],
            "1775's add carries the replacement, so the item the service holds names it"
        );
        assert_eq!(
            create_update_item(&made).asset_id,
            REPLACED_ASSET,
            "and 1777's 267 carries it too, the block copying the item's own field"
        );
    }

    /// Q911 finding 1's other half: the three answers that assign nothing leave
    /// the item on the id `CreateAsset` drew. Each is a road the pin's own lines
    /// name — `AssetService.cs` 177-180's `UUID.Zero` read by 362-365, a reply
    /// that parses as no UUID and so fails the setter's `TryParse` at 323 and
    /// lands in `m_id` alone, and `AssetServicesConnector.cs` 353-360's `catch`
    /// answering `null` for a service that could not answer at all.
    #[tokio::test]
    async fn a_landmark_create_keeps_the_drawn_id_when_the_service_answers_nothing() {
        for (what, answer) in [
            ("the database would not take it", AssetAnswer::Zero),
            ("the reply is not a uuid", AssetAnswer::Garbage),
            ("the service could not answer", AssetAnswer::Outage),
        ] {
            let mock = MockCreate::new();
            mock.seed(packet_folder(), creator());
            mock.answer_asset_with(answer);
            let (client, assets) = create_service(mock.clone()).await;
            let made =
                match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
                    CreateEnd::Made(item) => item,
                    CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
                    CreateEnd::Nothing => panic!("a landmark create always makes an item"),
                };
            assert_eq!(
                made.asset_id,
                mock.stored_asset().id,
                "{what}: 218 reads the id the asset still carries"
            );
            assert_ne!(made.asset_id, Uuid::nil(), "{what}: not `UUID.Zero`");
            assert_ne!(
                made.asset_id, REPLACED_ASSET,
                "{what}: the service's id never reaches the item"
            );
        }
    }

    /// Q911 finding 1's fix over the shape the review measured. A `<string>`
    /// carrying a default namespace is a document `XmlSerializer(typeof(string))`
    /// throws on at `WebUtil.cs` 1674 and 1712, however valid the id inside it
    /// is, so the connector's 355 sees no reply, 372 assigns nothing, and 218
    /// leaves the item — and so the 267 — on the id `CreateAsset` drew.
    ///
    /// The decoder this replaced took the first literal `<string` element it
    /// found and no namespace at all, so the same reply parsed and moved the
    /// item onto [`REPLACED_ASSET`]: an asset no service holds, named by an item
    /// the viewer was told was made.
    #[tokio::test]
    async fn a_landmark_create_keeps_the_drawn_id_when_the_reply_is_a_document_the_serializer_refuses()
     {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        mock.answer_asset_with(AssetAnswer::Namespaced(REPLACED_ASSET));
        let (client, assets) = create_service(mock.clone()).await;
        let made = match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
            CreateEnd::Made(item) => item,
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a landmark create always makes an item"),
        };
        assert_eq!(
            made.asset_id,
            mock.stored_asset().id,
            "218 reads the id the asset still carries, which is the drawn one"
        );
        assert_ne!(
            made.asset_id, REPLACED_ASSET,
            "a document the serializer refuses assigns nothing at 372"
        );
        let added = form_fields(&mock.of_method("ADDITEM")[0]);
        assert_eq!(
            values(&added, "AssetID"),
            [made.asset_id.to_string()],
            "1775's add carries the drawn id"
        );
        assert_eq!(
            create_update_item(&made).asset_id,
            made.asset_id,
            "and 1777's 267 carries it too, the block copying the item's own field"
        );
    }

    /// The review's first probe, over the landmark path: a replacement UUID
    /// serialized as a UTF-16 string document.
    ///
    /// `WebUtil.cs` 1712 hands the response stream to
    /// `XmlSerializer(typeof(string)).Deserialize`, and .NET's reader takes the
    /// encoding from the document — the byte-order mark, failing that the
    /// declaration's `encoding` name, failing that a null-byte sniff — so the
    /// connector's 355 sees the id, 368 finds it differs and 372 assigns it. The
    /// expectation is the pin's own reader over the served bytes, and those bytes
    /// are `fixtures/asset/store-replies.json`'s
    /// `utf16le-declaration-no-mark-replacement` row: the builder below writes
    /// them and `the_fixture_carries_the_two_bodies_the_review_names` in
    /// `remote_asset.rs` ties the builder to the row.
    #[tokio::test]
    async fn a_landmark_create_names_the_id_a_utf16_reply_replaces() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        mock.answer_asset_with(AssetAnswer::Utf16(REPLACED_ASSET));
        let (client, assets) = create_service(mock.clone()).await;
        let made = match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
            CreateEnd::Made(item) => item,
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a landmark create always makes an item"),
        };
        assert_eq!(
            made.asset_id, REPLACED_ASSET,
            "the encoding of the reply does not change what 372 assigns"
        );
        assert_ne!(
            made.asset_id,
            mock.stored_asset().id,
            "the asset that was stored carries the drawn id, and the item does not name it"
        );
        let added = form_fields(&mock.of_method("ADDITEM")[0]);
        assert_eq!(
            values(&added, "AssetID"),
            [REPLACED_ASSET.to_string()],
            "1775's add carries the replacement"
        );
    }

    /// The review's second probe, over the landmark path: a UTF-8 `<string>`
    /// marked `xsi:nil="true"` and carrying a UUID.
    ///
    /// The reference answers null from it, which the connector reads at 362's
    /// `string.IsNullOrEmpty(newID)` and returns `string.Empty` for without
    /// reaching 368 or 372 — so 218 leaves the item on the id `CreateAsset` drew
    /// and not on the one inside the element. Recorded in
    /// `fixtures/asset/store-replies.json` as `nil-replacement`, which
    /// `remote_asset.rs`'s nil builder writes and
    /// `the_fixture_carries_the_two_bodies_the_review_names` ties to that row,
    /// and the value rule beside it: `nil="1"` is the same answer and
    /// `nil="false"` is not.
    #[tokio::test]
    async fn a_landmark_create_keeps_the_drawn_id_when_the_reply_element_is_nil() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        mock.answer_asset_with(AssetAnswer::Nil(REPLACED_ASSET));
        let (client, assets) = create_service(mock.clone()).await;
        let made = match perform_create(&create(12, 3, 0), facts(), &client, Some(&assets)).await {
            CreateEnd::Made(item) => item,
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a landmark create always makes an item"),
        };
        assert_eq!(
            made.asset_id,
            mock.stored_asset().id,
            "218 reads the id the asset still carries, which is the drawn one"
        );
        assert_ne!(
            made.asset_id, REPLACED_ASSET,
            "a nil element assigns nothing at 372, however valid the id inside it is"
        );
        assert_ne!(made.asset_id, Uuid::nil(), "not `UUID.Zero`");
        let added = form_fields(&mock.of_method("ADDITEM")[0]);
        assert_eq!(
            values(&added, "AssetID"),
            [made.asset_id.to_string()],
            "1775's add carries the drawn id"
        );
    }

    /// 226-238's branch: the viewer's subtype is the item's flags and the item is
    /// made over the environment module's default asset.
    #[tokio::test]
    async fn a_settings_create_takes_its_subtype_into_the_flags_and_names_the_modules_asset() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        let default = Uuid::from_u128(0x911_0300);
        let mut facts = facts();
        facts.environment = true;
        facts.settings_asset = default;
        match perform_create(&create(56, 56, 3), facts, &client, None).await {
            CreateEnd::Made(item) => {
                assert_eq!(
                    item.flags, 3,
                    "228: the viewer's subtype is the item's flags"
                );
                assert_eq!(item.asset_id, default, "239: the module's default asset");
                assert_eq!(item.asset_type, 56, "1761");
                assert_eq!(item.inv_type, 56, "1762");
            }
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("a served Settings create makes an item"),
        }
    }

    /// 229-231: a region with no `IEnvironmentModule` — the pin's null — stops the
    /// Settings branch with no word and no item, and spends no request.
    #[tokio::test]
    async fn a_settings_create_with_no_environment_module_makes_no_item_and_spends_no_request() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        let facts = facts();
        assert!(
            matches!(
                perform_create(&create(56, 56, 3), facts, &client, None).await,
                CreateEnd::Nothing
            ),
            "229-231 answers no item and says nothing"
        );
        assert!(
            mock.bodies().is_empty(),
            "the branch stops before 1775's add: {:?}",
            mock.bodies()
        );
    }

    /// 232-238: a module that answers `UUID.Zero` for the subtype earns the error
    /// line and no item, and again spends no request.
    #[tokio::test]
    async fn a_settings_create_whose_module_has_no_default_asset_makes_no_item() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        let mut facts = facts();
        facts.environment = true;
        facts.settings_asset = Uuid::nil();
        assert!(
            matches!(
                perform_create(&create(56, 56, 3), facts, &client, None).await,
                CreateEnd::Nothing
            ),
            "233-238 answers no item"
        );
        assert!(
            mock.bodies().is_empty(),
            "the branch stops before 1775's add: {:?}",
            mock.bodies()
        );
    }

    /// 182-183: a folder another agent holds stops the create with no word and no
    /// further request. The gate runs before anything is asked of the frame, so a
    /// create the pin would refuse costs Ferroan no read of the scene either.
    #[tokio::test]
    async fn a_folder_another_agent_holds_stops_the_create_after_one_read() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), Uuid::from_u128(0x911_0999));
        let (client, _assets) = create_service(mock.clone()).await;
        assert!(
            !folder_admits(&client, creator(), packet_folder(), 7).await,
            "the row the service holds is another agent's"
        );
        assert_eq!(
            mock.timeline(),
            vec![format!("METHOD=GETFOLDER:{}", packet_folder())],
            "the one read 173 makes, and nothing after it"
        );
    }

    /// 175-180: a folder id the service has no row for falls back to the
    /// principal's folder of the type when `Enum.IsDefined(typeof(FolderType),
    /// invType)` holds — and the resolved folder still never reaches the item,
    /// which is stored under the id the packet carried and leaves the placement to
    /// [`add_inventory_item`]'s fallback.
    #[tokio::test]
    async fn a_missing_folder_falls_back_to_the_folders_of_its_type_and_the_item_keeps_the_packets()
    {
        let mock = MockCreate::new();
        let typed = Uuid::from_u128(0x911_0101);
        *lock(&mock.typed) = Some(folder_row(typed, creator(), Uuid::nil(), 7, 1, "Notecards"));
        let (client, _assets) = create_service(mock.clone()).await;
        assert!(
            folder_admits(&client, creator(), packet_folder(), 7).await,
            "the type folder the service holds is the creator's own"
        );
        assert!(matches!(
            perform_create(&create(7, 7, 0), facts(), &client, None).await,
            CreateEnd::Made(_)
        ));
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{}", packet_folder()),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=ADDITEM".to_owned(),
            ],
            "173's read, 177's fallback, then 1775's add"
        );
        let stored = form_fields(mock.bodies().last().expect("the add"));
        assert_eq!(
            values(&stored, "Folder"),
            [packet_folder().to_string()],
            "the packet's folder and not the type folder 177 resolved"
        );
    }

    /// 1773-1774: an animation set's five permission words are narrowed by
    /// `AnimationSet.enforceItemPermitions` (`AnimationSet.cs` 59-85), whose
    /// creator arm takes `bp` from `createBasePermitions` (39) and `np` from
    /// `createNextPermitions` (40). No other inventory type takes this road.
    #[tokio::test]
    async fn an_animation_set_create_narrows_the_five_permission_words() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(4, 96, 0), facts(), &client, None).await {
            CreateEnd::Made(item) => {
                assert_eq!(
                    item.base_permissions,
                    PERM_ALL_AND_EXPORT & PERM_ALL,
                    "1773: `bp` from `createBasePermitions`"
                );
                assert_eq!(
                    item.current_permissions,
                    PERM_ALL_AND_EXPORT & PERM_ALL,
                    "1773: the same word narrowed"
                );
                assert_eq!(
                    item.next_permissions,
                    0x82_000 & (PERM_COPY | PERM_MODIFY),
                    "1774: `np` from `createNextPermitions`"
                );
                assert_eq!(item.group_permissions, 0, "1774's second narrowing");
                assert_eq!(item.everyone_permissions, 0, "1774's second narrowing");
                assert_eq!(item.asset_id, Uuid::nil(), "291: the switch's default arm");
            }
            CreateEnd::Refused(item) => panic!("the add was served: {}", item.id),
            CreateEnd::Nothing => panic!("an animation set create makes an item"),
        }
    }

    /// A refused add: 1775's `AddInventoryItem` answers false and the caller's
    /// `CreateEnd::Refused` is the alert and the warning, so the item is not
    /// reported as made. The folder the fallback folded it into is the one a
    /// 267 would carry (1777), and this witnesses the fold and not the answer.
    #[tokio::test]
    async fn a_refused_add_is_a_refusal_and_the_item_is_folded_into_the_root_folder() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let root = Uuid::from_u128(0x911_0102);
        *lock(&mock.root) = Some(folder_row(root, creator(), Uuid::nil(), 0, 1, "Root"));
        *lock(&mock.answer) = false;
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(7, 7, 0), facts(), &client, None).await {
            CreateEnd::Refused(item) => {
                assert_eq!(
                    item.folder, root,
                    "628-650's fallback: the type folder, then the root, when the add is refused"
                );
            }
            CreateEnd::Made(item) => panic!("the service refused the add: {}", item.id),
            CreateEnd::Nothing => panic!("a refused add is not a `Nothing`"),
        }
        assert_eq!(
            mock.timeline(),
            vec![
                "METHOD=ADDITEM".to_owned(),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=GETROOTFOLDER".to_owned(),
                "METHOD=ADDITEM".to_owned(),
            ],
            "629-635's type lookup, 639-650's root lookup, and one add per attempt"
        );
    }

    /// The other side of 628: an asset type the pin's `FolderType` has no member
    /// for skips the type lookup entirely and the fallback goes straight to the
    /// root folder, so the timeline carries no `GETFOLDERFORTYPE`.
    ///
    /// Asset type 4 is the one gap in the low range of `folder_type_defined`'s
    /// table (`crates/ferroan-scene/src/inventory_transfer.rs` 195-198: 0, 1,
    /// 2, 3, then 5), and the inv type stays 7 so this and the test above differ
    /// in the one byte 628 reads. The type folder is seeded anyway: a gate that
    /// fired would spend a `GETFOLDERFORTYPE` the timeline below does not list
    /// **and** fold the item into a folder that is not the root, so both
    /// assertions redden together rather than one carrying the whole witness.
    ///
    /// The shared path is the reason this is worth a test of its own.
    /// `take_drive::add_inventory_item` (483) serves Q625's take and copy roads
    /// as well as a create's, and those always carry `ASSET_TYPE_OBJECT` (6,
    /// `crates/ferroan-scene/src/take.rs` 81), which is inside the table, so
    /// their lookup is unchanged; only a viewer's own byte on a create can reach
    /// the false branch.
    #[tokio::test]
    async fn an_asset_type_outside_the_pins_folder_types_skips_the_lookup_and_takes_the_root() {
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let root = Uuid::from_u128(0x911_0102);
        *lock(&mock.root) = Some(folder_row(root, creator(), Uuid::nil(), 0, 1, "Root"));
        let typed = Uuid::from_u128(0x911_0103);
        *lock(&mock.typed) = Some(folder_row(typed, creator(), Uuid::nil(), 3, 1, "Typed"));
        *lock(&mock.answer) = false;
        let (client, _assets) = create_service(mock.clone()).await;
        match perform_create(&create(4, 7, 0), facts(), &client, None).await {
            CreateEnd::Refused(item) => {
                assert_eq!(
                    item.folder, root,
                    "639-650's root fallback, with no type folder between it and the packet's"
                );
            }
            CreateEnd::Made(item) => panic!("the service refused the add: {}", item.id),
            CreateEnd::Nothing => panic!("a refused add is not a `Nothing`"),
        }
        assert_eq!(
            mock.timeline(),
            vec![
                "METHOD=ADDITEM".to_owned(),
                "METHOD=GETROOTFOLDER".to_owned(),
                "METHOD=ADDITEM".to_owned(),
            ],
            "628's `Enum.IsDefined` is false for 4, so 629's lookup is never made"
        );
    }

    /// 666-667: a block whose folder the service has no row for is passed over
    /// with no word, and the blocks behind it are still attempted — the walk's
    /// `continue`, which the end-to-end folder test cannot reach because its stub
    /// holds a row for every folder.
    #[tokio::test]
    async fn an_update_block_with_no_row_is_passed_over_and_the_walk_goes_on() {
        let mock = MockCreate::new();
        let held = Uuid::from_u128(0x911_0110);
        mock.seed(held, creator());
        let (client, _assets) = create_service(mock.clone()).await;
        let job = FolderJob {
            actor: creator(),
            op: FolderOp::Update(vec![
                FolderBlock {
                    folder_id: Uuid::from_u128(0x911_0111),
                    parent_id: Uuid::nil(),
                    type_code: 4,
                    name: "Missing".to_owned(),
                },
                FolderBlock {
                    folder_id: held,
                    parent_id: Uuid::nil(),
                    type_code: 4,
                    name: "Renamed".to_owned(),
                },
            ]),
            slot: MoveSlot::none(),
        };
        perform_folder(&job, &client).await;
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{}", Uuid::from_u128(0x911_0111)),
                format!("METHOD=GETFOLDER:{held}"),
                "METHOD=UPDATEFOLDER".to_owned(),
            ],
            "the first block's read answers nothing and is passed over; the second is written"
        );
        let written = mock.of_method("UPDATEFOLDER");
        assert_eq!(
            written.len(),
            1,
            "one write, for the one folder the service held a row for"
        );
        let written = form_fields(&written[0]);
        assert_eq!(values(&written, "ID"), [held.to_string()]);
        assert_eq!(values(&written, "Name"), ["Renamed"], "669's three writes");
        assert_eq!(values(&written, "Type"), ["4"]);
        assert_eq!(
            values(&written, "Version"),
            ["1"],
            "the version the service read back, 666-671 writing nothing else"
        );
    }

    /// 683-695: a move carries the parent the packet named and nothing else of
    /// the row, so the owner is the one the service read back and the type and
    /// the version are the row's own. A folder that is not found warns and is
    /// passed over (694), and a block behind it is still attempted.
    #[tokio::test]
    async fn a_move_writes_the_packets_parent_over_the_row_the_service_held() {
        let mock = MockCreate::new();
        let held = Uuid::from_u128(0x911_0120);
        mock.seed(held, creator());
        let under = Uuid::from_u128(0x911_0121);
        let (client, _assets) = create_service(mock.clone()).await;
        let job = FolderJob {
            actor: creator(),
            op: FolderOp::Move(vec![
                FolderMove {
                    folder_id: Uuid::from_u128(0x911_0122),
                    parent_id: under,
                },
                FolderMove {
                    folder_id: held,
                    parent_id: under,
                },
            ]),
            slot: MoveSlot::none(),
        };
        perform_folder(&job, &client).await;
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{}", Uuid::from_u128(0x911_0122)),
                format!("METHOD=GETFOLDER:{held}"),
                "METHOD=MOVEFOLDER".to_owned(),
            ],
            "694's warning road spends no move, and the block behind it is attempted"
        );
        let moved = mock.of_method("MOVEFOLDER");
        assert_eq!(
            moved.len(),
            1,
            "one move, for the one folder the service held a row for"
        );
        let moved = form_fields(&moved[0]);
        assert_eq!(values(&moved, "ID"), [held.to_string()]);
        assert_eq!(
            values(&moved, "ParentID"),
            [under.to_string()],
            "686's one write"
        );
        assert_eq!(
            values(&moved, "PRINCIPAL"),
            [creator().to_string()],
            "683's `remoteClient.AgentId`"
        );
    }

    /// Q911 finding 4: a move whose reply the reader cannot parse ends the
    /// walk, and a move the service refuses does not.
    ///
    /// Two blocks over two folders the service holds a row for, so the second
    /// block is a block the pin would have moved and the only thing that can stop
    /// the walk is the first move's own reply. `MoveFolder`
    /// (`XInventoryServicesConnector.cs` 368-373) catches nothing, its
    /// `MakePostDicRequest` tests the length at 838, hands the stream to the
    /// throwing overload at 841, catches at 844, logs at 846 and rethrows at 847
    /// — and neither `HandleMoveInventoryFolder` (`Scene.PacketHandlers.cs`
    /// 681-696) nor the raise loop over it (`LLClientView.cs` 10404-10408) has a
    /// `try`, so the throw leaves the walk and the block behind is neither read
    /// nor moved.
    ///
    /// What the test says did **not** happen is the fold this code made. `post`
    /// answered the empty map at 862 for a document the reader cannot parse,
    /// `CheckReturn` read the empty map as false, 688 spent that false on a
    /// warning, and the loop went on: a second `GETFOLDER` and a second
    /// `MOVEFOLDER` for a packet the pin had already abandoned, which is the two
    /// move requests the review observed.
    ///
    /// The control in the second half is the ordinary refusal, over the same rig
    /// and the same two blocks: 687-688 logs 688's warning and the walk carries
    /// on, as the pin's does. Without it a worker that returned on every false
    /// would pass the first half and fail here, and the two answers would not be
    /// two.
    ///
    /// The bytes are [`MALFORMED_MOVE_REPLY`]'s, which
    /// `fixtures/inventory-move-reply`'s `move-truncated` recorded against the
    /// pin's own connector at `MoveItems` and not at `MoveFolder` — the same
    /// `MakePostDicRequest`, the same 841 and the same 847, so the decode is the
    /// recording's and the walk's consequence is the pin read at the lines above.
    /// Nothing records the pin's answer to these bytes at `MoveFolder`.
    #[tokio::test]
    async fn a_malformed_folder_move_reply_ends_the_walk_and_a_refused_move_does_not() {
        let under = Uuid::from_u128(0x911_0121);
        let first = Uuid::from_u128(0x911_0130);
        let second = Uuid::from_u128(0x911_0131);

        // The exception. Both folders are held, so neither read can be what
        // stops the walk.
        let mock = MockCreate::new();
        mock.seed(first, creator());
        mock.seed(second, creator());
        *lock(&mock.write_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        let (client, _assets) = create_service(mock.clone()).await;
        perform_folder(
            &FolderJob {
                actor: creator(),
                op: FolderOp::Move(vec![
                    FolderMove {
                        folder_id: first,
                        parent_id: under,
                    },
                    FolderMove {
                        folder_id: second,
                        parent_id: under,
                    },
                ]),
                slot: MoveSlot::none(),
            },
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{first}"),
                "METHOD=MOVEFOLDER".to_owned(),
            ],
            "the walk ends where the pin's rethrow escapes 10404, and the second folder is never even read"
        );
        assert_eq!(
            mock.of_method("MOVEFOLDER").len(),
            1,
            "one move for a packet the pin had already abandoned, and not the two the fold wrote"
        );

        // The refusal: the same two blocks with the service answering what it
        // answers when the move would not take. 688's warning is spent and the
        // walk goes on to the block behind.
        let mock = MockCreate::new();
        mock.seed(first, creator());
        mock.seed(second, creator());
        *lock(&mock.answer) = false;
        let (client, _assets) = create_service(mock.clone()).await;
        perform_folder(
            &FolderJob {
                actor: creator(),
                op: FolderOp::Move(vec![
                    FolderMove {
                        folder_id: first,
                        parent_id: under,
                    },
                    FolderMove {
                        folder_id: second,
                        parent_id: under,
                    },
                ]),
                slot: MoveSlot::none(),
            },
            &client,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{first}"),
                "METHOD=MOVEFOLDER".to_owned(),
                format!("METHOD=GETFOLDER:{second}"),
                "METHOD=MOVEFOLDER".to_owned(),
            ],
            "688's warning stops nothing, so both blocks are read and both are moved"
        );
    }

    /// 703-718 and 720-735: the trash is emptied by id alone. The row
    /// `PurgeFolderAsync` builds (82-85) carries the zero parent, the zero type
    /// and the zero version, and the connector's query (406-411) sends the id and
    /// nothing else — no principal, no owner.
    #[tokio::test]
    async fn a_purge_sends_the_folders_id_and_nothing_else() {
        let mock = MockCreate::new();
        let trash = Uuid::from_u128(0x911_0130);
        let (client, _assets) = create_service(mock.clone()).await;
        let job = FolderJob {
            actor: creator(),
            op: FolderOp::Purge(trash),
            slot: MoveSlot::none(),
        };
        perform_folder(&job, &client).await;
        assert_eq!(mock.timeline(), vec!["METHOD=PURGEFOLDER".to_owned()]);
        assert_eq!(
            mock.bodies(),
            vec![format!("METHOD=PURGEFOLDER&ID={trash}")]
        );
    }

    /// Q911 finding 6, over the whole worker: a purge held open at the service
    /// does not hold up another viewer's create.
    ///
    /// 709-712 raises `PurgeFolderAsync` on the thread pool behind a
    /// `FireAndForget` and returns, so the pin's handler is done while the purge
    /// runs and nothing is ordered against it. Ferroan's region runs every
    /// admitted inventory job through one worker so that two writes of one agent
    /// to one folder stay in admission order, and a purge queued with them holds
    /// every later write of every viewer in the region for the length of one
    /// `PurgeFolder` call: emptying one agent's trash would stop the region's
    /// inventory. Only the purge leaves the queue, under
    /// `region.inventory-purges`, and the create finishes beside it.
    ///
    /// The witness is the create's own packet on the creator's feed and not the
    /// service's timeline alone: a worker that reached the add and then stalled
    /// before answering would fill the timeline the same way, and the packet is
    /// the half the viewer sees. The purge's own place in the timeline is the
    /// schedule and not compared — its task is spawned at the hand-off and makes
    /// its call before the worker has taken the create, so `PURGEFOLDER` is
    /// usually first here and not between the two jobs.
    #[tokio::test]
    async fn a_held_purge_does_not_hold_up_another_viewers_create() {
        let purger = Uuid::from_u128(0x911_0320);
        let trash = Uuid::from_u128(0x911_0131);
        let callback_id = 0x911_0006;
        let frame =
            Arc::new(TerrainFrame::start_without_map().expect("a frame starts without a map"));
        let _purger_feed = seated(&frame, purger).await;
        let creator_feed = seated(&frame, creator()).await;

        let mock = MockCreate::new();
        // 173's read finds the folder the packet names, so the create reaches the
        // add and the answer it earns is the 267 and not a fallback folder.
        mock.seed(packet_folder(), creator());
        let release = mock.hold_purges();
        let (client, _assets) = create_service(mock.clone()).await;

        let inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let _worker = super::spawn(Arc::clone(&frame), inbox, client, None, gates());

        frame
            .inventory_folder_op(purger, FolderOp::Purge(trash))
            .expect("the purge is admitted");
        wait_for_served(&mock, "METHOD=PURGEFOLDER", 1).await;

        frame
            .inventory_create_item(
                creator(),
                CreateItem {
                    callback_id,
                    folder_id: packet_folder(),
                    transaction_id: Uuid::nil(),
                    next_owner_mask: 0x82_000,
                    asset_type: 7,
                    inv_type: 7,
                    sub_type: 0,
                    name: "Q911Item".to_owned(),
                    description: "made-by-Q911".to_owned(),
                    creation_date: 1_700_000_000,
                },
            )
            .expect("the create is admitted");

        // The create's packet, over a bounded wait: a worker still inside the
        // purge never sends it, and the assertion below is the reproduction of
        // finding 6 on the shape the review read.
        let mut seen = Vec::new();
        for _ in 0..500 {
            seen.extend(create_updates(&creator_feed));
            if !seen.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            seen.len(),
            1,
            "the creator is told about its own create once, with the purge still open at the service; the timeline is {:?}",
            mock.timeline()
        );
        let (agent, callback, item) = seen[0];
        assert_eq!(agent, creator(), "and it is told to the creator");
        assert_eq!(
            callback, callback_id,
            "with the callback id its own packet carried"
        );
        // The item the packet names is the item the service was asked for, so the
        // packet is this create's and not another job's landing on the same feed.
        let added = mock.of_method("ADDITEM");
        assert_eq!(added.len(), 1, "the create's add was served once");
        assert_eq!(
            values(&form_fields(&added[0]), "ID"),
            [item.to_string()],
            "and the packet names the item the service was asked for"
        );

        // The hold is still open, which is the half that makes the wait above
        // mean something: a purge the store had already answered would let the
        // create through on the shape before the fix too.
        assert!(
            !mock
                .timeline()
                .iter()
                .any(|entry| entry == "METHOD=PURGEFOLDER:DONE"),
            "the purge the create ran beside was answered, so this test proved nothing; the timeline is {:?}",
            mock.timeline()
        );

        // Released: the purge finishes and gives its place back.
        drop(release);
        wait_for_served(&mock, "METHOD=PURGEFOLDER:DONE", 1).await;
    }

    /// `region.inventory-purges`: the bound of four, the refusal that reads out
    /// when they are all held, and the place a finished purge gives back.
    ///
    /// The pin has no ceiling here — `Util.FireAndForget` (`Util.cs` 193, 3358 ff.)
    /// hands `PurgeFolderAsync` to an unbounded thread pool — so four is a
    /// Ferroan bound, and the only question it has to answer is what the fifth
    /// does. It is dropped: no `PurgeFolder` call is made and the viewer is told
    /// nothing, which is what the pin's own handler tells them, since 712 has
    /// already returned. The place the purge held in `region.inventory-op-jobs`
    /// goes back at the hand-off and not at its end, so the second half below —
    /// four more purges served once the first four have finished — is the bound's
    /// own accounting and not a leak.
    #[tokio::test]
    async fn a_fifth_purge_is_refused_and_a_finished_one_frees_its_place() {
        let mock = MockCreate::new();
        let release = mock.hold_purges();
        let (client, _assets) = create_service(mock.clone()).await;
        let mut pool = super::PurgePool::new();
        let before = purge_refusals();

        for index in 0..super::INVENTORY_PURGES {
            assert!(
                pool.hand_off(
                    creator(),
                    Uuid::from_u128(0x911_0140 + index as u128),
                    &client
                ),
                "purge {index} of {} takes a place while all four are held open at the service",
                super::INVENTORY_PURGES
            );
        }
        wait_for_served(&mock, "METHOD=PURGEFOLDER", super::INVENTORY_PURGES).await;

        // The refusal is the witness that all four places were held: the bound is
        // the only thing that answers false here, and it answers false only when
        // the counter reached the four.
        assert!(
            !pool.hand_off(creator(), Uuid::from_u128(0x911_014F), &client),
            "the fifth finds all four taken and is refused"
        );
        assert_eq!(
            purge_refusals(),
            before + 1,
            "and the refusal is reported once, under this bound and no other"
        );
        let report = ferroan_diag::render();
        assert!(
            report.contains(&format!(
                "limit {} hard refuse configured={} observed={} route=inventory purges",
                ferroan_diag::REGION_INVENTORY_PURGES,
                super::INVENTORY_PURGES,
                super::INVENTORY_PURGES + 1
            )),
            "the readout names the bound, the places held and the route: {report}"
        );

        // Released and drained: the four finish, their places come back, and the
        // refused purge was dropped rather than queued — five admissions and four
        // calls, where a queued fifth would make nine of them at the end.
        release.send(true).expect("the held purges are released");
        pool.drain().await;
        assert_eq!(
            served_purges(&mock),
            super::INVENTORY_PURGES,
            "the refused purge made no call of its own, so five admissions made four calls"
        );

        // The places came back, and the way that is witnessed is the bound itself
        // rather than a count read off the pool: four more purges are handed off
        // and served, which only happens if the four that finished gave theirs
        // back.
        for index in 0..super::INVENTORY_PURGES {
            assert!(
                pool.hand_off(
                    creator(),
                    Uuid::from_u128(0x911_0160 + index as u128),
                    &client
                ),
                "purge {index} of the second four takes a place"
            );
        }
        wait_for_served(&mock, "METHOD=PURGEFOLDER", super::INVENTORY_PURGES * 2).await;
        pool.drain().await;
        assert_eq!(
            served_purges(&mock),
            super::INVENTORY_PURGES * 2,
            "and the second four were served, which is the first four's places coming back"
        );
    }

    /// Q911 finding 6's other half and the constraint on it: the purge leaves the
    /// ordered worker and the writes behind it do not. Three writes of one agent
    /// to one folder stay in admission order with a purge held open between them,
    /// because all three are still run by the one worker in the order the frame
    /// admitted them and only the purge is handed off.
    ///
    /// This is a guard on the hand-off and not a witness of it: the shape before
    /// finding 6 keeps the same order, because the three writes were already run
    /// by one worker in admission order. What it reddens is a later change that
    /// handed the writes over with the purge, or that let a purge's task reach the
    /// frame's own queue. The purge's own place in the timeline is not compared —
    /// its task is spawned at the hand-off and reaches the store whenever the
    /// runtime schedules it, and the pin does not order a purge against the writes
    /// behind it either (709-712), so an order across the two is the schedule and
    /// not the behaviour. That is the same sentence
    /// `a_row_reaches_the_mover_before_the_next_read_back_is_answered` gives for
    /// the two threads' interleaving.
    #[tokio::test]
    async fn a_purge_between_three_writes_of_one_folder_leaves_those_three_in_order() {
        let agent = creator();
        let writes = [
            Uuid::from_u128(0x911_0170),
            Uuid::from_u128(0x911_0171),
            Uuid::from_u128(0x911_0172),
        ];
        let trash = Uuid::from_u128(0x911_0173);
        let parent = packet_folder();
        let frame =
            Arc::new(TerrainFrame::start_without_map().expect("a frame starts without a map"));
        let _feed = seated(&frame, agent).await;
        let mock = MockCreate::new();
        for folder in writes {
            mock.seed(folder, agent);
        }
        let release = mock.hold_purges();
        let (client, _assets) = create_service(mock.clone()).await;
        let inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let _worker = super::spawn(Arc::clone(&frame), inbox, client, None, gates());

        let move_of = |folder: Uuid| {
            FolderOp::Move(vec![FolderMove {
                folder_id: folder,
                parent_id: parent,
            }])
        };
        frame
            .inventory_folder_op(agent, move_of(writes[0]))
            .expect("the first write is admitted");
        frame
            .inventory_folder_op(agent, FolderOp::Purge(trash))
            .expect("the purge is admitted");
        frame
            .inventory_folder_op(agent, move_of(writes[1]))
            .expect("the second write is admitted");
        frame
            .inventory_folder_op(agent, move_of(writes[2]))
            .expect("the third write is admitted");

        wait_for_served(&mock, "METHOD=MOVEFOLDER", writes.len()).await;
        let timeline = mock.timeline();
        let at = |entry: String| {
            timeline
                .iter()
                .position(|held| *held == entry)
                .unwrap_or_else(|| panic!("{entry} is not on the timeline, which is {timeline:?}"))
        };
        assert!(
            timeline.iter().any(|entry| entry == "METHOD=PURGEFOLDER"),
            "the purge was served at all, so the hold was open across the three writes: \
             {timeline:?}"
        );
        // The three writes' own order and nothing else: where the purge's request
        // lands among them is the runtime's, and comparing it would be comparing
        // the schedule.
        let positions: Vec<usize> = writes
            .iter()
            .map(|folder| at(format!("METHOD=GETFOLDER:{folder}")))
            .collect();
        let mut ordered = positions.clone();
        ordered.sort_unstable();
        assert_eq!(
            positions, ordered,
            "the three writes of one folder stayed in the order admission put them in, with a \
             purge held open between the first and the second: {timeline:?}"
        );

        drop(release);
        wait_for_served(&mock, "METHOD=PURGEFOLDER:DONE", 1).await;
    }

    /// The create updates one feed holds, as `(agent, callback id, item id)`. The
    /// same read `frame.rs`'s reconnect test makes, and the same reason: the
    /// packet is the half the viewer sees and a timeline entry is not.
    fn create_updates(feed: &ViewerFeed) -> Vec<(Uuid, u32, Uuid)> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::CreateUpdate(update) => {
                    let data = update.inventory_data.first()?;
                    Some((update.agent_data.agent_id, data.callback_id, data.item_id))
                }
                _ => None,
            })
            .collect()
    }

    /// What [`create_answers`] returns, in the alias and not the tuple because the
    /// three-tuple is over clippy's `type_complexity` threshold and an `#[allow]`
    /// beside one function is a lint the rest of the module then pays for.
    type CreateAnswers = (
        Vec<(Uuid, Box<ferroan_protocol::msgs::UpdateCreateInventoryItem>)>,
        Vec<(String, bool)>,
        Vec<String>,
    );

    /// What one feed carries after a create ran: the create updates and the
    /// packets that carried them, the alert modals beside them, and every other
    /// packet the circuit held. One drain for the three, because
    /// [`ViewerFeed::take_avatar_packets`] takes the queue rather than peeking at
    /// it, and the third list is the point: a create that answered with something
    /// the two reads above do not recognise would otherwise pass as silence.
    fn create_answers(feed: &ViewerFeed) -> CreateAnswers {
        let mut updates = Vec::new();
        let mut alerts = Vec::new();
        let mut other = Vec::new();
        for packet in feed.take_avatar_packets(usize::MAX) {
            match packet {
                AvatarPacket::CreateUpdate(update) => {
                    updates.push((update.agent_data.agent_id, update));
                }
                AvatarPacket::AgentAlertModal(text, modal) => alerts.push((text, modal)),
                packet => other.push(format!("{packet:?}")),
            }
        }
        (updates, alerts, other)
    }

    /// Fold one drained feed into a list of `(case, what it carried)` strings.
    /// [`create_answers`] returns three lists because a create's answers are
    /// compared field by field; a folder op owes none of them, so
    /// `every_recorded_folder_op_leaves_the_creator_unanswered` reads it for the
    /// one thing a failure message wants, which is everything at once beside the
    /// name of the case whose window it fell in.
    fn drained_as(what: &str, feed: &ViewerFeed) -> Vec<(String, String)> {
        let (updates, modals, other) = create_answers(feed);
        let mut folded: Vec<(String, String)> = Vec::new();
        folded.extend(updates.into_iter().map(|(agent, update)| {
            (
                what.to_owned(),
                format!("a create update to {agent}: {update:?}"),
            )
        }));
        folded.extend(modals.into_iter().map(|(text, modal)| {
            (
                what.to_owned(),
                format!("an alert modal {text:?} ({modal})"),
            )
        }));
        folded.extend(
            other
                .into_iter()
                .map(|packet| (what.to_owned(), format!("another packet: {packet}"))),
        );
        folded
    }

    /// Wait until `entry` has been served `count` times, the way
    /// [`wait_for_entry`] waits for one `MockMove` entry.
    async fn wait_for_served(mock: &MockCreate, entry: &str, count: usize) {
        for _ in 0..500 {
            if mock.timeline().iter().filter(|held| *held == entry).count() >= count {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "the mock never served {entry} {count} times; its timeline is {:?}",
            mock.timeline()
        );
    }

    /// Wait until the timeline has grown by `count` entries past `before`, the way
    /// [`wait_for_served`] waits for one entry `count` times — and by the length
    /// rather than by an entry's count for the reason
    /// `every_recorded_folder_op_leaves_the_creator_unanswered` needs it: that test
    /// walks all fourteen recorded folder cases through **one** mock, so a count of
    /// `METHOD=GETFOLDER:00000000-0000-4000-8000-0000000000d2` is the count across
    /// the whole walk and not of the case being waited on, and the same is true of
    /// `METHOD=ADDFOLDER` four times over. The length past `before` belongs to one
    /// case, or to the three purges between them, and the multiset the walk compares
    /// at the end is what says the whole of it is the fourteen cases' calls.
    async fn wait_for_new_served(mock: &MockCreate, before: usize, count: usize) {
        for _ in 0..500 {
            if mock.timeline().len() >= before + count {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "the mock never served {count} more calls past {before}; its timeline is {:?}",
            mock.timeline()
        );
    }

    /// The `PURGEFOLDER` calls the service served, which is not the same count as
    /// the purges admitted: one was refused and one is in flight.
    fn served_purges(mock: &MockCreate) -> usize {
        mock.timeline()
            .iter()
            .filter(|entry| *entry == "METHOD=PURGEFOLDER")
            .count()
    }

    /// This bound's refusal count, read the way `circuit_dispatch`'s wear-post
    /// test reads its own: the metrics text's one line per (limit, action) pair.
    /// The route is not a metrics label, so what the count proves is that
    /// [`PurgePool::hand_off`]'s own `refuse` ran; the readout's text below carries
    /// the route, the kind and the two numbers the limits row names.
    fn purge_refusals() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
            ferroan_diag::REGION_INVENTORY_PURGES
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    // ── Q912's three replays ────────────────────────────────────────────────

    /// One of the recording's Q912 arrays — `updates`, `copies` or `links` — and
    /// the assertion that its case set is the exact one and not a floor, for the
    /// reason `every_recorded_removal_replays` states: a dropped or renamed case
    /// must redden the replay instead of silently dropping its comparison.
    ///
    /// `replayed` names the cases the caller walks and `not_yet` names the ones it
    /// does not, each beside the item that owes it and the reason. The two lists
    /// together have to be the fixture's whole case set and no name may be in
    /// both: a case in neither is dropped without a word, and a case both walked
    /// and listed is compared twice while claiming to stand aside. What comes
    /// back is the replayed cases alone, in the fixture's own order.
    ///
    /// A listed case's reason has to name **Q941**, the item FIX 4's port became,
    /// and a case that needs that port is the only thing that may stand in the
    /// list. So the list cannot widen quietly: an exclusion for any other reason
    /// reddens here rather than passing as one, and the assertion is the
    /// exclusion's witness rather than a comment beside it.
    fn recorded_edit_cases(
        key: &str,
        replayed: &[&str],
        not_yet: &[(&str, &str)],
    ) -> Vec<serde_json::Value> {
        let cases = fixture()[key]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture carries a {key} array"))
            .clone();
        let mut names: Vec<String> = cases.iter().map(name).collect();
        let mut listed: Vec<String> = replayed.iter().map(|case| (*case).to_owned()).collect();
        listed.extend(not_yet.iter().map(|(case, _)| (*case).to_owned()));
        for (case, reason) in not_yet {
            assert!(
                !replayed.contains(case),
                "{case}: a case is replayed and listed at once, so the listing excludes \
                 nothing and the case is compared twice"
            );
            assert!(
                reason.contains("Q941"),
                "{case}: a recorded case no replay walks yet is listed beside the item that \
                 owes it, which for FIX 4's port is Q941, and this reason names no item: {reason}"
            );
        }
        names.sort_unstable();
        listed.sort_unstable();
        assert_eq!(
            names, listed,
            "the fixture's {key} cases are the replayed ones and the listed ones together"
        );
        cases
            .into_iter()
            .filter(|case| {
                let case_name = name(case);
                replayed.contains(&case_name.as_str())
            })
            .collect()
    }

    /// One recorded Q912 case, by the name the oracle gave it. The replays below
    /// walk whole arrays; the two tests after them take one case each and move a
    /// field of it, so they read the recording rather than rebuild one.
    fn recorded_edit_case(key: &str, case_name: &str) -> serde_json::Value {
        let fixture = fixture();
        fixture[key]
            .as_array()
            .unwrap_or_else(|| panic!("the fixture carries a {key} array"))
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(case_name))
            .cloned()
            .unwrap_or_else(|| panic!("the fixture carries no {key} case named {case_name}"))
    }

    /// The calls one recorded Q948 folder case says the pin made, mapped to the
    /// terms [`MockCreate`] records them in. The recording's own `getFolder:` line
    /// already carries the id, which is why this needs no block enumeration the way
    /// [`recorded_edit_calls`] does for a read-back.
    fn recorded_folder_calls(case: &serde_json::Value) -> Vec<String> {
        let what = name(case);
        fixture_array(&case["expected"], "calls", &what)
            .into_iter()
            .map(|call| {
                let call = call
                    .as_str()
                    .unwrap_or_else(|| panic!("{what}: a recorded call is text"));
                if let Some(id) = call.strip_prefix("getFolder:") {
                    return format!("METHOD=GETFOLDER:{id}");
                }
                let verb = match call {
                    "addFolder" => "ADDFOLDER",
                    "updateFolder" => "UPDATEFOLDER",
                    "moveFolder" => "MOVEFOLDER",
                    "purgeFolder" => "PURGEFOLDER",
                    other => panic!(
                        "{what}: the recording carries a call this map does not know: {other}"
                    ),
                };
                format!("METHOD={verb}")
            })
            .collect()
    }

    /// The job one recorded Q948 folder case raises. `Update` and `Move` take a
    /// vector at the pin because `LLClientView.HandleUpdateInventoryFolder` (10381)
    /// and `…HandleMoveInventoryFolder` (10398) loop their blocks, and every case
    /// here carries one, which is what a viewer's own packet carries for one folder.
    fn folder_job_from(case: &serde_json::Value, actor: Uuid) -> FolderJob {
        let what = name(case);
        let input = &case["input"];
        let folder_id = fixture_uuid(&fixture_text(input, "folderId", &what));
        let parent_id = fixture_uuid(&fixture_text(input, "parentId", &what));
        let type_code = fixture_number(input, "type", &what) as i8;
        let label = fixture_text(input, "label", &what);
        let op = match fixture_text(input, "op", &what).as_str() {
            "create" => FolderOp::Create(FolderBlock {
                folder_id,
                parent_id,
                type_code,
                name: label,
            }),
            "update" => FolderOp::Update(vec![FolderBlock {
                folder_id,
                parent_id,
                type_code,
                name: label,
            }]),
            "move" => FolderOp::Move(vec![FolderMove {
                folder_id,
                parent_id,
            }]),
            "purge" => FolderOp::Purge(folder_id),
            other => panic!("{what}: the recording carries an unknown folder operation {other}"),
        };
        FolderJob {
            actor,
            op,
            slot: MoveSlot::none(),
        }
    }

    /// The verb one recorded folder case's write posts under.
    fn folder_verb(case: &serde_json::Value) -> &'static str {
        let what = name(case);
        match fixture_text(&case["input"], "op", &what).as_str() {
            "create" => "ADDFOLDER",
            "update" => "UPDATEFOLDER",
            "move" => "MOVEFOLDER",
            "purge" => "PURGEFOLDER",
            other => panic!("{what}: the recording carries an unknown folder operation {other}"),
        }
    }

    /// The fourteen recorded folder cases, in the fixture's order, named once for
    /// the two tests that walk them. [`every_recorded_folder_replays`] and
    /// `every_recorded_folder_op_leaves_the_creator_unanswered` both hand the list
    /// to [`recorded_edit_cases`], which asserts the union of replayed and not-yet
    /// against the fixture's whole `folders` array, so a case added to the fixture
    /// reddens both rather than being walked by one of them and quietly missed by
    /// the other. The folder array's not-yet list is empty and has to stay so: every
    /// one of the fourteen has a Ferroan path, which is what Q911's row left
    /// unproved, and [`recorded_edit_cases`] reserves the not-yet list for a case
    /// that needs Q941's port.
    const FOLDER_REPLAYED: &[&str] = &[
        "create-a-folder",
        "create-a-folder-of-type-zero",
        "create-a-folder-the-service-refuses",
        "create-a-folder-that-throws",
        "update-a-folder",
        "update-a-folder-that-is-missing",
        "update-a-folder-stored-with-type-zero",
        "update-a-folder-the-service-refuses",
        "move-a-folder",
        "move-a-folder-that-is-missing",
        "move-a-folder-the-service-refuses",
        "purge-a-folder",
        "purge-a-folder-the-service-refuses",
        "purge-a-folder-that-throws",
    ];

    /// Q948 (P5.117): every recorded folder case replayed against the recording's
    /// own facts — what the pinned scene's four handlers
    /// (`Scene.PacketHandlers.cs` 639-735 at Pin10 `7dbaf74dd6`) asked the inventory
    /// service for, the row each write carried, and what a refusal, a throw and a
    /// purge's pool thread did to the order.
    ///
    /// The fourteen names are the recording's whole `folders` array and the list
    /// below is exact, so a case that went missing reddens here rather than dropping
    /// its comparison behind the floor of the loop. None is listed beside an item:
    /// every one of the fourteen has a Ferroan path, which is what Q911's row left
    /// unproved and what [`every_recorded_link_replays`] cannot say of its own
    /// `link-the-first-add-is-refused`.
    ///
    /// Two of the four writes carry fewer terms than the row the recording holds,
    /// and the difference is the connector's and not Ferroan's: `MoveFolder`
    /// (`XInventoryServicesConnector.cs` 368-373) posts the parent, the id and the
    /// principal and nothing else, and `PurgeFolder` (406-411) posts the id alone,
    /// so a move's and a purge's recorded name, type and version are the stored
    /// row's and reach no wire. The comparison says so per verb rather than
    /// comparing six terms against three.
    #[tokio::test]
    async fn every_recorded_folder_replays() {
        let cases = recorded_edit_cases("folders", FOLDER_REPLAYED, &[]);

        for case in &cases {
            let what = name(case);
            let input = &case["input"];
            let expected = &case["expected"];
            let actor = editor();
            let folder_id = fixture_uuid(&fixture_text(input, "folderId", &what));
            let op = fixture_text(input, "op", &what);
            let write_throws = fixture_flag(input, "writeThrows", &what);

            let mock = MockCreate::new();
            // The row the service holds is the recording's *input* and not its
            // `folders`: 666 and 683 read it and 669-671 and 686 mutate what they
            // read, so a case whose stored type is zero is seeded with the zero and
            // its write carries the packet's type over it.
            if !fixture_flag(input, "rowMissing", &what) {
                mock.seed_row(
                    folder_id,
                    folder_row(
                        folder_id,
                        actor,
                        fixture_uuid(&fixture_text(input, "rowParentId", &what)),
                        fixture_number(input, "rowType", &what) as i32,
                        1,
                        &fixture_text(input, "rowName", &what),
                    ),
                );
            }
            if fixture_flag(input, "writeRefused", &what) {
                *lock(&mock.answer) = false;
            }
            if write_throws {
                // Q911 finding 3: a status that is not a success is the connector's
                // 847 rethrow and not [`MockCreate::answer`]'s false, and the
                // recording's `threw` is that road and not the refusal's.
                *lock(&mock.write_status) = vec![503];
            }
            let (client, _assets) = create_service(mock.clone()).await;

            perform_folder(&folder_job_from(case, actor), &client).await;

            assert_eq!(
                mock.timeline(),
                recorded_folder_calls(case),
                "{what}: Ferroan's calls are the pin's, in the order the pin made them"
            );
            // 732-734's catch is the purge's alone: `PurgeFolderAsync` catches what
            // `PurgeFolder` throws, while 643, 672 and 687 sit behind a connector
            // that catches nothing and so escape their handlers.
            //
            // The two lines below are the rig's own consistency and not a witness
            // of Ferroan, and say so rather than claiming more: every case holds
            // one block, so a write that throws and a write that is answered with
            // a refusal leave the same single-call timeline, and `perform_folder`
            // hands back nothing to compare. What the walk does with an exception
            // is witnessed beside this test by
            // `a_malformed_folder_move_reply_ends_the_walk_and_a_refused_move_does_not`,
            // over two blocks — the exception ends the walk there and the refusal
            // does not, which is 643, 672 and 687's connector rethrowing at 847
            // against 688's warning being spent.
            assert_eq!(
                fixture_flag(expected, "threw", &what),
                write_throws && op != "purge",
                "{what}: and the rig recorded the throw it was asked for, the purge's catch excepted"
            );
            assert_eq!(
                fixture_flag(expected, "purged", &what),
                op == "purge",
                "{what}: and only a purge case records a write landing on a pool thread"
            );
            assert!(
                fixture_array(expected, "agentAlerts", &what).is_empty(),
                "{what}: and that no folder handler answers the viewer"
            );

            let rows = fixture_array(expected, "folders", &what);
            let bodies = mock.of_method(folder_verb(case));
            assert_eq!(
                bodies.len(),
                rows.len(),
                "{what}: one posted body per recorded row"
            );
            for (body, row) in bodies.iter().zip(&rows) {
                let fields = form_fields(body);
                match folder_verb(case) {
                    "ADDFOLDER" | "UPDATEFOLDER" => {
                        // 344-358's six terms and 360-366's six, in each case the
                        // row the handler built (642) or mutated (669-671).
                        assert_eq!(values(&fields, "ID"), [fixture_text(row, "id", &what)]);
                        assert_eq!(
                            values(&fields, "Name"),
                            [fixture_text(row, "name", &what)],
                            "{what}: the name the packet carried"
                        );
                        assert_eq!(
                            values(&fields, "Owner"),
                            [fixture_text(row, "owner", &what)],
                            "{what}: 642's caller and 666's read-back agree"
                        );
                        assert_eq!(
                            values(&fields, "Type"),
                            [fixture_number(row, "type", &what).to_string()],
                            "{what}: the type, zero included"
                        );
                        assert_eq!(
                            values(&fields, "ParentID"),
                            [fixture_text(row, "parent", &what)]
                        );
                        assert_eq!(
                            values(&fields, "Version"),
                            [fixture_number(row, "version", &what).to_string()],
                            "{what}: 642's literal 1 and the stored row's own"
                        );
                    }
                    "MOVEFOLDER" => {
                        assert_eq!(values(&fields, "ID"), [fixture_text(row, "id", &what)]);
                        assert_eq!(
                            values(&fields, "PRINCIPAL"),
                            [fixture_text(row, "owner", &what)]
                        );
                        assert_eq!(
                            values(&fields, "ParentID"),
                            [fixture_text(row, "parent", &what)],
                            "{what}: 686's write and nothing else of the row"
                        );
                    }
                    _ => {
                        assert_eq!(
                            values(&fields, "ID"),
                            [fixture_text(row, "id", &what)],
                            "{what}: 406-411's one term"
                        );
                    }
                }
            }
        }
    }

    /// Q948 review FIX 3, the folder half: all fourteen recorded folder ops driven
    /// through the frame's own door — `TerrainFrame::inventory_folder_op`, which is
    /// the door `Scene.PacketHandlers.cs` 639-735's four handlers raise through
    /// `SceneCall::InventoryFolder` — over one spawned worker and two seated
    /// viewers, and the editor's feed read for the silence the pin's four folder
    /// handlers leave behind.
    ///
    /// [`every_recorded_folder_replays`] calls [`perform_folder`] directly, and FIX
    /// 3 names that as the same wiring it names for the create replay. A folder op
    /// gets the same treatment here, and what this adds is not the calls — those
    /// are compared per case against the recording in both — but the three things a
    /// frame-less worker cannot show:
    ///
    /// - the op arrives by the door a viewer's packet arrives by, so the worker, the
    ///   bound and the delivery are the product's and not the test's;
    /// - the seated editor's circuit is read, and the pin's four handlers send the
    ///   creator nothing across all fourteen, so the required answer is silence and
    ///   silence is what is observed rather than assumed;
    /// - and the same feed carries a create's 267 a moment later, which is the
    ///   positive control: an empty feed then means the folder ops posted nothing
    ///   and not that nothing was ever wired to it.
    ///
    /// The silence is structural, and this says so rather than claiming more.
    /// `inventory_folder_op` takes its place in the bound and enqueues the job
    /// without stamping a circuit, because none of the four needs a frame read and
    /// none of the pin's handlers answers the viewer — so a folder job carries no
    /// circuit for `OpAnswer::sent` to seat an answer on, and the create's job does
    /// (`admit_inventory_edit` stamps it, Q912 FIX 6). What the replay witnesses is
    /// that the product holds to that across fourteen cases and one worker, and
    /// that the feed it is read from is a live one at the moment it reads empty.
    ///
    /// One mock and one worker serve all fourteen, which is what makes the drain
    /// after the create a barrier and not a poll. The inbox is ordered and
    /// [`super::run`] runs one job at a time, so the case after a given one cannot
    /// finish until that one has, and the create admitted behind all fourteen is
    /// answered on the creator's feed only once every folder job has left the
    /// worker. Each case's own drain therefore closes the window of the case before
    /// it, and the last drain closes the fourteenth's.
    ///
    /// Sharing the mock is what differs from the per-case replay, and three things
    /// follow. [`wait_for_new_served`] waits on the timeline's length and not on one
    /// entry's count. The three knobs are reset for every case, because
    /// `write_status` is a queue whose last entry repeats once it runs out and so
    /// `create-a-folder-that-throws` would leave every later write throwing, with
    /// `answer`'s `false` refusing every later write beside it. And a `rowMissing`
    /// case **removes** its row rather than leaving it absent, because the case
    /// before it seeded the same id — `…00d2` carries ten of the fourteen and
    /// `…00d0` the other four.
    ///
    /// Order is witnessed per case for the eleven the worker awaits and not for the
    /// three purges, which `super::run` hands off to tasks of their own behind a
    /// `FireAndForget`, so a purge's call can land in the window of the case admitted
    /// after it. The multiset the walk compares at the end covers all fourteen and
    /// is exact: three waits each consume one call and there are three calls.
    #[tokio::test]
    async fn every_recorded_folder_op_leaves_the_creator_unanswered() {
        let cases = recorded_edit_cases("folders", FOLDER_REPLAYED, &[]);
        let frame = edit_frame();
        // The editor is the actor all fourteen cases raise and the creator is the
        // agent the barrier create belongs to; seating both is
        // `a_held_purge_does_not_hold_up_another_viewers_create`'s shape. Both feeds
        // are drained first, because the seats' own packets are `AvatarPacket::Full`
        // and its neighbours, which `PacketCategory::of` puts in `Task` beside a
        // create answer, so no category filter can tell them apart and the drain is
        // what separates them.
        let editor_feed = seated(&frame, editor()).await;
        let creator_feed = seated(&frame, creator()).await;
        editor_feed.take_avatar_packets(usize::MAX);
        creator_feed.take_avatar_packets(usize::MAX);

        let mock = MockCreate::new();
        let (client, _assets) = create_service(mock.clone()).await;
        let inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let _worker = super::spawn(Arc::clone(&frame), inbox, client, None, gates());

        // Everything the editor's circuit carried across the walk, each beside the
        // case whose window it fell in.
        let mut posted: Vec<(String, String)> = Vec::new();
        let mut before = 0usize;
        for case in &cases {
            let what = name(case);
            let input = &case["input"];
            let actor = editor();
            let folder_id = fixture_uuid(&fixture_text(input, "folderId", &what));
            let op = fixture_text(input, "op", &what);
            let want = recorded_folder_calls(case);

            if fixture_flag(input, "rowMissing", &what) {
                lock(&mock.folders).remove(&folder_id);
            } else {
                mock.seed_row(
                    folder_id,
                    folder_row(
                        folder_id,
                        actor,
                        fixture_uuid(&fixture_text(input, "rowParentId", &what)),
                        fixture_number(input, "rowType", &what) as i32,
                        1,
                        &fixture_text(input, "rowName", &what),
                    ),
                );
            }
            *lock(&mock.answer) = !fixture_flag(input, "writeRefused", &what);
            *lock(&mock.write_status) = if fixture_flag(input, "writeThrows", &what) {
                vec![503]
            } else {
                Vec::new()
            };
            *lock(&mock.write_body) = None;

            frame
                .inventory_folder_op(actor, folder_job_from(case, actor).op)
                .expect("the folder op is admitted");
            wait_for_new_served(&mock, before, want.len()).await;
            let served = mock.timeline();
            let window = served[before..].to_vec();
            before = served.len();
            if op != "purge" {
                assert_eq!(
                    window,
                    want,
                    "{what}: the door served the pin's {} call(s) in the pin's order",
                    want.len()
                );
            }
            posted.extend(drained_as(&what, &editor_feed));
        }
        let walked = before;

        // The barrier, and the fourteenth case's window closed after it. The
        // fourteenth is a purge and its write is made on a pool thread, so the
        // worker leaving it does not mean the purge is spent; what the barrier has to
        // prove is that every *job* has left `super::run`, and a purge posts nothing
        // either way.
        *lock(&mock.answer) = true;
        *lock(&mock.write_status) = Vec::new();
        *lock(&mock.write_body) = None;
        mock.seed(packet_folder(), creator());
        let barrier = 0x911_0007;
        frame
            .inventory_create_item(
                creator(),
                CreateItem {
                    callback_id: barrier,
                    folder_id: packet_folder(),
                    transaction_id: Uuid::nil(),
                    next_owner_mask: 0x82_000,
                    asset_type: 7,
                    inv_type: 7,
                    sub_type: 0,
                    name: "Q948FolderSilence".to_owned(),
                    description: "made-by-Q948".to_owned(),
                    creation_date: 1_700_000_000,
                },
            )
            .expect("the create is admitted");

        let mut seen = Vec::new();
        for _ in 0..500 {
            seen.extend(create_updates(&creator_feed));
            if !seen.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            seen.len(),
            1,
            "the creator is told about the barrier create once, which is the proof \
             every folder job has left the worker; the walk served {} calls and the \
             timeline is now {:?}",
            walked,
            mock.timeline()
        );
        assert_eq!(seen[0].0, creator(), "and it is told to the creator");
        assert_eq!(
            seen[0].1, barrier,
            "the packet is the barrier create's and not a folder op's, so the feed \
             read below is a live one and its silence is the folder ops' silence"
        );

        let last = name(cases.last().expect("the fixture carries folder cases"));
        posted.extend(drained_as(&last, &editor_feed));

        // The walk's calls as a multiset against the fourteen cases' recorded calls.
        // A multiset and not an order because of the three purges' hand-off, which
        // the per-case comparison above excepts; order is witnessed there for the
        // eleven the worker awaits, and by [`every_recorded_folder_replays`] for all
        // fourteen against a mock of their own.
        let mut served = mock.timeline()[..walked].to_vec();
        let mut owed: Vec<String> = cases.iter().flat_map(recorded_folder_calls).collect();
        served.sort_unstable();
        owed.sort_unstable();
        assert_eq!(
            served,
            owed,
            "the fourteen folder ops served exactly the {} calls the pin made",
            owed.len()
        );
        assert!(
            posted.is_empty(),
            "the editor's circuit carried nothing across the fourteen folder ops and \
             the create's window, which is the silence the pin's four folder handlers \
             leave; what it carried was {posted:?}"
        );
    }

    /// The rig's region and the place it puts its creator, which are the three the
    /// landmark text is formatted over (309-312) and which the recording does not
    /// carry as inputs: `Program.cs`'s `RegionId` and `Position`. A replay supplies
    /// them as facts and compares the pin's own text against what Ferroan formats
    /// from them, so the two formatters are what is compared and not the rig's
    /// constants against themselves.
    const CREATE_REGION_ID: &str = "00000000-0000-4000-8000-000000000060";
    const CREATE_POSITION: [f32; 3] = [120.0, 130.0, 25.0];
    const CREATE_REGION_HANDLE: u64 = 0;

    /// The agent the rig calls `Other` (`Program.cs` 55), which is the owner
    /// `create-in-a-folder-owned-by-another-agent` seats under so 182-184's
    /// `folder.Owner.NotEqual(remoteClient.AgentId)` is the test that refuses.
    const CREATE_OTHER: &str = "00000000-0000-4000-8000-000000000003";

    /// The calls one recorded Q948 create case says the pin made, mapped to the
    /// terms [`MockCreate`] records them in. The two viewer-side answers 1777 and
    /// 1781 make are not service calls and are compared where they land, as
    /// [`recorded_edit_calls`] does for Q912's; `assetGetMetadata` is in no case's
    /// list today, because no case registers a script engine and 215's
    /// `AnyEngineAcceptsCompileTarget` is false, and a name outside the map fails
    /// the replay rather than passing over it.
    fn recorded_create_calls(case: &serde_json::Value) -> Vec<String> {
        let what = name(case);
        fixture_array(&case["expected"], "calls", &what)
            .into_iter()
            .filter_map(|call| {
                let call = call
                    .as_str()
                    .unwrap_or_else(|| panic!("{what}: a recorded call is text"));
                if let Some(id) = call.strip_prefix("getFolder:") {
                    return Some(format!("METHOD=GETFOLDER:{id}"));
                }
                if call.starts_with("folderForType:") {
                    // 177's read and 629's, which the inventory service answers the
                    // same way and whose type the call string carries.
                    return Some("METHOD=GETFOLDERFORTYPE".to_owned());
                }
                let verb = match call {
                    "addItem" => "ADDITEM",
                    "rootFolder" => "GETROOTFOLDER",
                    "assetStore" => "STOREASSET",
                    "createUpdate" | "agentAlert" => return None,
                    other => panic!(
                        "{what}: the recording carries a call this map does not know: {other}"
                    ),
                };
                Some(format!("METHOD={verb}"))
            })
            .collect()
    }

    /// The facts one recorded create case's landmark branch and settings branch are
    /// formatted and answered over: the rig's region and position, the case's own
    /// presence, and the environment module's two answers (229-232).
    fn recorded_facts(case: &serde_json::Value) -> InventoryCreateFacts {
        let what = name(case);
        let input = &case["input"];
        InventoryCreateFacts {
            present: fixture_flag(input, "present", &what),
            position: CREATE_POSITION,
            region_id: fixture_uuid(CREATE_REGION_ID),
            region_handle: CREATE_REGION_HANDLE,
            environment: fixture_flag(input, "environmentModule", &what),
            settings_asset: fixture_uuid(&fixture_text(input, "environmentAssetId", &what)),
        }
    }

    /// The job one recorded create case raises: the eleven arguments
    /// `LLClientView.HandleCreateInventoryItem` (10411-10427) raises
    /// `CreateNewInventoryItem` (162-302) with, and the circuit's own agent as the
    /// actor. A case whose `creationDate` is null left the date to the decoder's
    /// `Util.UnixTimeSinceEpoch()` at 10426, which is the circuit's and not this
    /// door's, so the job carries this run's clock and the row's
    /// `creationDateIsNow` is what is compared.
    fn create_job_from(case: &serde_json::Value, actor: Uuid) -> CreateJob {
        let what = name(case);
        let input = &case["input"];
        let creation_date = match input["creationDate"].as_i64() {
            Some(date) => date as i32,
            None => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("the clock is after the epoch")
                .as_secs() as i32,
        };
        CreateJob {
            actor,
            item: CreateItem {
                callback_id: fixture_number(input, "callbackId", &what) as u32,
                folder_id: fixture_uuid(&fixture_text(input, "folderId", &what)),
                transaction_id: fixture_uuid(&fixture_text(input, "transactionId", &what)),
                next_owner_mask: fixture_number(input, "nextOwnerMask", &what) as u32,
                asset_type: fixture_number(input, "type", &what) as i8,
                inv_type: fixture_number(input, "invType", &what) as i8,
                sub_type: fixture_number(input, "subType", &what) as u8,
                name: fixture_text(input, "itemName", &what),
                description: fixture_text(input, "description", &what),
                creation_date,
            },
            circuit: None,
            slot: MoveSlot::none(),
        }
    }

    /// The twenty-six recorded create names both create replays walk, in the
    /// fixture's own order. Two replays walk this array — the service half and the
    /// circuit's — and neither may widen quietly: [`recorded_edit_cases`] asserts
    /// that the replayed names and the listed ones are the fixture's whole
    /// `creates` array, so a case added to the recording reddens both until it is
    /// named here or walked.
    const CREATE_REPLAYED: &[&str] = &[
        "create-an-object",
        "create-a-notecard",
        "create-a-material",
        "create-clothing-keeps-its-subtype",
        "create-a-bodypart-keeps-its-subtype",
        "create-a-landmark",
        "create-a-landmark-whose-store-answers-with-another-uuid",
        "create-a-landmark-whose-store-answers-with-nothing",
        "create-a-settings-item",
        "create-a-settings-item-with-no-environment-module",
        "create-a-settings-item-whose-default-asset-is-nil",
        "create-a-script",
        "create-a-script-restricted-to-administrators",
        "create-refused-by-the-create-gate",
        "create-with-no-presence",
        "create-in-a-folder-owned-by-another-agent",
        "create-in-a-missing-folder",
        "create-in-a-missing-folder-of-an-undefined-type",
        "create-the-add-is-refused-and-no-folder-is-found",
        "create-the-add-throws",
        "create-the-add-is-refused-over-the-wire",
        "create-the-add-answers-503-over-the-wire",
        "create-the-add-answers-malformed-xml-over-the-wire",
        "create-an-animation-set",
        "create-with-a-transaction-id",
        "create-with-the-decoders-own-creation-date",
    ];

    /// The one recorded create name neither replay walks, listed beside the item
    /// that owes it. Its road is `Scene.AddInventoryItem`'s own folder resolution
    /// (628-650) and then `ChangePlacement` (674-688) — a `getFolder` for the
    /// parent (680), `SendRemoveInventoryItems` (681), the two-array
    /// `SendBulkUpdateInventory` (682) and the alert that names both folders
    /// (686) — and the recording carries all four behind the second `addItem`,
    /// between it and 1777's `createUpdate`.
    ///
    /// **Q941** gave them a path. [`crate::take_drive::placement_notice`] builds
    /// 676-679's seat read, 680's read and 683-685's text, and the copy's, the
    /// link's, the give's and the two task-item roads all post what it returns
    /// off [`crate::take_drive::AddOutcome::Moved`]. The create's road does not:
    /// [`finish_create`] takes no frame and no `send`, and 1810 folds the `Moved`
    /// into [`CreateEnd::Made`] under `added()` (663-665), so the notice is never
    /// built here and the item lands where the pin says it lands with nothing
    /// posted about the landing. [`recorded_create_calls`] would not see the two
    /// packets either way — it maps the recording's names to service terms and
    /// knows no name for 681's or 682's, which are viewer deliveries and not
    /// service calls, and an unmapped name reddens it.
    ///
    /// The circuit replay owes it the same listing for a reason of its own and
    /// not only this one: the alert that case records is the placement notice at
    /// 686 and not 1781's, so a replay that compares what the creator is told and
    /// not only what the service was asked would compare an alert the road has no
    /// path to build.
    const CREATE_NOT_YET: &[(&str, &str)] = &[(
        "create-the-first-add-is-refused",
        "Q941: a first add refused inside a create walks \
         `Scene.AddInventoryItem`'s own folder resolution (628-650) and then \
         `ChangePlacement` (674-688) — a `getFolder` for the parent (680), \
         `SendRemoveInventoryItems` (681), the two-array \
         `SendBulkUpdateInventory` (682) and the alert that names both folders \
         (686) — and the recording carries all four behind the second \
         `addItem`. Q941's `take_drive::placement_notice` builds them and the \
         copy's, the link's, the give's and the two task-item roads post them \
         off `AddOutcome::Moved`, but the create's road does not call it: \
         `finish_create` takes no frame and no `send` and folds the `Moved` \
         into `CreateEnd::Made` at 1810",
    )];

    /// The one recorded create the circuit replay compares against a reason of its
    /// own rather than against the recording's reply, because the frame answers the
    /// environment pair off the shipped module and the rig answered it off a fake.
    /// Named here and compared inside the loop and not listed beside
    /// [`CREATE_NOT_YET`], which [`recorded_edit_cases`] reserves for a case a
    /// road of this file does not yet walk: a reason that names no item reddens
    /// there.
    const CREATE_WITHOUT_AN_ENVIRONMENT_MODULE: &str = "create-a-settings-item";

    /// The inventory service one recorded create case's rig held, seeded the way
    /// the oracle's rig held it: 173's row — or nothing at all, for a missing
    /// folder or one belonging to another agent — 177's and 629's fallback
    /// folders, the add's answer, and the store's for a case that stores one.
    ///
    /// The add is the interesting seed. Twenty-four cases take the rig's fake;
    /// the three that answer over a listener take the status and the bytes the
    /// pinned connector read, so that 836's check, 838's length gate and 841's
    /// stream parse are met by the same bytes on both sides.
    ///
    /// Neither create replay compares a seed against the recording, and neither
    /// should: the seed is what makes the run reach the road the case earned, and
    /// the evidence is on the other side of it — the recording's `addReplies`
    /// entries against what the mock served in one replay, and the packets the
    /// circuit carries in the other. The one thing a seed does carry is its own
    /// witness, the assertion below that a wire case reached the add at all: an
    /// early exit would leave those entries unwatched and both replays green.
    fn seeded_create_mock(case: &serde_json::Value, actor: Uuid) -> MockCreate {
        let what = name(case);
        let input = &case["input"];
        let expected = &case["expected"];
        let mock = MockCreate::new();
        let folder_id = fixture_uuid(&fixture_text(input, "folderId", &what));
        // The row 173 reads. A case whose folder is missing seeds nothing, and a
        // case whose folder belongs to somebody else seeds one under the other
        // agent, which is 182-184's test and not a missing row.
        if !fixture_flag(input, "folderMissing", &what) {
            let owner = if fixture_flag(input, "folderOwnedByOther", &what) {
                fixture_uuid(CREATE_OTHER)
            } else {
                actor
            };
            mock.seed_row(
                folder_id,
                folder_row(
                    folder_id,
                    owner,
                    Uuid::nil(),
                    fixture_number(input, "folderType", &what) as i32,
                    1,
                    &fixture_text(input, "folderName", &what),
                ),
            );
        }
        // 177's and 629's fallbacks, which the rig's two fakes answer for every
        // case and this one answers for none: `NoFallbackFolder` is the road to
        // 646-648's log and then to 1781's alert.
        if !fixture_flag(input, "noFallbackFolder", &what) {
            *lock(&mock.typed) = Some(folder_row(
                fixture_uuid(EDIT_OBJECT_FOLDER),
                actor,
                Uuid::nil(),
                0,
                0,
                "objects",
            ));
            *lock(&mock.root) = Some(folder_row(
                fixture_uuid(EDIT_ROOT_FOLDER),
                actor,
                Uuid::nil(),
                0,
                0,
                "root",
            ));
        }
        // Q948 review FIX 2: the reply `AddReply` names, empty for the twenty-four
        // cases the rig's fake answers. Read once here because three places below
        // need it — the seed, the `threw` comparison and the entries comparison.
        let wire = fixture_text(input, "addReply", &what);
        if fixture_flag(input, "addThrows", &what) {
            *lock(&mock.write_status) = vec![503];
        } else if !wire.is_empty() {
            // The three replies the pinned connector read over the wire, seeded
            // as the status and the body the oracle's listener answered them with
            // so that 836's check, 838's length gate and 841's stream parse are
            // met by the same bytes on both sides. `refused` is the false
            // `CheckReturn` (131-146) reads out of a `RESULT False`, which is
            // `result_reply(false)` and not a separate document; `unavailable` is
            // the status 836 throws on, and it carries no body because nothing
            // reads one — the throw is at 836 and the gate at 838 is behind it;
            // `malformed` is the 24 bytes [`MALFORMED_MOVE_REPLY`] names for
            // Q854's move, posted here at the add and reaching the same
            // `ScanXmlResponse` throw at `ServerUtils.cs` 477.
            //
            // The seed is not the evidence. What the evidence is, is the entry
            // the recording carries beside it, compared below against what the
            // mock served and against the case's own kind: a wire reply folded
            // into a refusal would walk 625's fallback and reach 1781's alert,
            // and the recording says which of the three it was.
            match wire.as_str() {
                "refused" => *lock(&mock.answer) = false,
                "unavailable" => {
                    *lock(&mock.write_status) = vec![503];
                    *lock(&mock.write_body) = Some(String::new());
                }
                "malformed" => *lock(&mock.write_body) = Some(MALFORMED_MOVE_REPLY.to_owned()),
                other => panic!(
                    "{what}: the recording carries an add reply this map does not \
                     know: {other}"
                ),
            }
            // A case that answers its add over the wire gets past the create
            // gate, the folder read and the presence test, so it reaches the
            // entries comparison below the four early exits and not one of them.
            // Asserted and not assumed, because an exit taken would leave the
            // recording's entries unwatched and the replay still green.
            assert!(
                recorded_create_calls(case)
                    .iter()
                    .any(|call| call == "METHOD=ADDITEM"),
                "{what}: and the pin reached the add, which is the only road the \
                 responder is on"
            );
        } else if fixture_number(input, "addRefusals", &what) > 0 {
            // Every add is refused, which is the only road 1779-1785 has: the
            // first-add-and-fallback case is the one listed above, and it is the
            // only one whose adds answer differently to each other.
            *lock(&mock.answer) = false;
        }
        let stored = fixture_array(expected, "storedAssets", &what);
        if let Some(row) = stored.first() {
            let answer = match fixture_text(&case["input"], "storeAnswer", &what).as_str() {
                "keep" => AssetAnswer::Echo,
                "replace" => {
                    AssetAnswer::Replaced(fixture_uuid(&fixture_text(row, "storedId", &what)))
                }
                "empty" => AssetAnswer::Zero,
                other => {
                    panic!("{what}: the recording carries an unknown store answer {other}")
                }
            };
            mock.answer_asset_with(answer);
        }
        mock
    }
    /// Q948 (P5.117): every recorded create replayed against the recording's own
    /// facts — what the pinned `BasicInventoryAccessModule.CreateNewInventoryItem`
    /// (`InventoryAccessModule.cs` 162-302 at Pin10 `7dbaf74dd6`) asked the
    /// inventory and asset services for, the item and the asset it built, the masks
    /// each of 224's six arms set, and the reply or the alert the creator got.
    ///
    /// The replay drives the two service doors [`create_job`] opens before
    /// [`perform_create`] — 170-171's gate and 173-183's folder read — and then the
    /// switch and the tail call, in the pin's order, over the rig's own facts. It
    /// does not drive [`create_job`] itself because that takes its facts from the
    /// frame's seat, and a mapless frame carries no region: the landmark text is
    /// compared against the pin's own and the two would then be compared over two
    /// different regions. The Q911 tests beside this one drive [`perform_create`]
    /// the same way and for the same reason.
    ///
    /// Twenty-six of the twenty-seven names are the recording's, walked below, and
    /// one is listed beside the item that owes it. A case in neither list reddens,
    /// as [`recorded_edit_cases`] asserts.
    #[tokio::test]
    async fn every_recorded_create_replays() {
        let cases = recorded_edit_cases("creates", CREATE_REPLAYED, CREATE_NOT_YET);

        for case in &cases {
            let what = name(case);
            let input = &case["input"];
            let expected = &case["expected"];
            let actor = editor();
            let job = create_job_from(case, actor);
            let facts = recorded_facts(case);
            let gates = recorded_link_gates(case);
            let synthetic = !fixture_flag(input, "allowCreate", &what);

            let mock = seeded_create_mock(case, actor);
            let folder_id = job.item.folder_id;
            let stored = fixture_array(expected, "storedAssets", &what);
            let wire = fixture_text(input, "addReply", &what);
            let (client, assets) = create_service(mock.clone()).await;
            let frame = edit_frame();
            if facts.present {
                seated(&frame, actor).await;
            }

            // 170-171's gate. The rig's two answers are the shipped rule over an LSL
            // item and a bare handler on the permissions hub over an object, and
            // Ferroan has the rule and not the handler, so the shipped one is compared
            // against what the pin did and the synthetic one is the divergence branch.
            let gate_admits = create_gate_admits(&frame, &gates, actor, job.item.inv_type).await;
            let pin_spent = !fixture_array(expected, "calls", &what).is_empty();
            if synthetic {
                // `create-refused-by-the-create-gate` stands for a region whose hub
                // carries a handler answering false over an object type. Ferroan's
                // gate is `PermissionsModule.CanCreateUserInventory` (2478-2488),
                // whose two clauses refuse an LSL item under `Administrators` and
                // nothing else, so a stock region makes the item and answers it, and
                // what is compared here is Ferroan's own answer and not the pin's —
                // the divergence `every_recorded_link_replays` asserts for its own
                // synthetic case, over the create's call site.
                assert!(!pin_spent, "{what}: the pin made no call at all");
                assert!(
                    gate_admits,
                    "{what}: and Ferroan's gate admits an object type"
                );
                assert!(
                    folder_admits(&client, actor, job.item.folder_id, job.item.inv_type).await,
                    "{what}: and 173-183's read admits the folder the pin's would have"
                );
                let end = perform_create(&job, facts, &client, None).await;
                assert!(
                    matches!(end, CreateEnd::Made(_)),
                    "{what}: and Ferroan makes the item the pin refused"
                );
                assert_eq!(
                    mock.timeline(),
                    [
                        format!("METHOD=GETFOLDER:{folder_id}"),
                        "METHOD=ADDITEM".to_owned(),
                    ],
                    "{what}: which is the read and the add the pin would have made"
                );
                continue;
            }
            if !gate_admits {
                // 171's bare return. The recording's sequences are empty and so is
                // Ferroan's call list, which is what puts the gate ahead of 173's read
                // and not merely ahead of the add.
                assert!(!pin_spent, "{what}: and the pin spent no call either");
                assert_eq!(
                    mock.timeline(),
                    Vec::<String>::new(),
                    "{what}: Ferroan's gate returned before 173's read"
                );
                continue;
            }

            // 173-183's read, which `create_job` makes before the switch.
            let folder_ok =
                folder_admits(&client, actor, job.item.folder_id, job.item.inv_type).await;
            if !folder_ok {
                // 181-184: a null row or one the caller does not own, and the pin
                // returns before 185's transaction branch and before 199's presence
                // test. The recording's call list ends at the read.
                assert_eq!(
                    mock.timeline(),
                    recorded_create_calls(case),
                    "{what}: Ferroan's calls are the pin's, in the order the pin made them"
                );
                continue;
            }
            if !facts.present {
                // 199's false and 296-301's else: the read is spent and nothing else
                // is, which is the order this case exists to record.
                assert_eq!(
                    mock.timeline(),
                    recorded_create_calls(case),
                    "{what}: and that the presence test came after the read and not before"
                );
                continue;
            }

            let end = perform_create(
                &job,
                facts,
                &client,
                (!stored.is_empty()).then_some(&assets),
            )
            .await;

            assert_eq!(
                mock.timeline(),
                recorded_create_calls(case),
                "{what}: Ferroan's calls are the pin's, in the order the pin made them"
            );
            // 177's and 629's read carry the folder type they asked for and the
            // mock's timeline names the method and not the term, so the type is
            // compared off the posted bodies and not off the order: a worker that
            // asked for the wrong type would still match the timeline above.
            let asked: Vec<String> = recorded_type_lookups(case)
                .iter()
                .map(|code| code.to_string())
                .collect();
            if !asked.is_empty() {
                let posted: Vec<String> = mock
                    .of_method("GETFOLDERFORTYPE")
                    .iter()
                    .map(|body| field_of(&form_fields(body), "TYPE"))
                    .collect();
                assert_eq!(
                    posted, asked,
                    "{what}: and the folder type each read asked for, which the recording \
                     names on its own `folderForType:` lines"
                );
            }
            assert_eq!(
                fixture_flag(expected, "threw", &what),
                fixture_flag(input, "addThrows", &what)
                    || matches!(wire.as_str(), "unavailable" | "malformed"),
                "{what}: and whether the add's failure left the method, which 1775 has no \
                 catch for"
            );

            // Q948 review FIX 2: the adds, entry by entry, against the recording's
            // own account of what the pinned connector posted and what the service
            // answered. Three of the twenty-seven creates carry an entry, and
            // those three are the three whose add went out through
            // `XInventoryServicesConnector` and a loopback listener in place of the
            // service's other end. The other twenty-four carry none, seventeen of
            // them posting an add the fake service served just the same and seven
            // posting no add at all, which is what the guard below is for: a case
            // with no entry is not compared against a count of zero when the mock
            // served it an add anyway.
            //
            // The seed above is not the evidence and is not compared as though it
            // were: it is what this replay told the mock to answer, and comparing
            // it with the recording alone would compare the oracle with itself. What
            // the entries carry is the other side of each of those — the request the
            // pin's `AddItem` (413-446) really posted, read off the wire by the
            // listener, and the answer the listener really wrote — so the comparison
            // is between the pin's connector and Ferroan's client over the same
            // bytes. The count, the method and path, the term names in order, the
            // length, the status and the body all come from one side and are matched
            // against the other; the kind is matched against the case's own input,
            // which is what binds an entry to the case that earned it.
            let replies = fixture_array(expected, "addReplies", &what);
            let posted = mock.of_method("ADDITEM");
            // The twenty-four cases whose add went to the fake service rather than
            // over a listener carry no entry, and the mock served them an add just
            // the same, so the counts are only compared where a wire case asks for
            // one. `wire` is what binds an entry to the case that earned it: the
            // kind below reads back from the entry and is matched against it.
            if wire.is_empty() {
                assert!(
                    replies.is_empty(),
                    "{what}: a case that asked for no reply over the wire recorded none"
                );
            } else {
                assert_eq!(
                    replies.len(),
                    posted.len(),
                    "{what}: one recorded entry per add the mock served"
                );
            }
            let served_status = lock(&mock.write_status).first().copied().unwrap_or(200);
            let served_body = lock(&mock.write_body)
                .clone()
                .unwrap_or_else(|| result_reply(*lock(&mock.answer)));
            for (index, (entry, body)) in replies.iter().zip(&posted).enumerate() {
                let at = format!("{what}: add {index}");
                assert_eq!(
                    fixture_text(entry, "method", &at),
                    "POST",
                    "{at}: the connector posts, and posts once"
                );
                assert_eq!(
                    fixture_text(entry, "path", &at),
                    "/xinventory",
                    "{at}: to the path the connector's own constructor (73-80) appends"
                );
                assert_eq!(
                    fixture_text(entry, "kind", &at),
                    wire,
                    "{at}: and the entry is the reply the case asked for"
                );
                let fields = form_fields(body);
                let names: Vec<String> = fields.iter().map(|(key, _)| key.clone()).collect();
                let terms: Vec<String> = fixture_array(entry, "terms", &at)
                    .into_iter()
                    .map(|term| {
                        term.as_str()
                            .unwrap_or_else(|| panic!("{at}: a recorded term is text"))
                            .to_owned()
                    })
                    .collect();
                assert_eq!(
                    terms, names,
                    "{at}: the terms `AddItem` (413-446) builds, in the order \
                     `ServerUtils.BuildQueryString` (355-411) writes them, and which \
                     `crates/ferroan-region/src/inventory.rs` 374-421 reproduces"
                );
                assert_eq!(
                    fixture_number(entry, "bytes", &at) as usize,
                    body.len(),
                    "{at}: and the length the posted body carries"
                );
                assert_eq!(
                    fixture_number(entry, "status", &at) as u16,
                    served_status,
                    "{at}: the status the listener answered with is the status the mock \
                     served"
                );
                assert_eq!(
                    fixture_text(entry, "body", &at),
                    served_body,
                    "{at}: and so are the bytes under it, which for `refused` is the \
                     document `ServerUtils.BuildXmlResponse` (417-433) writes for a \
                     false `RESULT` and not a document of this file's own"
                );
                let threw = fixture_flag(entry, "threw", &at);
                let exception = match &entry["exception"] {
                    serde_json::Value::Null => None,
                    other => Some(
                        other
                            .as_str()
                            .unwrap_or_else(|| panic!("{at}: a recorded exception is text"))
                            .to_owned(),
                    ),
                };
                assert_eq!(
                    threw,
                    fixture_flag(expected, "threw", &what),
                    "{at}: the entry says whether the connector threw, and the run says \
                     the same"
                );
                if threw {
                    let want = if wire == "unavailable" {
                        "HttpRequestException"
                    } else {
                        "XmlException"
                    };
                    assert_eq!(
                        exception.as_deref(),
                        Some(want),
                        "{at}: and what left 847 is 836's status check or 841's reader, \
                         which are not the same exception"
                    );
                } else {
                    assert!(
                        exception.is_none(),
                        "{at}: a connector that answered carries no exception"
                    );
                    assert!(
                        !fixture_flag(entry, "added", &at),
                        "{at}: `CheckReturn` (131-146) read the false the listener's \
                         `RESULT False` carries, and 616 handed it to 617's test"
                    );
                }
            }

            let rows = fixture_array(expected, "createUpdates", &what);
            // The asset id the item has to carry. The recording names it where the
            // store answered with one of its own; where the store left the drawn one
            // alone only the mock knows what that was, so the posted asset's own id
            // is the value. Asserting the recording's `assetIdDrawn` flag on its own
            // would let a create write any id — including the zero an empty answer
            // stands for — onto the item after the store had left it alone, which is
            // the fact that case was recorded to pin.
            let stored_id = rows.first().map(|row| match &row["assetId"] {
                serde_json::Value::Null => mock.stored_asset().id,
                _ => fixture_uuid(&fixture_text(row, "assetId", &what)),
            });
            match end {
                CreateEnd::Nothing => {
                    assert!(
                        rows.is_empty(),
                        "{what}: the pin made no item and sent nothing, and neither did Ferroan"
                    );
                    assert!(
                        fixture_array(expected, "agentAlerts", &what).is_empty(),
                        "{what}: and a create that made no item raised no alert"
                    );
                    // A recording whose add threw has to end here and not merely stop
                    // calling: 1775 has no `catch`, so the throw leaves the method and
                    // the creator is told nothing at all, neither the 267 nor 1781's
                    // alert. Without this the case binds only its call timeline and a
                    // worker that went on to answer the viewer would pass it.
                    assert!(
                        !fixture_flag(expected, "threw", &what)
                            || fixture_flag(input, "addThrows", &what)
                            || matches!(wire.as_str(), "unavailable" | "malformed"),
                        "{what}: and the throw came from the add and not from elsewhere"
                    );
                }
                CreateEnd::Refused(_) => {
                    let alerts = fixture_array(expected, "agentAlerts", &what);
                    assert_eq!(
                        alerts.len(),
                        1,
                        "{what}: 1781's alert is the only answer a refused add earns"
                    );
                    assert!(rows.is_empty(), "{what}: and no create-update went out");
                }
                CreateEnd::Made(item) => {
                    assert!(
                        !fixture_flag(expected, "threw", &what),
                        "{what}: a recording whose add threw ends with no item, so a made \
                         item here would mean Ferroan answered a create the pin abandoned"
                    );
                    assert!(
                        !rows.is_empty(),
                        "{what}: a made item is answered by a recorded reply, and an empty \
                         list here would leave the comparisons below vacuous"
                    );
                    assert!(
                        fixture_array(expected, "agentAlerts", &what).is_empty(),
                        "{what}: and a made item raises no alert"
                    );
                    let answer = create_update_item(&item);
                    if let Some(want) = stored_id {
                        assert_eq!(
                            answer.asset_id, want,
                            "{what}: the 267 carries the id the store left on the asset, \
                             whether that was the drawn one or the answer's"
                        );
                    }
                    for row in &rows {
                        assert_create_update(&answer, row, &what);
                    }
                    // Q948 review FIX 4: the recording's two comparisons, made here
                    // over the same two things and not over the row's own text. A
                    // null `assetId` says only that the id is outside
                    // `CreateAssetIdValue`'s membership list, and `assetIdDrawn`
                    // then labels that null "drawn", so an unrelated random UUID
                    // substituted on a landmark item records the same text the drawn
                    // one does; `creationDateIsNow` is read off the case's input
                    // alone, so a clock-dated item whose returned date was zeroed
                    // records the same text one carrying the clock's does. Each is
                    // now a comparison against what the run observed, and the flag
                    // is compared here against the same two things: the asset the
                    // mock's store endpoint kept, which is the store's id on this
                    // side, and 1769's unchanged pass-through of the date the
                    // module was given, which is the only date a create can carry.
                    for row in &rows {
                        assert!(
                            fixture_flag(row, "creationDateIsTheSuppliedOne", &what),
                            "{what}: the item carries the date the module was given, which \
                             1769 stores unchanged, and not another reading of a clock"
                        );
                        match stored.first() {
                            Some(_) => {
                                assert!(
                                    fixture_flag(row, "assetIdIsTheStoredOne", &what),
                                    "{what}: the item's asset is the id the store left on \
                                     the asset"
                                );
                                // The same comparison over this side's observation,
                                // which is what stops the line above from being a
                                // reading of the recording alone. The id the store
                                // left is what the mock's store endpoint **answered**
                                // and not the id it was posted: `stored_asset` decodes
                                // the request, so its id is the drawn one 1650 drew,
                                // which is 218's input and not its result. The three
                                // answers the create fixture seats are the ones the
                                // match at 7772-7780 names — `Echo` answers the posted
                                // id, `Zero` answers nothing and leaves the asset on it,
                                // and `Replaced` answers an id of its own — and the
                                // other six [`AssetAnswer`] variants belong to Q911's
                                // own unit tests, none of which reaches this replay.
                                let store_left = match &*lock(&mock.asset_answer) {
                                    AssetAnswer::Replaced(id) => *id,
                                    _ => mock.stored_asset().id,
                                };
                                assert_eq!(
                                    answer.asset_id, store_left,
                                    "{what}: and the item carries the id the mock's own \
                                     store endpoint left on the asset, which is the \
                                     flag's other side"
                                );
                            }
                            None => assert!(
                                row["assetIdIsTheStoredOne"].is_null(),
                                "{what}: a case that stores nothing has no store's id to \
                                 compare the item's asset with, and the row says so"
                            ),
                        }
                    }
                    // The request as well as the reply. `add_item` posts
                    // twenty-three terms (`crates/ferroan-region/src/inventory.rs`
                    // 374-421), `METHOD` among them and already selected on by
                    // `of_method` above; the row carries nineteen of the rest as
                    // values, `GroupOwned` spelled the connector's way and not the
                    // recording's, and the three that follow a drawn one — `ID`,
                    // `AssetID` and `CreationDate` — are read conditionally, as
                    // `assert_stored` reads Q912's two. Nineteen plus the three
                    // plus `METHOD` is the twenty-three the wire entries' `terms`
                    // lists above carry, which is the count FIX 2 put on the record.
                    if let Some(body) = mock.of_method("ADDITEM").first() {
                        let fields = form_fields(body);
                        let one = |key: &str| field_of(&fields, key);
                        // Every case here makes exactly one item, so the one row the
                        // recording carries is the row the one add posted.
                        let row = &rows[0];
                        for (term, key) in [
                            ("Folder", "folder"),
                            ("Owner", "owner"),
                            ("Name", "name"),
                            ("Description", "description"),
                            ("CreatorId", "creatorId"),
                            ("CreatorData", "creatorData"),
                            ("GroupID", "groupId"),
                            ("ExperienceID", "experienceId"),
                        ] {
                            assert_eq!(
                                one(term),
                                fixture_text(row, key, &what),
                                "{what}: the add carries the row's own {key}"
                            );
                        }
                        for (term, key) in [
                            ("AssetType", "assetType"),
                            ("InvType", "invType"),
                            ("CurrentPermissions", "currentPermissions"),
                            ("BasePermissions", "basePermissions"),
                            ("NextPermissions", "nextPermissions"),
                            ("EveryOnePermissions", "everyOnePermissions"),
                            ("GroupPermissions", "groupPermissions"),
                            ("SalePrice", "salePrice"),
                            ("SaleType", "saleType"),
                            ("Flags", "flags"),
                        ] {
                            assert_eq!(
                                one(term),
                                fixture_number(row, key, &what).to_string(),
                                "{what}: the add carries the row's own {key}"
                            );
                        }
                        assert_eq!(
                            one("GroupOwned"),
                            if fixture_flag(row, "groupOwned", &what) {
                                "True"
                            } else {
                                "False"
                            },
                            "{what}: 1767's boolean, spelled the way the connector writes it"
                        );
                        assert!(
                            fixture_flag(row, "idGenerated", &what),
                            "{what}: the row's id is a drawn one, which 1756 made"
                        );
                        let drawn_id: Uuid = one("ID")
                            .parse()
                            .unwrap_or_else(|error| panic!("{what}: the add's item id: {error}"));
                        assert_eq!(
                            drawn_id.get_version_num(),
                            4,
                            "{what}: 1756's UUID.Random() is a version 4"
                        );
                        match &row["assetId"] {
                            serde_json::Value::Null => assert!(
                                fixture_flag(row, "assetIdDrawn", &what),
                                "{what}: a null asset id is one the run drew, and the row says so"
                            ),
                            _ => assert_eq!(
                                one("AssetID"),
                                fixture_text(row, "assetId", &what),
                                "{what}: the add carries the id the store left on the asset"
                            ),
                        }
                        if let Some(want) = stored_id {
                            assert_eq!(
                                one("AssetID"),
                                want.to_string(),
                                "{what}: and the posted term is the id the mock's own asset \
                                 carries, which is what the recording's null stands for"
                            );
                        }
                        let dates = values(&fields, "CreationDate");
                        assert_eq!(dates.len(), 1, "{what}: the add carries one creation date");
                        let date: i64 = dates[0].parse().unwrap_or_else(|error| {
                            panic!("{what}: the add's creation date: {error}")
                        });
                        assert_date(
                            date,
                            match row["creationDate"].as_i64() {
                                Some(want) => RecordedDate::Fixed(want),
                                None => RecordedDate::Now,
                            },
                            &what,
                        );
                    }
                    assert_eq!(
                        fixture_array(expected, "callbackIds", &what).len(),
                        rows.len(),
                        "{what}: one callback id per reply, the packet's own"
                    );
                }
            }

            if let Some(row) = stored.first() {
                let held = mock.stored_asset();
                assert_eq!(
                    held.name,
                    fixture_text(row, "name", &what),
                    "{what}: 209-210"
                );
                assert_eq!(
                    held.description,
                    fixture_text(row, "description", &what),
                    "{what}: 214's description"
                );
                assert_eq!(
                    held.type_code,
                    fixture_number(row, "assetType", &what) as i8,
                    "{what}: 1652's asset type"
                );
                assert_eq!(
                    held.creator_id,
                    fixture_text(row, "creatorId", &what),
                    "{what}: 214's creator scope"
                );
                assert_eq!(
                    held.data.len(),
                    fixture_number(row, "dataLength", &what) as usize,
                    "{what}: 208's bytes"
                );
                assert_eq!(
                    String::from_utf8_lossy(&held.data),
                    fixture_text(row, "dataText", &what),
                    "{what}: 309-312's text over the rig's own region, position and handle"
                );
            }
        }

        // The wording as well as the count, and read over the whole array rather
        // than per case so that it cannot pass vacuously: twenty-four of these
        // twenty-six record no alert at all, and the two that do —
        // `create-the-add-is-refused-and-no-folder-is-found` and
        // `create-the-add-is-refused-over-the-wire` — are the two that walk 1781's
        // road, so a per-case loop would assert nothing on twenty-four of them.
        // `create-the-first-add-is-refused` records an alert of its own, the
        // fallback folder's notice rather than 1781's, and Q941 owes the case that
        // walks it; it is listed beside that item and not in this array, which is
        // why the count is of twenty-six and not of twenty-seven.
        //
        // The worker's alert carries no text — `OpDelivery::FailedToCreate` is a
        // marker and the frame builds the packet from `CREATE_FAILED_ALERT` — so
        // the frame's own test, which compares the packet against that same
        // constant, is the code witnessing itself, and the recording is the only
        // thing that ties the two together. This is the wording Q912's copy replay
        // asserts over its eleven, over the create's twenty-six.
        let alerts: Vec<String> = cases.iter().flat_map(recorded_alerts).collect();
        assert!(
            !alerts.is_empty(),
            "no recorded create alert at all, so the wording below would prove nothing \
             and `create-the-add-is-refused-and-no-folder-is-found` has left the fixture"
        );
        for alert in &alerts {
            assert_eq!(
                alert.as_str(),
                ferroan_scene::inventory_ops::CREATE_FAILED_ALERT,
                "the alert 1781 raises is the constant's word for word, and the recording \
                 is the only thing that says so"
            );
        }
    }

    /// Q948 review FIX 3: every recorded create driven through the circuit its
    /// packet arrived on, and the reply the creator gets read off that circuit —
    /// the forwarded callback id among it.
    ///
    /// [`every_recorded_create_replays`] drives [`perform_create`] and compares the
    /// item, the asset and the add. It supplies the gates and their order itself
    /// and builds the reply payload itself, and it compares the number of recorded
    /// callback ids against the number of recorded rows — so the id a create
    /// forwards is counted and never read. Pin10 forwards the packet's own at
    /// `Scene.Inventory.cs` 1777, `remoteClient.SendInventoryItemCreateUpdate(item,
    /// callbackID)`, `LLClientView.cs` 2896 carrying it unmasked, and the recording
    /// says 71 on every row it carries. A worker that stamped the outgoing 267 with
    /// `0` would still agree on that count, which is the mutation this replay was
    /// written against.
    ///
    /// So this one drives [`create_job`] — the worker's own entry, and the one place
    /// the circuit is read — over a frame with the creator seated, and reads what
    /// the feed carries. Two things come of driving the worker rather than its tail:
    ///
    /// - the circuit is the job's own, stamped here the way
    ///   [`Scene::admit_inventory_edit`] stamps it off the viewer attached at that
    ///   moment, and [`Scene::deliver_op_answer`] seats the packet on **that** feed
    ///   and not on whichever session holds the agent when the add lands (Q912
    ///   FIX 6);
    /// - a case the worker exits early — 170's gate, 173's read, 199's presence test
    ///   — posts nothing at all, and that silence is read off a circuit that exists
    ///   and could have carried something rather than inferred from there being
    ///   nowhere to send.
    ///
    /// The packet's block is compared on its callback and its five identity fields
    /// and not field by field: [`assert_create_update`] has already read the same
    /// item over the other side of the circuit, and what is new here is the callback
    /// and the fact that anything arrived at all.
    ///
    /// Twenty-four of the twenty-six are compared against the recording's own reply.
    /// Two stand aside, each inside the loop and each naming its door where it is
    /// compared: `create-refused-by-the-create-gate` is the synthetic case
    /// `every_recorded_create_replays` sets aside for the same reason — Ferroan has
    /// the shipped rule and not the pin's hub handler, so its gate admits an object
    /// type and the 267 it earns is Ferroan's own — and
    /// [`CREATE_WITHOUT_AN_ENVIRONMENT_MODULE`] is the case the frame's own facts
    /// cannot answer. 226-232 reads `IEnvironmentModule.GetDefaultAsset(subType)`
    /// off the scene, the rig registered a fake that answers the row's own id for
    /// subType 4, and Ferroan's frame answers off the shipped `EnvironmentModule`,
    /// whose `get_default_asset` (`crates/ferroan-scene/src/environment_module.rs`
    /// 658-665) is the pin's three constants and answers the zero UUID for kind 4 —
    /// and a mapless frame installs no module at all, so the pair is `(false, nil)`
    /// and 229-231's null return is the road both sides take. The rig's fake is not
    /// the module. The other two Settings cases record no reply, so a frame with no
    /// module agrees with the recording on them and the loop walks them as ordinary
    /// cases rather than listing them.
    #[tokio::test]
    async fn every_recorded_create_answers_over_the_circuit() {
        let cases = recorded_edit_cases("creates", CREATE_REPLAYED, CREATE_NOT_YET);
        let mut answered = 0usize;
        let mut refused = 0usize;
        let mut silent = 0usize;
        let mut stood_aside = 0usize;

        for case in &cases {
            let what = name(case);
            let input = &case["input"];
            let expected = &case["expected"];
            let actor = editor();
            let mut job = create_job_from(case, actor);
            // Read off the job before it moves, because the worker takes it by
            // value: 1777 forwards the packet's own callback id and 226-232's
            // branch is chosen by the subtype, and both are the job's.
            let callback = job.item.callback_id;
            let sub_type = job.item.sub_type;
            let gates = recorded_link_gates(case);
            let synthetic = !fixture_flag(input, "allowCreate", &what);
            let folder_id = job.item.folder_id;
            let stored = fixture_array(expected, "storedAssets", &what);
            let rows = fixture_array(expected, "createUpdates", &what);
            let alerts = fixture_array(expected, "agentAlerts", &what);
            let callbacks: Vec<u32> = fixture_array(expected, "callbackIds", &what)
                .into_iter()
                .map(|id| match id.as_u64() {
                    Some(id) => id as u32,
                    None => panic!("{what}: a recorded callback id is a number"),
                })
                .collect();

            let mock = seeded_create_mock(case, actor);
            let (client, assets) = create_service(mock.clone()).await;
            let frame = edit_frame();
            // The circuit, which is the feed [`Scene::admit_inventory_edit`]
            // (287-339) reads off `viewers[agent].link.feed` and stamps into the
            // job. A case whose presence is false seats nobody — 199's
            // `TryGetScenePresence` has to answer null for the door at 1266 to fire
            // — and still carries a feed of its own, so that the silence below is
            // read off a circuit and not from there being none to read.
            let feed = if fixture_flag(input, "present", &what) {
                seated(&frame, actor).await
            } else {
                frame.new_feed()
            };
            // Whatever the seat itself put on the circuit, taken before the job runs,
            // so that everything read below is the job's own and not the login's.
            feed.take_avatar_packets(usize::MAX);
            job.circuit = Some(Arc::clone(&feed));

            create_job(
                job,
                &frame,
                &client,
                &gates,
                (!stored.is_empty()).then_some(&assets),
            )
            .await;
            // The barrier. `create_job` posts the 267 and the end of the job on the
            // frame's one request channel and returns, so the feed is read only once
            // everything posted before this read has run — which is what [`settled`]
            // is for a seated viewer. The create's own read is the barrier because
            // `settled` cannot be: a case with no presence seats nobody, so
            // `Request::Read`'s `TryGetScenePresence` would answer `None` for it and
            // the read would not run.
            frame
                .inventory_create_facts(actor, sub_type)
                .expect("a running frame answers the read")
                .wait()
                .await
                .expect("the frame answers the read");

            let (updates, modals, other) = create_answers(&feed);
            // Which of the three doors the case stopped at, and who says so.
            // Twenty-four of the twenty-six are owed the recording's own reply; the
            // two that stand aside are owed what the door leaves — a 267 of the
            // packet's own id at the create gate, and nothing at the environment
            // module, where the frame's own facts end the create before 232's read.
            let aside: Option<&str> = if synthetic {
                Some("the create gate")
            } else if what == CREATE_WITHOUT_AN_ENVIRONMENT_MODULE {
                Some("the environment module")
            } else {
                None
            };
            // The calls, which bind the case to the road it earned. Without them a
            // worker that fell out at 170's gate for every case would agree with the
            // silence below and still pass.
            match aside {
                Some("the create gate") => {
                    assert!(
                        recorded_create_calls(case).is_empty(),
                        "{what}: the pin made no call at all, which is what makes this \
                         case the divergence and not a refusal the two sides share"
                    );
                    assert_eq!(
                        mock.timeline(),
                        [
                            format!("METHOD=GETFOLDER:{folder_id}"),
                            "METHOD=ADDITEM".to_owned(),
                        ],
                        "{what}: Ferroan's gate admits an object type where the pin's \
                         hub handler refused, so the read and the add are what the \
                         handler would have reached"
                    );
                }
                Some("the environment module") => {
                    // 173's read is the pin's and the road stops behind it: 229-231's
                    // null module returns before 232's `GetDefaultAsset`, so the
                    // `addItem` the recording carries is the one call the frame's own
                    // facts cannot reach — and the one the reply below owes nothing
                    // for, for the same reason.
                    assert_eq!(
                        mock.timeline(),
                        [format!("METHOD=GETFOLDER:{folder_id}")],
                        "{what}: 173's read is spent and 229-231's null module ends the \
                         create before 232's `GetDefaultAsset`, so the add the recording \
                         carries is the call the frame's facts cannot reach"
                    );
                }
                None => {
                    assert_eq!(
                        mock.timeline(),
                        recorded_create_calls(case),
                        "{what}: Ferroan's calls are the pin's, in the order the pin \
                         made them"
                    );
                }
                // `aside` is built three arms above and cannot carry anything else,
                // so this is not a fourth door; it is here because a `&str` match is
                // not exhaustive and a wildcard would pass over a name added to it
                // without a word.
                Some(door) => {
                    panic!("{what}: `aside` carries a door this match does not know: {door}")
                }
            }
            assert!(
                other.is_empty(),
                "{what}: and the circuit carried nothing but the create's own answers, \
                 which were {updates:?} and {modals:?}; it also carried {other:?}"
            );

            let (owed, owed_alerts): (Vec<u32>, usize) = match aside {
                Some("the create gate") => (vec![callback], 0),
                Some("the environment module") => (Vec::new(), 0),
                _ => (callbacks.clone(), alerts.len()),
            };
            if aside.is_some() {
                stood_aside += 1;
            } else if !modals.is_empty() {
                refused += 1;
            } else if !updates.is_empty() {
                answered += 1;
            } else {
                silent += 1;
            }

            let sent: Vec<u32> = updates
                .iter()
                .map(|(_, update)| match update.inventory_data.first() {
                    Some(block) => block.callback_id,
                    None => panic!("{what}: a create update carrying no block"),
                })
                .collect();
            assert_eq!(
                sent,
                owed,
                "{what}: the circuit carries {} and the creator is owed {}{} — each with \
                 the callback id 1777 forwards off the packet, which is the value a \
                 worker that stamped the outgoing 267 with `0` would lose and a count \
                 of replies would not",
                sent.len(),
                owed.len(),
                match aside {
                    Some(door) => format!(" (owed by {door} standing in for the recording)"),
                    None => String::new(),
                },
            );
            assert_eq!(
                modals.len(),
                owed_alerts,
                "{what}: and the alert modals on the circuit are the ones the recording \
                 says the creator got"
            );
            for (text, modal) in &modals {
                assert_eq!(
                    text,
                    ferroan_scene::inventory_ops::CREATE_FAILED_ALERT,
                    "{what}: 1781's alert, which the frame builds from the constant and \
                     the recording is the only thing that ties the two together"
                );
                assert!(
                    !modal,
                    "{what}: `SendAlertToUser(remoteClient, message)` (`DialogModule.cs` \
                     84-87) is the two-argument form, so the modal flag is false"
                );
            }
            // The envelope, which is FIX 6's half of the circuit: the packet went out
            // addressed to the agent the circuit belongs to and carrying no
            // transaction id, as 2861-2864's call to the two-argument form leaves it.
            for (agent, update) in &updates {
                assert_eq!(
                    *agent, actor,
                    "{what}: the 267 is addressed to the circuit's own agent and not to \
                     whoever holds the id when the add lands"
                );
                assert_eq!(
                    update.agent_data.transaction_id,
                    Uuid::nil(),
                    "{what}: and the transaction id stays zero, as 2861-2864 leaves it"
                );
                assert_eq!(
                    update.inventory_data.len(),
                    1,
                    "{what}: 1777 sends one block for one item"
                );
                assert_eq!(
                    update.inventory_data[0].item_id.get_version_num(),
                    4,
                    "{what}: 1756's UUID.Random() is a version 4"
                );
            }
            // The block's identity against the recording's own row, so that a reply on
            // the right circuit carrying the wrong item would not pass on the callback
            // alone. The case that stands aside at the create gate records no row —
            // the pin made no item — and its one reply is bound by the callback above
            // and by the version below, which is all a drawn id can be bound by.
            for ((_, update), row) in updates.iter().zip(&rows) {
                let block = &update.inventory_data[0];
                assert_eq!(
                    block.folder_id,
                    fixture_uuid(&fixture_text(row, "folder", &what)),
                    "{what}: the folder the item ended in, which 628-650's fallback may \
                     have moved off the one the packet asked for"
                );
                assert_eq!(
                    block.owner_id,
                    fixture_uuid(&fixture_text(row, "owner", &what)),
                    "{what}: the owner"
                );
                assert_eq!(
                    block.creator_id,
                    ferroan_scene::omv_uuid(&fixture_text(row, "creatorId", &what)),
                    "{what}: the creator"
                );
                assert_eq!(
                    block.inv_type,
                    fixture_number(row, "invType", &what) as i8,
                    "{what}: the inventory type"
                );
                match &row["assetId"] {
                    serde_json::Value::Null => assert!(
                        fixture_flag(row, "assetIdDrawn", &what),
                        "{what}: a null asset id is one the run drew, and the row says so"
                    ),
                    _ => assert_eq!(
                        block.asset_id,
                        fixture_uuid(&fixture_text(row, "assetId", &what)),
                        "{what}: the asset, which the store left on it for a landmark"
                    ),
                }
            }
        }

        // The four roads counted over the whole array rather than per case, so that
        // the comparisons above cannot pass vacuously. The four are exclusive and
        // their sum is the twenty-six, so a worker that delivered nothing at all
        // would move `silent` to twenty-four and empty `answered` and `refused`,
        // and one that delivered a 267 to every create the door does not stand
        // aside for would move `answered` to twenty-four and empty `silent` and
        // `refused`; this tuple is what tells the three runs apart.
        assert_eq!(
            (answered, refused, silent, stood_aside),
            (13, 2, 9, 2),
            "the twenty-six recorded creates divide into thirteen a 267 over the \
             circuit, two an alert, nine nothing at all and two that stand aside: \
             {answered} answered, {refused} refused, {silent} silent, {stood_aside} aside"
        );
    }

    /// The rig's agent, which is `Sender` (`tools/give-oracle/Program.cs` 52) and
    /// the principal every Q912 call names: `remoteClient.AgentId` at 1027, 1605,
    /// 1753 and 1838, and the circuit's authenticated agent and not one the packet
    /// carried. `the_principal_is_the_movers_and_never_one_the_packet_named`
    /// binds this constant to the recording's own `moved` lines; each replay below
    /// binds it to its own `updateItem:` and `PRINCIPAL` lines.
    fn editor() -> Uuid {
        fixture_uuid(MOVER)
    }

    /// One number a recorded Q912 row or block carries.
    fn fixture_number(json: &serde_json::Value, key: &str, what: &str) -> i64 {
        json[key]
            .as_i64()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is a number"))
    }

    /// One piece of text a recorded Q912 row or block carries.
    fn fixture_text(json: &serde_json::Value, key: &str, what: &str) -> String {
        json[key]
            .as_str()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is text"))
            .to_owned()
    }

    /// One boolean a recorded Q912 row or block carries.
    fn fixture_flag(json: &serde_json::Value, key: &str, what: &str) -> bool {
        json[key]
            .as_bool()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is a flag"))
    }

    /// One array a recorded Q912 case carries, as its elements.
    fn fixture_array(json: &serde_json::Value, key: &str, what: &str) -> Vec<serde_json::Value> {
        json[key]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: the recorded {key} is an array"))
            .clone()
    }

    /// One request body's values for one key, as owned strings.
    fn body_values(body: &str, key: &str) -> Vec<String> {
        values(&form_fields(body), key)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// The request bodies one method made, in order.
    fn bodies_for(mock: &MockMove, method: &str) -> Vec<String> {
        mock.bodies()
            .into_iter()
            .filter(|body| body.contains(&format!("METHOD={method}")))
            .collect()
    }

    /// One recorded update block, in the shape the circuit decoded it: the
    /// fourteen fields `LLClientView.HandleUpdateInventoryItem` (10479-10509)
    /// assigns onto the `InventoryItemBase` it raises `OnUpdateInventoryItem`
    /// with.
    fn update_block(block: &serde_json::Value, what: &str) -> UpdateItem {
        UpdateItem {
            id: fixture_uuid(&fixture_text(block, "itemId", what)),
            transaction_id: fixture_uuid(&fixture_text(block, "transactionId", what)),
            folder: fixture_uuid(&fixture_text(block, "folderId", what)),
            name: fixture_text(block, "name", what),
            description: fixture_text(block, "description", what),
            group_id: fixture_uuid(&fixture_text(block, "groupId", what)),
            group_owned: fixture_flag(block, "groupOwned", what),
            group_permissions: fixture_number(block, "groupMask", what) as u32,
            next_permissions: fixture_number(block, "nextOwnerMask", what) as u32,
            everyone_permissions: fixture_number(block, "everyoneMask", what) as u32,
            creation_date: fixture_number(block, "creationDate", what) as i32,
            inv_type: fixture_number(block, "invType", what) as i8,
            sale_price: fixture_number(block, "salePrice", what) as i32,
            sale_type: fixture_number(block, "saleType", what) as u8,
            flags: fixture_number(block, "flags", what) as u32,
        }
    }

    /// One recorded copy block: the five arguments
    /// `LLClientView.HandleCopyInventoryItem` (10519-10521) raises
    /// `OnCopyInventoryItem` with.
    fn copy_block(block: &serde_json::Value, what: &str) -> CopyItem {
        CopyItem {
            callback_id: fixture_number(block, "callbackId", what) as u32,
            old_agent_id: fixture_uuid(&fixture_text(block, "oldAgentId", what)),
            old_item_id: fixture_uuid(&fixture_text(block, "oldItemId", what)),
            new_folder_id: fixture_uuid(&fixture_text(block, "newFolderId", what)),
            new_name: fixture_text(block, "newName", what),
        }
    }

    /// The one block a recorded link case carries. `LinkInventoryItem`'s
    /// `InventoryBlock` is a `Single` (`crates/ferroan-protocol/
    /// message_template.msg` 9133), so the case is not a list and its fields sit
    /// at the top of `input` and not inside one element.
    fn link_block(case: &serde_json::Value, what: &str) -> LinkItem {
        LinkItem {
            callback_id: fixture_number(case, "callbackId", what) as u32,
            folder_id: fixture_uuid(&fixture_text(case, "folderId", what)),
            transaction_id: fixture_uuid(&fixture_text(case, "transactionId", what)),
            old_item_id: fixture_uuid(&fixture_text(case, "oldItemId", what)),
            item_type: fixture_number(case, "type", what) as i8,
            inv_type: fixture_number(case, "invType", what) as i8,
            name: fixture_text(case, "itemName", what),
            description: fixture_text(case, "description", what),
        }
    }

    /// The job one recorded update case raises.
    fn update_job_from(case: &serde_json::Value) -> UpdateJob {
        let what = name(case);
        UpdateJob {
            actor: editor(),
            items: fixture_array(&case["input"], "items", &what)
                .iter()
                .map(|block| update_block(block, &what))
                .collect(),
            // A replay drives the service half and collects what the worker
            // sends; no viewer is attached, so there is no circuit to stamp and
            // the frame's admission is not in this path.
            circuit: None,
            slot: MoveSlot::none(),
        }
    }

    /// The job one recorded copy case raises.
    fn copy_job_from(case: &serde_json::Value) -> CopyJob {
        let what = name(case);
        CopyJob {
            actor: editor(),
            items: fixture_array(&case["input"], "items", &what)
                .iter()
                .map(|block| copy_block(block, &what))
                .collect(),
            circuit: None,
            slot: MoveSlot::none(),
        }
    }

    /// The job one recorded link case raises.
    fn link_job_from(case: &serde_json::Value) -> LinkJob {
        let what = name(case);
        LinkJob {
            actor: editor(),
            link: link_block(&case["input"], &what),
            circuit: None,
            slot: MoveSlot::none(),
        }
    }

    /// The calls one recorded Q912 case says the pin made, narrowed to the calls
    /// the inventory service answers and mapped to the terms the mock records them
    /// in, ids and all: a read-back goes on the timeline as `METHOD=GETITEM:<id>`,
    /// and the recording's own `getItem` line names no id, so the id is taken from
    /// the case's blocks in the order the lines came. An update block names the
    /// item it writes under `itemId` and a copy block the one it copies under
    /// `oldItemId`; a line with no block left to name it fails the replay rather
    /// than guessing. A name outside the map fails it too, as `recorded_calls`
    /// does for the give's cases.
    ///
    /// The three viewer-side answers are not service calls and are compared where
    /// they land instead: `createUpdate` is the packet `CreateNewInventoryItem`
    /// 1777 `OutPacket`s, `agentAlert` is `DialogModule.SendAlertToUser` 1781, and
    /// `bulkUpdate` is the element 1157 queued when the merge rewrote something the
    /// packet did not ask it to — a landmark's lost `HG ` prefix or `@ url` tail,
    /// and the wearable nibble at 1135-1139 that 1035's merge leaves unreachable.
    ///
    /// The three `ChangePlacement` service calls a refused first add buys —
    /// `getFolder` for the parent (680), `removeInventoryItems` (681) and the
    /// two-array `bulkUpdateArrays` (682) — are in no arm, which is the point: a
    /// case that records them fails here naming the call rather than comparing
    /// against a timeline that never heard of them, and that case is
    /// `link-the-first-add-is-refused`, listed in `every_recorded_link_replays`
    /// until Q941 ports the placement notifications.
    fn recorded_edit_calls(case: &serde_json::Value) -> Vec<String> {
        let what = name(case);
        // A link case carries its one block at the top of `input` and not in an
        // `items` array, `LinkInventoryItem`'s `InventoryBlock` being a `Single`
        // (`crates/ferroan-protocol/message_template.msg` 9133), and it makes no
        // read-back, so there is no id to name here. Anything else that is not an
        // array fails rather than reading as no blocks.
        let blocks = match &case["input"]["items"] {
            serde_json::Value::Array(items) => items.clone(),
            serde_json::Value::Null => Vec::new(),
            other => panic!("{what}: a case's blocks are an array, and these are {other:?}"),
        };
        let mut reads = blocks.iter().map(|block| {
            block
                .get("itemId")
                .or_else(|| block.get("oldItemId"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{what}: a block names no item to read"))
        });
        let mut served = Vec::new();
        for call in fixture_array(&case["expected"], "calls", &what) {
            let call = call
                .as_str()
                .unwrap_or_else(|| panic!("{what}: a recorded call is text"));
            if call.starts_with("updateItem:") {
                served.push("METHOD=UPDATEITEM".to_owned());
                continue;
            }
            match call {
                "getItem" => served.push(format!(
                    "METHOD=GETITEM:{}",
                    reads.next().unwrap_or_else(|| panic!(
                        "{what}: a read-back with no block left to say which item it read"
                    ))
                )),
                "addItem" => served.push("METHOD=ADDITEM".to_owned()),
                // 638-650's second fallback, which `link-into-a-nil-folder` walks:
                // its destination is zero and its asset type 24 is not a folder
                // type, so 628's `Enum.IsDefined` gate keeps the type lookup out
                // and the root is the only folder the pin's fake answers.
                "rootFolder" => served.push("METHOD=GETROOTFOLDER".to_owned()),
                // Q941: 680's read of the fallback folder's own parent, the one
                // service call `ChangePlacement` makes and the one the pin's
                // connector catches (630-647).
                "getFolder" => served.push("METHOD=GETFOLDER".to_owned()),
                // Q941: 681's removal and 682's two-array bulk update are viewer
                // messages and not service calls, so they stand in no `served`
                // entry. `every_recorded_link_replays` compares them against the
                // `OpDelivery::Placement` the worker posts and, with 686's alert,
                // against the case's own `agentAlerts`.
                "removeInventoryItems" | "bulkUpdateArrays" => continue,
                "createUpdate" | "agentAlert" | "bulkUpdate" => continue,
                other => {
                    assert!(
                        other.starts_with("folderForType:"),
                        "{what}: the recording carries a call this map does not know: {other}"
                    );
                    served.push("METHOD=GETFOLDERFORTYPE".to_owned());
                }
            }
        }
        served
    }

    /// The `(principal, item)` pairs the recording's `updateItem:` lines name, in
    /// call order. The pin's fake names both halves, which is what lets a replay
    /// check the principal and the item written and not only their order.
    fn recorded_writes(case: &serde_json::Value) -> Vec<(Uuid, Uuid)> {
        let what = name(case);
        fixture_array(&case["expected"], "calls", &what)
            .iter()
            .filter_map(|call| call.as_str()?.strip_prefix("updateItem:"))
            .map(|line| {
                let (principal, id) = line
                    .split_once(':')
                    .unwrap_or_else(|| panic!("{what}: a written line names no principal and id"));
                (fixture_uuid(principal), fixture_uuid(id))
            })
            .collect()
    }

    /// The asset types the recording's `folderForType:` lines name, in call order,
    /// which is what `Scene.AddInventoryItem` 628-637 asks for.
    fn recorded_type_lookups(case: &serde_json::Value) -> Vec<i64> {
        let what = name(case);
        fixture_array(&case["expected"], "calls", &what)
            .iter()
            .filter_map(|call| call.as_str()?.strip_prefix("folderForType:"))
            .map(|type_code| {
                type_code
                    .parse()
                    .unwrap_or_else(|error| panic!("{what}: a type folder's type: {error}"))
            })
            .collect()
    }

    /// The alerts the recording says the pin raised through the dialog module:
    /// `DialogModule.SendAlertToUser` (`DialogModule.cs` 83-86) is
    /// `SendAgentAlertMessage(message, false)`, and 1781 is its only caller on
    /// these three packets.
    ///
    /// A replay compares the **count** per case and, across the whole array, the
    /// **wording**; the second lives after `every_recorded_copy_replays`'s loop, and
    /// the reason it needs its own assertion is Q912. The worker's alert is
    /// `OpDelivery::FailedToCreate`, which carries no text because the frame builds
    /// the packet from `ferroan_scene::inventory_ops::CREATE_FAILED_ALERT` and the
    /// worker has no other text to send — so
    /// `crates/ferroan-scene/src/frame.rs`'s
    /// `a_failed_create_holds_its_place_until_the_frame_has_sent_the_alert`, which
    /// compares the packet against that same constant, would be the code witnessing
    /// itself and the recording's literal would be tied to nothing.
    fn recorded_alerts(case: &serde_json::Value) -> Vec<String> {
        let what = name(case);
        fixture_array(&case["expected"], "agentAlerts", &what)
            .into_iter()
            .map(|alert| {
                alert
                    .as_str()
                    .unwrap_or_else(|| panic!("{what}: a recorded alert is text"))
                    .to_owned()
            })
            .collect()
    }

    /// The seed `CreationDate` a recorded row was served with, which is
    /// `FixedDate` (`tools/give-oracle/Program.cs` 66) and what
    /// `DescribeStored`'s `creationDateFromSource` tests against at 2328.
    const EDIT_SEED_DATE: i64 = 1_700_000_000;

    /// The library's own root folder, `ROOT_TEXT`
    /// (`crates/ferroan-services/src/library.rs` 73), which is the one folder a
    /// Nini tree may hang a row off without also declaring it.
    const EDIT_LIBRARY_ROOT: &str = "00000112-000f-0000-0000-000100bba000";

    /// The folder `Scene.AddInventoryItem`'s type lookup answers, which is the
    /// pin's fake's `ObjectFolder` (`tools/give-oracle/Program.cs` 58, served by
    /// `EditFolderForType` at 2216-2220) and what `copy-into-a-nil-folder`'s new
    /// item lands in.
    const EDIT_OBJECT_FOLDER: &str = "00000000-0000-4000-8000-000000000010";

    /// The folder `Scene.AddInventoryItem`'s second fallback (638-650) answers,
    /// which is the pin's fake's `RootFolder` (`tools/give-oracle/Program.cs` 59,
    /// served by `EditRootFolder` at 2222-2226). `link-into-a-nil-folder` records
    /// it and `every_recorded_link_replays` walks it;
    /// `a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root` reaches the
    /// same leg by zeroing a recorded copy packet's folder.
    const EDIT_ROOT_FOLDER: &str = "00000000-0000-4000-8000-000000000012";

    /// Q941's three, the names and the one id 683-685 compose the recorded alert
    /// from. [`EDIT_ROOT_FOLDER_NAME`] is `EditRootFolder`'s second argument
    /// (`tools/give-oracle/Program.cs` 2385), the `f.Name` 683 reads; the other
    /// two are `EditGetFolder`'s answer (2404-2408), the folder 680 reads and 685
    /// appends after `" under "`. Both are the rig's own fake values and not
    /// values the recording holds — the recording holds only the sentence the two
    /// names compose, which is what the replay compares.
    const EDIT_ROOT_FOLDER_NAME: &str = "root";
    const EDIT_PARENT_FOLDER: &str = "00000000-0000-4000-8000-0000000000CA";
    const EDIT_PARENT_FOLDER_NAME: &str = "the root's parent";

    /// Q941 FIX 4: the session the rig's `WriterHarness` names for the three
    /// cases that walk 661's fallback — the link's, the copy's and the create's
    /// `RefuseFirstAdd` case — and which 13574's `SessionID` carries into the
    /// removal element beside the agent id. The rig's viewer has no circuit to
    /// take one from, so the harness is told it (`WriterSession` in
    /// `tools/give-oracle/Program.cs`), the recording carries the value
    /// literally, and the replays that compare the bytes seat their viewer over
    /// the same constant so the two sides are comparable field for field. A seat
    /// built with `new_feed()` instead writes `<key>SessionID</key><uuid />` and
    /// reddens the removal comparison alone.
    const EDIT_WRITER_SESSION: &str = "00000000-0000-4000-8000-000000000091";

    /// The three states a recorded row's creation date can be in. The recording
    /// does not carry the number: `DescribeStored` (2327-2328) records the two
    /// facts that survive a second run — whether the date is this run's, which
    /// 1121 stamps over a zero, and whether it is still the seed's, which means no
    /// block wrote over it — and the third is the block's own `EditFixedDate`
    /// (848), which 1117 assigned over the seed.
    enum RecordedDate {
        /// `Math.Abs(item.CreationDate - Now) <= 5`.
        Now,
        /// `item.CreationDate == FixedDate`.
        Seed,
        /// The block's own date, which `input.items` carries by item id.
        Block(i64),
        /// The row's own `creationDate`, which Q948's `creates` array carries for a
        /// case that named one: 1769 stores the argument the module was given
        /// unchanged, so the value is the packet's and not the run's.
        Fixed(i64),
    }

    /// Which of the three a recorded row's date is, reading the block that wrote
    /// it out of `blocks` when the two recorded facts do not say. The enum carries
    /// a fourth arm, [`RecordedDate::Fixed`], which this helper never returns: it
    /// belongs to the create replay alone, which reads the row's own date rather
    /// than a block's because 1769 stores the module's argument unchanged and no
    /// block writes over it.
    fn recorded_date(
        row: &serde_json::Value,
        blocks: &[serde_json::Value],
        what: &str,
    ) -> RecordedDate {
        if fixture_flag(row, "creationDateIsNow", what) {
            return RecordedDate::Now;
        }
        if row
            .get("creationDateFromSource")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            return RecordedDate::Seed;
        }
        // `DescribeNew` carries no `creationDateFromSource` at all, and every row
        // it describes is stamped at 1629, 1642 or 1841, so a row that reaches
        // here without one is a recording this helper does not know how to read.
        let id = row.get("id").and_then(serde_json::Value::as_str);
        let block = blocks
            .iter()
            .find(|block| id.is_some_and(|id| block["itemId"].as_str() == Some(id)))
            .unwrap_or_else(|| {
                panic!("{what}: the row's date is neither this run's nor the seed's and no block of its is recorded")
            });
        RecordedDate::Block(fixture_number(block, "creationDate", what))
    }

    /// One creation date against the state its row recorded.
    fn assert_date(value: i64, want: RecordedDate, what: &str) {
        match want {
            RecordedDate::Now => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("the clock is after the epoch")
                    .as_secs() as i64;
                assert!(
                    (now - value).abs() <= 5,
                    "{what}: the creation date {value} is not this run's, which stamps it over a zero"
                );
            }
            RecordedDate::Seed => assert_eq!(
                value, EDIT_SEED_DATE,
                "{what}: the creation date is still the seed's, so no block wrote over it"
            ),
            RecordedDate::Block(date) => assert_eq!(
                value, date,
                "{what}: the creation date is the block's own, which 1117 assigned over it"
            ),
            RecordedDate::Fixed(date) => assert_eq!(
                value, date,
                "{what}: the creation date is the one 10426 raised and 1769 stored unchanged"
            ),
        }
    }

    /// One `UPDATEITEM` or `ADDITEM` request body, field by field, against a
    /// recorded row. The two verbs post the same twenty-two fields beside
    /// `METHOD` (`crates/ferroan-region/src/inventory.rs` 336-370 and 388-422),
    /// so one helper serves the update's write and the copy's and link's add; the
    /// row is `DescribeStored` for the first and `DescribeNew` for the second, and
    /// the two differ in exactly the three keys this reads conditionally — `id`
    /// against `idGenerated`, and `creationDateFromSource` against `creationDate`,
    /// the latter pair because a freshly built item never carries the first.
    fn assert_stored(
        body: &str,
        row: &serde_json::Value,
        blocks: &[serde_json::Value],
        what: &str,
    ) {
        let fields = form_fields(body);
        let one = |key: &str| -> String {
            let found = values(&fields, key);
            assert_eq!(
                found.len(),
                1,
                "{what}: the body carries {} {key} values",
                found.len()
            );
            found[0].to_owned()
        };
        let number = |key: &str| fixture_number(row, key, what).to_string();
        let text = |key: &str| fixture_text(row, key, what);
        assert_eq!(one("AssetID"), text("assetId"), "{what}: the asset");
        assert_eq!(
            one("AssetType"),
            number("assetType"),
            "{what}: the asset type"
        );
        assert_eq!(one("Name"), text("name"), "{what}: the name");
        assert_eq!(one("Owner"), text("owner"), "{what}: the owner");
        assert_eq!(
            one("InvType"),
            number("invType"),
            "{what}: the inventory type"
        );
        assert_eq!(one("Folder"), text("folder"), "{what}: the folder");
        assert_eq!(one("CreatorId"), text("creatorId"), "{what}: the creator");
        assert_eq!(
            one("CreatorData"),
            text("creatorData"),
            "{what}: the creator data"
        );
        assert_eq!(
            one("Description"),
            text("description"),
            "{what}: the description"
        );
        assert_eq!(
            one("NextPermissions"),
            number("nextPermissions"),
            "{what}: the next-owner mask"
        );
        assert_eq!(
            one("CurrentPermissions"),
            number("currentPermissions"),
            "{what}: the current mask"
        );
        assert_eq!(
            one("BasePermissions"),
            number("basePermissions"),
            "{what}: the base mask"
        );
        assert_eq!(
            one("EveryOnePermissions"),
            number("everyOnePermissions"),
            "{what}: the everyone mask"
        );
        assert_eq!(
            one("GroupPermissions"),
            number("groupPermissions"),
            "{what}: the group mask"
        );
        assert_eq!(one("GroupID"), text("groupId"), "{what}: the group");
        assert_eq!(
            one("GroupOwned"),
            if fixture_flag(row, "groupOwned", what) {
                "True"
            } else {
                "False"
            },
            "{what}: the group-owned flag"
        );
        assert_eq!(
            one("SalePrice"),
            number("salePrice"),
            "{what}: the sale price"
        );
        assert_eq!(one("SaleType"), number("saleType"), "{what}: the sale type");
        assert_eq!(one("Flags"), number("flags"), "{what}: the flags");
        assert_eq!(
            one("ExperienceID"),
            text("experienceId"),
            "{what}: the experience"
        );
        if let Some(id) = row.get("id").and_then(serde_json::Value::as_str) {
            assert_eq!(one("ID"), id, "{what}: the row's own id");
        } else {
            assert!(
                fixture_flag(row, "idGenerated", what),
                "{what}: the row carries neither an id nor the fact that its is generated"
            );
            let id = Uuid::parse_str(&one("ID"))
                .unwrap_or_else(|error| panic!("{what}: the body's ID: {error}"));
            assert_eq!(
                id.get_version_num(),
                4,
                "{what}: 1756's UUID.Random() is a version 4"
            );
        }
        let date = one("CreationDate")
            .parse()
            .unwrap_or_else(|error| panic!("{what}: the body's CreationDate: {error}"));
        assert_date(date, recorded_date(row, blocks, what), what);
    }

    /// One `OpDelivery::Bulk` row against the item the recording says the viewer
    /// was told about. `SendBulkUpdateInventory` (`LLClientView.cs` 2843-2853)
    /// hands the event queue the `InventoryItemBase` and nothing else, so the row
    /// is the item as the write left it and carries every field [`GiveCopy`]
    /// holds. The experience is the one field the row has and the element does
    /// not: [`GiveCopy`] carries `Scene.Inventory.cs` 1267's
    /// `ExperienceID = item.ExperienceID`, and the pin's own bulk-update element
    /// names no experience either (`EventQueueGetHandlers.cs` 466-516's
    /// twenty-one fields), which `docs/found/Q912.md` records.
    fn assert_bulk(
        copy: &GiveCopy,
        row: &serde_json::Value,
        blocks: &[serde_json::Value],
        what: &str,
    ) {
        let text = |key: &str| fixture_text(row, key, what);
        let uuid = |key: &str| fixture_uuid(&text(key));
        assert_eq!(copy.id, uuid("id"), "{what}: the row's id");
        assert_eq!(copy.owner, uuid("owner"), "{what}: the owner");
        assert_eq!(copy.asset_id, uuid("assetId"), "{what}: the asset");
        assert_eq!(copy.folder, uuid("folder"), "{what}: the folder");
        assert_eq!(copy.group_id, uuid("groupId"), "{what}: the group");
        assert_eq!(copy.name, text("name"), "{what}: the name");
        assert_eq!(
            copy.description,
            text("description"),
            "{what}: the description"
        );
        assert_eq!(copy.creator_id, text("creatorId"), "{what}: the creator");
        assert_eq!(
            copy.creator_data,
            text("creatorData"),
            "{what}: the creator data"
        );
        assert_eq!(
            copy.asset_type,
            fixture_number(row, "assetType", what) as i32,
            "{what}: the asset type"
        );
        assert_eq!(
            copy.inv_type,
            fixture_number(row, "invType", what) as i32,
            "{what}: the inventory type"
        );
        assert_eq!(
            copy.flags,
            fixture_number(row, "flags", what) as u32,
            "{what}: the flags"
        );
        assert_eq!(
            copy.base_permissions,
            fixture_number(row, "basePermissions", what) as u32,
            "{what}: the base mask"
        );
        assert_eq!(
            copy.current_permissions,
            fixture_number(row, "currentPermissions", what) as u32,
            "{what}: the current mask"
        );
        assert_eq!(
            copy.next_permissions,
            fixture_number(row, "nextPermissions", what) as u32,
            "{what}: the next-owner mask"
        );
        assert_eq!(
            copy.everyone_permissions,
            fixture_number(row, "everyOnePermissions", what) as u32,
            "{what}: the everyone mask"
        );
        assert_eq!(
            copy.group_permissions,
            fixture_number(row, "groupPermissions", what) as u32,
            "{what}: the group mask"
        );
        assert_eq!(
            copy.group_owned,
            fixture_flag(row, "groupOwned", what),
            "{what}: the group-owned flag"
        );
        assert_eq!(
            copy.sale_price,
            fixture_number(row, "salePrice", what) as i32,
            "{what}: the sale price"
        );
        assert_eq!(
            copy.sale_type,
            fixture_number(row, "saleType", what) as u8,
            "{what}: the sale type"
        );
        assert_eq!(
            copy.experience_id,
            uuid("experienceId"),
            "{what}: the experience link, which the row carries and the element \
             does not"
        );
        assert_date(
            copy.creation_date as i64,
            recorded_date(row, blocks, what),
            what,
        );
    }

    /// One `OpDelivery::CreateUpdate` against the item the recording says the
    /// viewer was told about. `SendInventoryItemCreateUpdate` (`LLClientView.cs`
    /// 2867-2918) writes twenty of the row's twenty-three fields into an
    /// `UpdateCreateInventoryItem` (267): `CreatorData` and `ExperienceID` are not
    /// among them, and the row's id is a fact here for the reason `DescribeNew`
    /// gives — 1756 draws it with `UUID.Random()`.
    ///
    /// The delivery's callback id is not one of [`CreateUpdateItem`]'s fields — the
    /// frame puts it in the packet and not in the item — so each caller compares it
    /// against the block's own before calling.
    fn assert_create_update(item: &CreateUpdateItem, row: &serde_json::Value, what: &str) {
        let text = |key: &str| fixture_text(row, key, what);
        let number = |key: &str| fixture_number(row, key, what);
        let uuid = |key: &str| fixture_uuid(&text(key));
        assert!(
            fixture_flag(row, "idGenerated", what),
            "{what}: the row's id is a generated one"
        );
        assert_eq!(
            item.item_id.get_version_num(),
            4,
            "{what}: 1756's UUID.Random() is a version 4"
        );
        // Q948's rows carry a null `assetId` where the item's asset is one the run
        // drew — a landmark's, whose id `CreateAsset` (`Scene.Inventory.cs` 1652)
        // took from `UUID.Random()` and whose `assetIdDrawn` says so — and Q912's
        // carry a value in every one. The two are told apart by the null and not by
        // the version nibble, because two of the pin's own default asset ids are
        // themselves version 4 (`Constants.cs` 73 and 78).
        match &row["assetId"] {
            serde_json::Value::Null => assert!(
                fixture_flag(row, "assetIdDrawn", what),
                "{what}: a null asset id is one the run drew, and the row says so"
            ),
            _ => assert_eq!(item.asset_id, uuid("assetId"), "{what}: the asset"),
        }
        assert_eq!(item.folder, uuid("folder"), "{what}: the folder");
        assert_eq!(item.owner_id, uuid("owner"), "{what}: the owner");
        assert_eq!(item.group_id, uuid("groupId"), "{what}: the group");
        assert_eq!(
            item.creator_id,
            ferroan_scene::omv_uuid(&text("creatorId")),
            "{what}: the creator"
        );
        assert_eq!(item.name, text("name"), "{what}: the name");
        assert_eq!(
            item.description,
            text("description"),
            "{what}: the description"
        );
        assert_eq!(
            item.asset_type,
            number("assetType") as i8,
            "{what}: the asset type"
        );
        assert_eq!(
            item.inv_type,
            number("invType") as i8,
            "{what}: the inventory type"
        );
        assert_eq!(
            item.base_mask,
            number("basePermissions") as u32,
            "{what}: the base mask"
        );
        assert_eq!(
            item.owner_mask,
            number("currentPermissions") as u32,
            "{what}: the current mask"
        );
        assert_eq!(
            item.next_owner_mask,
            number("nextPermissions") as u32,
            "{what}: the next-owner mask"
        );
        assert_eq!(
            item.everyone_mask,
            number("everyOnePermissions") as u32,
            "{what}: the everyone mask"
        );
        assert_eq!(
            item.group_mask,
            number("groupPermissions") as u32,
            "{what}: the group mask"
        );
        assert_eq!(
            item.group_owned,
            fixture_flag(row, "groupOwned", what),
            "{what}: the group-owned flag"
        );
        assert_eq!(
            item.sale_price,
            number("salePrice") as i32,
            "{what}: the sale price"
        );
        assert_eq!(
            item.sale_type,
            number("saleType") as u8,
            "{what}: the sale type"
        );
        assert_eq!(item.flags, number("flags") as u32, "{what}: the flags");
        // 1629, 1642 and 1841 all stamp the run's own time, and `DescribeNew`
        // carries no `creationDateFromSource` to say otherwise. Q948's rows carry
        // the date the case named instead, or say that the decoder's own
        // `Util.UnixTimeSinceEpoch()` (10426) reached 1769, and a Q912 row carries
        // neither key and so takes the branch it always took.
        match row["creationDate"].as_i64() {
            Some(date) => assert_date(item.creation_date as i64, RecordedDate::Fixed(date), what),
            None => assert_date(item.creation_date as i64, RecordedDate::Now, what),
        }
    }

    /// The four tokens `Placehold` leaves in a recorded placement body, each the
    /// token for one varying field: the item's random id 1756 drew, the
    /// transaction 13632 drew per element, the CRC 13685 computed over them and
    /// the date the core stamped. Everything else in the element is a case's own
    /// value or a rig constant and is compared literally — the session 13574
    /// writes among them, which is why [`EDIT_WRITER_SESSION`] is a constant on
    /// both sides and a nil seat is a byte mismatch and not a tokenised one.
    const TOKEN_ID: &str = "«id»";
    const TOKEN_TRANSACTION: &str = "«transaction»";
    const TOKEN_CRC: &str = "«crc»";
    const TOKEN_DATE: &str = "«date»";

    /// Replace the value one named element carries, and assert Ferroan built
    /// that value. A number that also appears elsewhere in the element cannot
    /// be canonicalised by mistake this way.
    ///
    /// A mirror of `ferroan-scene`'s `tokenise`, rebuilt here because that one
    /// is test-private to another crate; it reads the same recording format and
    /// the comment there gives the reason for the shape.
    fn tokenise(element: &mut String, key: &str, value: &str, token: &str) {
        let needle = format!("<key>{key}</key>");
        let at = element
            .find(&needle)
            .unwrap_or_else(|| panic!("the element has no {key}"));
        let start = at + needle.len();
        // Past the opening tag, so the value is what sits between it and the
        // closing bracket.
        let open = start
            + element[start..]
                .find('>')
                .unwrap_or_else(|| panic!("the {key} element has no opening tag"))
            + 1;
        let end = open
            + element[open..]
                .find('<')
                .unwrap_or_else(|| panic!("the {key} element is not closed"));
        assert_eq!(
            &element[open..end],
            value,
            "{key}: the element carries a different value than Ferroan built"
        );
        element.replace_range(open..end, token);
    }

    /// Q941 FIX 4: the two bodies the pin's own writers enqueued, against the
    /// two Ferroan's writers build from the same notice, in the pin's order.
    ///
    /// The recording holds 681's removal and 682's bulk update as
    /// `Placehold` left them — the four varying fields tokenised, everything
    /// else literal, including the `SessionID` 13574 writes off the seat and
    /// the two string forms 13683's writer produces (`<string />` for an empty
    /// description at 13683 and the closed tag at 13688-13689 for any other).
    /// This rebuilds both elements off the notice with the same two arguments
    /// `Scene::write_placement` passes — the item owner, and the seat's own
    /// session for 681 — checks each varying field Ferroan built before
    /// tokenising it, and then compares the whole bodies. An empty description
    /// spelled the other way, a swapped order, a nil seat or a field the pin's
    /// writer does not carry reddens here and nowhere else.
    fn assert_placement_bodies(
        notice: &ferroan_scene::placement::PlacementNotice,
        item_id: Uuid,
        recorded: &[String],
        what: &str,
    ) {
        use base64::Engine as _;
        assert_eq!(
            notice.item.item_id, item_id,
            "{what}: the notice carries the item the add answered, which is the one \
             both bodies name"
        );
        assert_eq!(
            recorded.len(),
            2,
            "{what}: 681's removal and 682's bulk update, in that order, and nothing \
             else — `ChangePlacement` sends the three in that order and no other \
             writer ran"
        );
        assert_eq!(
            notice.seat.session(),
            fixture_uuid(EDIT_WRITER_SESSION),
            "{what}: the seat the trio writes on is the one the rig named, and \
             13574's `SessionID` is the seat's and not a replacement's"
        );
        // The transaction is 13632's per-element draw, tokenised like the other
        // three, so it is drawn here rather than read: what it witnesses is
        // that the element carries a transaction and not which one.
        let transaction = Uuid::new_v4();
        let mut removal = notice.remove_element(notice.item.owner_id, notice.seat.session());
        let mut bulk = notice.bulk_element(notice.item.owner_id, transaction);
        tokenise(&mut removal, "ItemID", &item_id.to_string(), TOKEN_ID);
        tokenise(&mut bulk, "ItemID", &item_id.to_string(), TOKEN_ID);
        tokenise(
            &mut bulk,
            "TransactionID",
            &transaction.to_string(),
            TOKEN_TRANSACTION,
        );
        tokenise(
            &mut bulk,
            "CreationDate",
            &notice.item.creation_date.to_string(),
            TOKEN_DATE,
        );
        // 13685-13692's CRC over `PermissionMask.All` at all four permission
        // arguments — [`PLACEMENT_CRC_MASK`](ferroan_scene::placement::PLACEMENT_CRC_MASK),
        // not the two masks `create_update`'s own call sites fix — recomputed
        // through the same function the element was built with.
        let crc = ferroan_scene::create_update::inventory_crc(
            notice.item.inv_type,
            notice.item.asset_type,
            notice.item.asset_id,
            notice.item.group_id,
            notice.item.owner_id,
            notice.item.creator_id,
            notice.item.item_id,
            notice.item.folder,
            ferroan_scene::placement::PLACEMENT_CRC_MASK,
        );
        tokenise(
            &mut bulk,
            "CRC",
            &base64::engine::general_purpose::STANDARD.encode(crc.to_be_bytes()),
            TOKEN_CRC,
        );
        assert_eq!(
            (removal.as_str(), bulk.as_str()),
            (recorded[0].as_str(), recorded[1].as_str()),
            "{what}: the two bodies field for field, in the pin's own order"
        );
    }

    /// Q941 FIX 5: the ordered delivery sequence against the recording's own
    /// call list, which interleaves the viewer messages with the service calls
    /// in the pin's order. The timeline a replay compares separately holds the
    /// service calls alone — 681 and 682 stand in no `served` entry — and the
    /// counts and wording compare each delivery kind separately, so a worker
    /// posting 1777's reply ahead of 661's trio passed all of them: the
    /// inversion the review drove. One `OpDelivery::Placement` is the
    /// recording's `removeInventoryItems`, `bulkUpdateArrays` and `agentAlert`
    /// in that order — 681, 682 and 686 ride the one notice, as they do at the
    /// pin — `OpDelivery::FailedToCreate` is 1781's alert and
    /// `OpDelivery::CreateUpdate` is 1777's reply.
    fn assert_delivery_order(delivered: &[OpDelivery], case: &serde_json::Value, what: &str) {
        let delivered_names: Vec<&str> = delivered
            .iter()
            .flat_map(|delivery| match delivery {
                OpDelivery::Placement(_) => {
                    vec!["removeInventoryItems", "bulkUpdateArrays", "agentAlert"]
                }
                OpDelivery::FailedToCreate => vec!["agentAlert"],
                OpDelivery::CreateUpdate { .. } => vec!["createUpdate"],
                // A give-road delivery shape; neither worker posts one, and the
                // counts a replay keeps assert it.
                OpDelivery::Bulk(_) => {
                    unreachable!("{what}: this road's deliveries are the three kinds above")
                }
            })
            .collect();
        let recorded_calls = fixture_array(&case["expected"], "calls", what);
        let recorded_names: Vec<&str> = recorded_calls
            .iter()
            .filter_map(|call| call.as_str())
            .filter(|call| {
                matches!(
                    *call,
                    "removeInventoryItems" | "bulkUpdateArrays" | "agentAlert" | "createUpdate"
                )
            })
            .collect();
        assert_eq!(
            delivered_names, recorded_names,
            "{what}: the deliveries in the pin's own order, so a reply posted ahead of \
             661's trio reddens here even where every count still holds"
        );
    }

    /// The alerts the worker sent against the recording's own `agentAlerts`, in
    /// order and with no other: a [`PlacementNotice`](ferroan_scene::placement::PlacementNotice)
    /// carries 686's text and a `FailedToCreate` delivery is 1781's constant.
    /// The two folder **names** in the first are the rig's own fakes and the
    /// sentence they compose is the recording's, so neither side is read off the
    /// other.
    fn assert_sent_alerts(delivered: &[OpDelivery], case: &serde_json::Value, what: &str) {
        let sent: Vec<String> = delivered
            .iter()
            .filter_map(|delivery| match delivery {
                OpDelivery::Placement(notice) => Some(notice.alert()),
                OpDelivery::FailedToCreate => {
                    Some(ferroan_scene::inventory_ops::CREATE_FAILED_ALERT.to_owned())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            sent,
            recorded_alerts(case),
            "{what}: every alert the pin sent, in its own order, and no other"
        );
    }

    /// A frame with no map and no viewers. Q912's link worker posts to one —
    /// 1815's presence read — so the link replays carry one, and the cases that
    /// seat a viewer seat it into this. Q941's copy replays carry one too: the
    /// moved arm's `placement_notice` reads 676–679's seat off the frame before
    /// 680's read, and the seat read is posted and awaited like the presence read
    /// is, so no case that walks a successful fallback needs a barrier for it.
    fn edit_frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().expect("a frame starts without a map"))
    }

    /// Seat one viewer the way the login flow leaves it, so 1815's
    /// `TryGetScenePresence` answers and — since Q941 — so a fallback's
    /// `placement_seat` read answers a feed rather than 677's closed gate. The
    /// feed it hands back is the one a job admitted over this viewer would carry
    /// as its circuit. Q912's replays hand the same feed back and read nothing
    /// from it, and the reason was that the worker's answers ride `OpAnswer` and
    /// the frame seats them, so a replay that collects `OpDelivery` values never
    /// reaches a feed; Q941's copy and link replays are of that number, the seat a
    /// placement notice carries being the frame's own `Arc` clone, read back
    /// through `PlacementSeat` and not through this return. Q948's FIX 3 create
    /// replay is the one that does read it: it drives [`create_job`] rather than
    /// the tail that call reaches, so the circuit is stamped into the job here and
    /// not by the admission the seat stands in for. This is `light_share_push`'s
    /// seat, and for the reason its own doc gives the seat is `Arrive` and not
    /// `Pose`.
    ///
    /// The feed carries **no** session: [`seated_session`] is the one that seats
    /// a viewer over a circuit's, which is what a replay comparing the
    /// placement bytes needs 13574's `SessionID` for.
    async fn seated(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        seat(
            frame,
            agent,
            ferroan_scene::GodController::default(),
            Uuid::nil(),
        )
        .await
    }

    /// [`seated`] over a feed carrying `session` — the way the region's attach
    /// site leaves a real circuit's feed (`circuit_dispatch.rs` builds it with
    /// [`TerrainFrame::new_feed_for`], Q941 FIX 3). The two replays that compare
    /// the pin's recorded placement bytes seat with [`EDIT_WRITER_SESSION`],
    /// the constant the rig's `WriterHarness` names and 13574 writes into the
    /// removal element; every other seat stays on the nil feed, whose session
    /// no element this test compares ever carries.
    async fn seated_session(frame: &TerrainFrame, agent: Uuid, session: Uuid) -> Arc<ViewerFeed> {
        seat(
            frame,
            agent,
            ferroan_scene::GodController::default(),
            session,
        )
        .await
    }

    /// [`seated`] with the viewer's [`GodController`] the caller's own and the
    /// feed carrying the caller's own `session`, so a case that needs a viewer
    /// carrying something the default controller does not — Q912 FIX 7's account
    /// level — or a feed over a named circuit — Q941's recorded bytes — seats one
    /// without a second copy of the seat.
    async fn seat(
        frame: &TerrainFrame,
        agent: Uuid,
        god: ferroan_scene::GodController,
        session: Uuid,
    ) -> Arc<ViewerFeed> {
        let feed = frame.new_feed_for(session);
        let link = ViewerLink {
            rights: DeleteRights::default(),
            god,
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Seam".to_string(),
                last_name: "Test".to_string(),
                title: String::new(),
                visual_params: Vec::new(),
                texture: Vec::new(),
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(std::sync::atomic::AtomicU32::new(1 << 7)),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        let pose = Presence {
            position: [128.0, 128.0, 25.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0; 3],
            control_flags: 0,
            draw_distance: 255.0,
        };
        frame
            .arrive(agent, pose, [1.0, 0.0, 0.0])
            .unwrap()
            .wait()
            .await
            .unwrap();
        feed
    }

    /// Wait for everything a worker posted to the frame to have been applied.
    /// A presence read answers only once everything posted before it has run, so
    /// this is a barrier over the frame's one request channel.
    ///
    /// Q912 left it with one caller, `link_run`, and the reason the other three
    /// lost it is that the service halves no longer post anything fire-and-forget:
    /// the create-failure alert is a delivery of the job's own now
    /// (`OpDelivery::FailedToCreate`) and rides the same `send` the create-update
    /// rides, and what the two do reach the frame for — 1815's presence read and,
    /// since Q941, the moved arm's 676–679 seat read — each awaits its own answer
    /// inside the call, so no post is still in flight when one returns.
    async fn settled(frame: &TerrainFrame, agent: Uuid) {
        frame
            .presence(agent)
            .expect("a running frame answers a read")
            .wait()
            .await
            .expect("the frame answers the read");
    }

    /// [`EditGates`] for one recorded copy case: bypass on, no staff gate, and —
    /// when the case names one — the library its row came from.
    ///
    /// `Library::open` is the only way in, so the tree is written the way a
    /// shipped `DefaultLibrary` archive holds it and read back through the reader
    /// the region's own CAPS use (`fetch_caps.rs` 370). The row's folder is
    /// declared as a folder section because `read_items` refuses a row whose
    /// folder the tree does not declare (`library.rs` 349), and the parent is the
    /// library's own root, which `open` pre-declares.
    ///
    /// The returned directory keeps the tree alive for as long as the gates hold
    /// it, which is the length of one case.
    fn recorded_gates(
        case: &serde_json::Value,
        what: &str,
    ) -> (ferroan_testkit::TempDir, EditGates) {
        let row = &case["input"]["library"];
        let gates = |library: Library| EditGates {
            bypass: true,
            script_creators_admins_only: false,
            staff: None,
            library,
        };
        if row.is_null() {
            assert!(
                case["input"]["libraryOwner"].is_null(),
                "{what}: a library owner without a library row, which the rig refuses too"
            );
            return (
                ferroan_testkit::TempDir::new("ferroan-give-library"),
                gates(Library::absent()),
            );
        }
        let text = |key: &str| {
            let value = fixture_text(row, key, what);
            // The tree is XML and the reader does not unescape an attribute, so a
            // recorded name carrying one would be written wrong rather than read
            // wrong. None does, and this says so where it would matter.
            for character in ['&', '<', '>', '"'] {
                assert!(
                    !value.contains(character),
                    "{what}: the recorded {key} carries {character:?}, which the library tree cannot carry"
                );
            }
            value
        };
        let number = |key: &str| fixture_number(row, key, what).to_string();
        let dir = ferroan_testkit::TempDir::new("ferroan-give-library");
        let folder = EDIT_FOLDER_A;
        std::fs::write(
            dir.path().join("Libraries.xml"),
            r#"<Nini><Section Name="root"><Key Name="RootVersion" Value="1"/></Section><Section Name="library"><Key Name="foldersFile" Value="folders.xml"/><Key Name="itemsFile" Value="items.xml"/></Section></Nini>"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("folders.xml"),
            format!(
                r#"<Nini><Section Name="objects"><Key Name="folderID" Value="{folder}"/><Key Name="parentFolderID" Value="{root}"/><Key Name="name" Value="objects"/><Key Name="type" Value="0"/></Section></Nini>"#,
                root = EDIT_LIBRARY_ROOT,
            ),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("items.xml"),
            format!(
                r#"<Nini><Section Name="item"><Key Name="inventoryID" Value="{id}"/><Key Name="assetID" Value="{asset}"/><Key Name="folderID" Value="{folder}"/><Key Name="name" Value="{name}"/><Key Name="description" Value="{description}"/><Key Name="assetType" Value="{asset_type}"/><Key Name="inventoryType" Value="{inv_type}"/><Key Name="currentPermissions" Value="{current}"/><Key Name="nextPermissions" Value="{next}"/><Key Name="everyonePermissions" Value="{everyone}"/><Key Name="basePermissions" Value="{base}"/><Key Name="flags" Value="{flags}"/></Section></Nini>"#,
                id = text("itemId"),
                asset = text("assetId"),
                name = text("name"),
                description = text("description"),
                asset_type = number("assetType"),
                inv_type = number("invType"),
                current = number("currentPermissions"),
                next = number("nextPermissions"),
                everyone = number("everyOnePermissions"),
                base = number("basePermissions"),
                flags = number("flags"),
            ),
        )
        .unwrap();
        let library = Library::open(&dir.path().join("Libraries.xml"), "OpenSim Library")
            .unwrap_or_else(|error| panic!("{what}: the library tree does not open: {error}"));
        // 1621-1623 reads the library root's owner to choose the arm, and the
        // recording names it. Ferroan's reader stamps every row with the library's
        // own uuid (`library.rs` 72's `OWNER_TEXT` at 405-409), so the two have to
        // be the same uuid before either can be compared with the other.
        assert_eq!(
            library.owner(),
            fixture_uuid(&fixture_text(&case["input"], "libraryOwner", what)),
            "{what}: Ferroan's library uuid and the recording's are one uuid"
        );
        assert_eq!(
            library.owner(),
            fixture_uuid(&text("owner")),
            "{what}: and the row's owner is the library's own"
        );
        assert!(
            library.item(fixture_uuid(&text("itemId"))).is_some(),
            "{what}: the reader did not find the row"
        );
        (dir, gates(library))
    }

    /// [`EditGates`] for one recorded link case, which is the only one of the three
    /// arrays whose cases do not all run under a single state.
    ///
    /// The rig subscribes nothing to the create gate unless the case asks for it,
    /// and the hub answers `true` with no handler subscribed (`Scene.Permissions.cs`
    /// 1185-1197), so every case but one runs under [`gates`]'s bypass.
    /// `link-lsl-creation-restricted-to-administrators` asks: its rig registered
    /// `DefaultPermissionsModule` over `allowed_script_creators = Administrators`
    /// and `allow_grid_gods = true` (`tools/give-oracle/Program.cs` 2255-2286) and
    /// left `serverside_object_permissions` at its default of true, so 158's
    /// `m_bypassPermissions` is false and 2478-2488 decides. The flag the case
    /// carries is the setting, read off the recording and not written here: the
    /// staff gate is [`grid_god_gate`]'s — the shipped `[Permissions]` section with
    /// the grid clause live, which is what `allow_grid_gods = true` builds — and
    /// the level the gate answers on is the seated viewer's default
    /// `GodController`'s, 0, which is the level the pin's own 652 read for the same
    /// linker (`Program.cs` 2267, the account fake answering null).
    fn recorded_link_gates(case: &serde_json::Value) -> EditGates {
        let what = name(case);
        let admins_only = fixture_flag(&case["input"], "scriptCreatorsAreAdminsOnly", &what);
        EditGates {
            bypass: !admins_only,
            script_creators_admins_only: admins_only,
            staff: admins_only.then(grid_god_gate),
            library: Library::absent(),
        }
    }

    /// Q912 (P5.118): every recorded update replayed against the recording's own
    /// facts — what the pinned `Scene.UpdateInventoryItem` (`Scene.Inventory.cs`
    /// 1016-1166) asked the inventory service for, what it stored, what it told
    /// the viewer and what it refused — and the divergences `docs/found/Q912.md`
    /// records asserted rather than passed over.
    ///
    /// Two of the fourteen cases tell the viewer anything, and both are landmarks
    /// whose rules at 1036-1052 made `sendUpdate` true: `update-landmark-hg-prefix`,
    /// which carries no next-owner mask and so is stored by neither branch and is
    /// still sent, because 1156 sits outside 1062's gate, and
    /// `update-landmark-url-tail`, which is stored and sent. The other twelve answer
    /// nothing, and the assertion for each is that the replay answers nothing
    /// either, each behind one of the four doors that keep a viewer unsent. 1062's
    /// `NextPermissions != 0` keeps `update-rename-without-next-mask` unwritten and
    /// unsent together. 1144's transaction branch stores
    /// `update-under-a-transaction-id` and sends nothing, which is the divergence
    /// `docs/found/Q912.md` leads with and the reason that case carries a
    /// next-owner mask at all: without one neither branch stores it and the case
    /// witnesses only 1062, a door `update-rename-without-next-mask` already holds.
    /// A description carrying an `'@'` is the viewer's own way of saying it meant to
    /// drop the tail, so 1046 leaves it alone in `update-landmark-keeps-a-new-at`
    /// and `sendUpdate` stays false. And `update-missing-row`'s item is not in the
    /// service, so 1027-1028's `is not null` is false and no door is reached.
    ///
    /// The packet's decode is `crates/ferroan-client/src/circuit_tests.rs`'s, the
    /// frame's admission and bound are `crates/ferroan-scene/src/frame.rs`'s and
    /// the bulk element's writer is `bulk_update_element` in
    /// `crates/ferroan-scene/src/inventory_transfer.rs`; this test drives the
    /// service half and compares the deliveries it posts.
    #[tokio::test]
    async fn every_recorded_update_replays() {
        let cases = recorded_edit_cases(
            "updates",
            &[
                "update-rename-without-next-mask",
                "update-rename-with-next-mask",
                "update-landmark-hg-prefix",
                "update-landmark-url-tail",
                "update-landmark-keeps-a-new-at",
                "update-missing-row",
                "update-one-block-of-another-agent-s-one-block-of-its-own",
                "update-wearable-folded-nibble",
                "update-under-a-transaction-id",
                "update-export-denied-keeps-export",
                "update-export-denied-clears-export",
                "update-export-allowed-forces-all",
                "update-group-sale-and-a-zero-creation-date",
                "update-a-write-that-throws",
            ],
            &[],
        );

        for case in &cases {
            let what = name(case);
            let blocks = fixture_array(&case["input"], "items", &what);
            let stored = fixture_array(&case["expected"], "stored", &what);
            let writes = recorded_writes(case);

            let mock = MockMove::new();
            *lock(&mock.update_status) = if fixture_flag(&case["input"], "writeThrows", &what) {
                // The connector's `UpdateItem` (448-485) catches nothing where
                // `MoveItems` (487-514) and `GetItem` (536-561) do, so a failure
                // here is the road 1141's throw takes.
                500
            } else {
                200
            };
            for row in fixture_array(&case["input"], "stored", &what) {
                serve_edit_row(&mock, &row);
            }
            let client = mock_service(mock.clone()).await;

            let mut delivered: Vec<OpDelivery> = Vec::new();
            perform_update(&update_job_from(case), &client, &mut |delivery| {
                delivered.push(delivery);
            })
            .await;

            // The principal, twice over: the rig's agent and the circuit's are one
            // agent, which is what makes the recording's lines and Ferroan's reads
            // about the same viewer.
            for (principal, _) in &writes {
                assert_eq!(
                    *principal,
                    editor(),
                    "{what}: the rig's agent and the circuit's are one agent"
                );
            }
            let reads = bodies_for(&mock, "GETITEM");
            assert_eq!(
                reads.len(),
                fixture_array(&case["expected"], "calls", &what)
                    .iter()
                    .filter(|call| call.as_str() == Some("getItem"))
                    .count(),
                "{what}: one read per block the pin read"
            );
            for body in &reads {
                assert_eq!(
                    body_values(body, "PRINCIPAL"),
                    vec![editor().to_string()],
                    "{what}: the circuit's agent and not an id the packet carried"
                );
            }

            assert_eq!(
                mock.timeline(),
                recorded_edit_calls(case),
                "{what}: Ferroan's calls are the pin's, in the order the pin made them"
            );

            // The writes, matched by the item each names and not by its place.
            let bodies = bodies_for(&mock, "UPDATEITEM");
            assert_eq!(
                bodies.len(),
                writes.len(),
                "{what}: one request body per write the pin made"
            );
            for (body, id) in bodies.iter().zip(writes.iter().map(|(_, id)| id)) {
                let wanted = id.to_string();
                assert_eq!(
                    body_values(body, "ID"),
                    vec![wanted.clone()],
                    "{what}: the write names the item the pin wrote"
                );
                let row = stored
                    .iter()
                    .find(|row| row["id"].as_str() == Some(wanted.as_str()))
                    .unwrap_or_else(|| {
                        panic!("{what}: the recording holds no row for the written item {id}")
                    });
                assert_stored(body, row, &blocks, &format!("{what}: item {id}"));
            }
            // A block the write threw on is the one block: 1141's throw leaves the
            // method and the blocks behind it are neither written nor answered.
            if fixture_flag(&case["expected"], "threw", &what) {
                assert!(
                    bodies.len() < blocks.len(),
                    "{what}: the throw left {} of {} blocks unwritten",
                    blocks.len() - bodies.len(),
                    blocks.len()
                );
            }

            // The rows the recording holds but no write named are the caveat
            // `docs/found/Q912.md` records: the rig's `GetItem` answers the fake's
            // *live* object, so a block the scene mutated and never stored — one
            // whose next-owner mask kept it out of 1062's block, or the one behind
            // a write that threw and left the method — shows its mutations here. At
            // the real pin the connector deserialises a copy and the service's
            // store would be untouched, so there is nothing for Ferroan to match.
            let compared: Vec<Uuid> = writes.iter().map(|(_, id)| *id).collect();
            assert_eq!(
                compared.len(),
                stored
                    .iter()
                    .filter(|row| row["id"]
                        .as_str()
                        .is_some_and(|id| compared.contains(&fixture_uuid(id))))
                    .count(),
                "{what}: every written item has a recorded row and no more"
            );

            let bulk: Vec<&GiveCopy> = delivered
                .iter()
                .filter_map(|delivery| match delivery {
                    OpDelivery::Bulk(copy) => Some(copy),
                    _ => None,
                })
                .collect();
            let recorded_bulk = fixture_array(&case["expected"], "bulkUpdates", &what);
            assert_eq!(
                bulk.len(),
                recorded_bulk.len(),
                "{what}: the editor is told as many times as the pin told it"
            );
            for (copy, row) in bulk.iter().zip(&recorded_bulk) {
                assert_bulk(copy, row, &blocks, &what);
            }
            assert!(
                delivered
                    .iter()
                    .all(|delivery| matches!(delivery, OpDelivery::Bulk(_))),
                "{what}: an update answers a bulk element and not a create-update"
            );
        }
    }

    /// Q912 (P5.118): every recorded copy replayed against the recording's own
    /// facts — what the pinned `Scene.CopyInventoryItem` (`Scene.Inventory.cs`
    /// 1592-1645) and `CreateNewInventoryItem`'s private core (1745-1786) asked
    /// the inventory service for, what they built and what they told the viewer —
    /// and the divergences `docs/found/Q912.md` records asserted rather than passed
    /// over.
    ///
    /// Four of the twelve cases answer nothing, and the assertion for each is that
    /// the replay answers nothing either, which is the shape of the pin's two bare
    /// `return`s at 1609-1614 and of the missing `else` on 1634: a source the
    /// service has nothing for, a source with no copy bit, another agent's item
    /// with no transfer bit, and — in `copy-a-library-row-of-another-agent`'s
    /// neighbour — nothing at all. The two library cases are the ones that prove
    /// 1599-1601 reads the library before the agent's own inventory, because their
    /// `calls` carry no `getItem`; and `copy-a-library-row-of-another-agent` is the
    /// one that tells 1621-1623's library-owner clause apart from 1634's transfer
    /// test, because its row carries neither bit and its packet still names the
    /// library's owner.
    ///
    /// `copy-the-first-add-is-refused` is Q941 FIX 6's, and the one case here
    /// whose first add is refused and whose second is answered — the road the
    /// link's `link-the-first-add-is-refused` walks but through the copy entry
    /// point, and the one 661's fallback this item records. 616's `AddItem`
    /// answers false, 628's `Enum.IsDefined` holds for an object type where the
    /// link's undeclared 24 fails it, so 629's `GetFolderForType` resolves the
    /// type folder and not the root, 652's add answers true and 658's
    /// `originalFolder.IsNotZero()` holds — the packet named `EditFolderA` — so
    /// 661 runs `ChangePlacement` and the recording carries 680's `getFolder`,
    /// 681's `removeInventoryItems`, 682's `bulkUpdateArrays`, 686's alert naming
    /// the type folder and then 1777's create-update over the **type folder** and
    /// not the folder the packet named. Its source row's description is spelled
    /// out because 1627 copies it over, which is the closed-tag half of the pair
    /// with the link case's empty one: the two together witness both string
    /// forms 13683's writer produces, and [`assert_placement_bodies`] compares
    /// both bodies field for field.
    ///
    /// `expected.stored` is not compared on any case. It is the source row as the
    /// fake holds it after the call, and `Scene.CopyInventoryItem` never writes the
    /// source, so every recorded one is the row the case served — which the
    /// request bodies above already witness through the read.
    #[tokio::test]
    async fn every_recorded_copy_replays() {
        let cases = recorded_edit_cases(
            "copies",
            &[
                "copy-own-item",
                "copy-own-item-with-an-empty-name",
                "copy-an-item-without-the-copy-bit",
                "copy-another-agent-s-transferable-item",
                "copy-another-agent-s-item-without-transfer",
                "copy-a-source-the-service-has-nothing-for",
                "copy-the-service-refuses-the-add",
                "copy-into-a-nil-folder",
                "copy-two-blocks",
                "copy-a-library-row",
                "copy-a-library-row-of-another-agent",
                "copy-the-first-add-is-refused",
            ],
            &[],
        );

        for case in &cases {
            let what = name(case);
            // Q941's seat read: a fallback's moved arm resolves 676–679's seat
            // off the frame before 680's read, so the one case that walks a
            // fallback that succeeds carries a frame with a viewer seated over
            // the rig's named session. The frame is per case so that seat cannot
            // outlive it — the eleven cases that never reach 661 read no seat,
            // and a viewer left on a shared frame would be a state the next case
            // inherits and none of them asked for. The refusals below stay read
            // off `delivered` and not off a feed either way: the create-failure
            // alert is a delivery of the job's own since Q912 and rides the same
            // `send` the create-update rides.
            let frame = edit_frame();
            let blocks = fixture_array(&case["input"], "items", &what);
            let mock = MockMove::new();
            *lock(&mock.add_answer) = !fixture_flag(&case["input"], "refuseAdd", &what);
            // The type folder the pin's fake answers `GetFolderForType` with, which
            // is what `copy-into-a-nil-folder`'s new item lands in and what the
            // refused add's second attempt lands in.
            *lock(&mock.type_folder) = Some(fixture_uuid(EDIT_OBJECT_FOLDER));
            // Q941: the one case whose first add is refused and whose second is
            // answered walks 661's fallback, so the two knobs stand where
            // `every_recorded_link_replays` puts them for the link's — the
            // counter closed over the add and the parent 680's read answers —
            // and the seat carries the session the rig's writer names, which is
            // what makes the recorded bodies comparable below. The root knob
            // stays unset: 628's gate holds for an object type, so the type
            // folder answers and 638-650 is never read.
            if fixture_flag(&case["input"], "refuseFirstAdd", &what) {
                *lock(&mock.refuse_first_add) = 1;
                *lock(&mock.parent_folder) = Some((
                    fixture_uuid(EDIT_PARENT_FOLDER),
                    EDIT_PARENT_FOLDER_NAME.to_owned(),
                ));
                seated_session(&frame, editor(), fixture_uuid(EDIT_WRITER_SESSION)).await;
            }
            for row in fixture_array(&case["input"], "stored", &what) {
                serve_edit_row(&mock, &row);
            }
            let (_tree, gates) = recorded_gates(case, &what);
            let client = mock_service(mock.clone()).await;

            let mut delivered: Vec<OpDelivery> = Vec::new();
            perform_copy(
                &copy_job_from(case),
                &frame,
                &client,
                &gates,
                &mut |delivery| {
                    delivered.push(delivery);
                },
            )
            .await;

            assert_eq!(
                mock.timeline(),
                recorded_edit_calls(case),
                "{what}: Ferroan's calls are the pin's, in the order the pin made them"
            );

            // Q941 FIX 5: the ordered delivery sequence against the recording's
            // own call list, as in the link replay — [`assert_delivery_order`]'s
            // doc gives the inversion this closes.
            assert_delivery_order(&delivered, case, &what);

            let lookups = recorded_type_lookups(case);
            let lookup_bodies = bodies_for(&mock, "GETFOLDERFORTYPE");
            assert_eq!(
                lookup_bodies.len(),
                lookups.len(),
                "{what}: one type-folder lookup per fallback the pin walked"
            );
            for (body, type_code) in lookup_bodies.iter().zip(&lookups) {
                assert_eq!(
                    body_values(body, "TYPE"),
                    vec![type_code.to_string()],
                    "{what}: 628-637 asked for the item's own asset type"
                );
                assert_eq!(
                    body_values(body, "PRINCIPAL"),
                    vec![editor().to_string()],
                    "{what}: the circuit's agent and not an id the packet carried"
                );
            }

            let adds = bodies_for(&mock, "ADDITEM");
            let creates = fixture_array(&case["expected"], "createUpdates", &what);
            let callbacks: Vec<u32> = fixture_array(&case["expected"], "callbackIds", &what)
                .iter()
                .map(|callback| {
                    callback
                        .as_u64()
                        .unwrap_or_else(|| panic!("{what}: a recorded callback id is a number"))
                        as u32
                })
                .collect();
            let answers: Vec<(u32, &CreateUpdateItem)> = delivered
                .iter()
                .filter_map(|delivery| match delivery {
                    OpDelivery::CreateUpdate { callback_id, item } => Some((*callback_id, item)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                answers.len(),
                creates.len(),
                "{what}: the copier is told about as many new items as the pin told it about"
            );
            assert_eq!(
                callbacks.len(),
                creates.len(),
                "{what}: one callback id per new item, or the zips below drop a pair"
            );
            for (answer, (row, recorded)) in answers.iter().zip(creates.iter().zip(&callbacks)) {
                let &(callback_id, item) = answer;
                assert_eq!(
                    callback_id, *recorded,
                    "{what}: the block's own callback id, which is the viewer's and not the fixed zero Q213's copy reply carries"
                );
                assert_create_update(item, row, &what);
            }
            // The three things a copy can answer with and nothing else: a
            // create-update per new item (1777), the create-failure alert per add
            // the service refused twice (1781) and — since Q941 — one placement
            // notice per add 661 moved, which carries 681, 682 and 686 as one
            // delivery. No bulk element — 1157's is the update's alone.
            let refusals = delivered
                .iter()
                .filter(|delivery| matches!(delivery, OpDelivery::FailedToCreate))
                .count();
            let placements = delivered
                .iter()
                .filter(|delivery| matches!(delivery, OpDelivery::Placement(_)))
                .count();
            assert_eq!(
                refusals + placements + answers.len(),
                delivered.len(),
                "{what}: a copy answers create-updates, refused-add alerts and \
                 placement notices, and nothing else: {delivered:?}"
            );
            // Q941: the elements the pin's writers enqueued, counted as in the link
            // replay — one `removeInventoryItems` and one `bulkUpdateArrays` per
            // moved add, zero and empty for the eleven cases that never reach 661.
            // The case with a writer compares the bytes below against what
            // Ferroan's writers build off the notice.
            let removals = fixture_array(&case["expected"], "calls", &what)
                .iter()
                .filter(|call| call.as_str() == Some("removeInventoryItems"))
                .count();
            let updates = fixture_array(&case["expected"], "calls", &what)
                .iter()
                .filter(|call| call.as_str() == Some("bulkUpdateArrays"))
                .count();
            let enqueued = case["expected"]["placementElements"]
                .as_u64()
                .unwrap_or_else(|| panic!("{what}: a recorded element count is a number"));
            assert_eq!(
                placements, removals,
                "{what}: one placement per removal the pin sent, 681 and 682 riding one \
                 `OpDelivery::Placement`"
            );
            assert_eq!(
                enqueued as usize,
                removals + updates,
                "{what}: one element per viewer message the pin's own writers send, \
                 and no other writer ran"
            );
            let bodies: Vec<String> = fixture_array(&case["expected"], "placementBodies", &what)
                .iter()
                .map(|body| {
                    body.as_str()
                        .unwrap_or_else(|| panic!("{what}: a recorded placement body is text"))
                        .to_owned()
                })
                .collect();
            assert_eq!(
                bodies.len(),
                enqueued as usize,
                "{what}: one recorded body per element the rig counted, and none lost \
                 between the queue and the recording"
            );

            // The add whose body matches a reply is the add that *succeeded*, so the
            // replies pair with the tail of `adds` and not its head — as in the link
            // replay. For the two cases whose adds and create-updates do not pair off
            // one to one the tail is what is left after the difference, and the
            // key-diff below reads the pair whole.
            assert!(
                adds.len() >= creates.len(),
                "{what}: every create-update has the add that made it"
            );
            let first_paired = adds.len() - creates.len();
            for (body, row) in adds[first_paired..].iter().zip(&creates) {
                assert_stored(body, row, &blocks, &what);
            }
            if adds.len() != creates.len() {
                // Two cases, and the two reasons they do not pair off are different.
                // `copy-the-service-refuses-the-add` refuses both adds, so 1779-1785
                // raised the alert instead of 1777 answering and the recording
                // carries no row for either; `copy-the-first-add-is-refused` answers
                // the fallback's, so the tail pairs and the reply's item is the
                // second add's. What both carry is the pair of calls, so the two
                // bodies are compared against each other: `AddInventoryItem`
                // (614-672) changes nothing but the folder between its first attempt
                // and its fallback's, so every other key has to agree.
                assert_eq!(adds.len(), 2, "{what}: the first add and the fallback's");
                if !creates.is_empty() {
                    assert_eq!(
                        body_values(&adds[first_paired], "ID"),
                        vec![answers[0].1.item_id.to_string()],
                        "{what}: the reply answers the fallback's add and not the refused one"
                    );
                }
                let first = form_fields(&adds[0]);
                let second = form_fields(&adds[1]);
                assert_eq!(
                    first.len(),
                    second.len(),
                    "{what}: the two adds post the same keys"
                );
                let mut differing = Vec::new();
                for (index, (key, value)) in first.iter().enumerate() {
                    assert_eq!(key, &second[index].0, "{what}: in the same order");
                    if value != &second[index].1 {
                        differing.push(key.clone());
                    }
                }
                assert_eq!(
                    differing,
                    ["Folder"],
                    "{what}: the two adds differ in the folder and in nothing else"
                );
                assert_eq!(
                    body_values(&adds[0], "Folder"),
                    vec![fixture_text(&blocks[0], "newFolderId", &what)],
                    "{what}: the first add went where the packet said"
                );
                assert_eq!(
                    body_values(&adds[1], "Folder"),
                    vec![EDIT_OBJECT_FOLDER.to_owned()],
                    "{what}: the second went to the type folder 628-637 answered"
                );
            }

            assert_sent_alerts(&delivered, case, &what);

            // Q941 FIX 4: the two bodies against what Ferroan's writers build off
            // the notice, as in the link replay. The chain runs add body → reply →
            // notice → both bodies: the key-diff above tied the fallback's add to
            // the reply's item where there is one, and [`assert_placement_bodies`]
            // ties the notice to the reply's and tokenises both bodies' ids.
            match delivered.iter().find_map(|delivery| match delivery {
                OpDelivery::Placement(notice) => Some(notice),
                _ => None,
            }) {
                Some(notice) => {
                    assert_placement_bodies(notice, answers[0].1.item_id, &bodies, &what);
                }
                None => {
                    assert!(
                        bodies.is_empty(),
                        "{what}: a case with no real writer records no bodies"
                    );
                }
            }
        }

        // The wording as well as the count, and read over the whole array rather
        // than per case so that it cannot pass vacuously: ten of these twelve cases
        // record no alert at all, `copy-the-service-refuses-the-add` walks 1781's
        // road and `copy-the-first-add-is-refused` walks 686's, so a per-case loop
        // would assert nothing on ten of them and an empty collection here would
        // mean the fixture had lost the cases that carry the two roads.
        //
        // The reason a count alone was not enough is that the worker's alert carries
        // no text — `OpDelivery::FailedToCreate` is a marker and the frame builds
        // the packet from `CREATE_FAILED_ALERT` — so the frame's own test, which
        // compares the packet against that same constant, is the code witnessing
        // itself. The recording holds the pin's literal, and this is what ties the
        // two together. The placement alert's two folder names are the rig's fakes
        // (`Program.cs`'s `EditFolderForType` and `EditGetFolder`) and the sentence
        // they compose is the recording's, as [`assert_sent_alerts`] says.
        let alerts: Vec<String> = cases.iter().flat_map(recorded_alerts).collect();
        assert!(
            !alerts.is_empty(),
            "no recorded copy alert at all, so the wording below would prove nothing \
             and the two cases that carry a road have left the fixture"
        );
        assert!(
            alerts
                .iter()
                .any(|alert| alert == ferroan_scene::inventory_ops::CREATE_FAILED_ALERT),
            "1781's alert has left the fixture, so `copy-the-service-refuses-the-add` \
             is no longer walked"
        );
        let placed = ferroan_scene::placement::placement_alert(
            DEFAULT_FOLDER_NAME,
            Some(EDIT_PARENT_FOLDER_NAME),
        );
        assert!(
            alerts.contains(&placed),
            "686's alert has left the fixture, so `copy-the-first-add-is-refused` is \
             no longer walked"
        );
        for alert in &alerts {
            assert!(
                alert == ferroan_scene::inventory_ops::CREATE_FAILED_ALERT || *alert == placed,
                "the recording carries an alert neither road raises: {alert}"
            );
        }
    }

    /// Q912 (P5.118): every recorded link replayed against the recording's own
    /// facts — what the pinned `Scene.HandleLinkInventoryItem`
    /// (`Scene.Inventory.cs` 1804-1848) added and told the viewer, and the two
    /// gates at 1812-1813 and 1815 that refuse one before anything is added.
    ///
    /// All seven replay; `recorded_edit_cases` holds the walked and the listed
    /// lists to the fixture's whole case set, so neither can grow a name the
    /// other does not carry.
    /// `link-with-no-presence` is 1815's road and its answer is an empty call list,
    /// which is the whole of what the pin does there: 1844-1847 logs and falls out,
    /// and 1817-1835's duplicate-link check is commented out at the pin, so no
    /// folder is read either.
    /// `link-an-animation-set` is 1772-1774's road, and the recording's masks are
    /// `AnimationSet.enforceItemPermitions(it, true)`'s (`AnimationSet.cs` 59-85)
    /// taken over the five the link built: base and current down to `All` (581632,
    /// which carries no export bit), next down to `Copy | Modify` (49152), and the
    /// group and everyone masks cleared.
    /// `link-into-a-nil-folder` is FIX 3's witness and the first recorded case to
    /// walk `Scene.AddInventoryItem`'s second fallback (638-650): its destination is
    /// zero and its asset type 24 is not a folder type, so 628's `Enum.IsDefined`
    /// gate keeps the type lookup out, the root the rig's `EditRootFolder`
    /// (`tools/give-oracle/Program.cs` 2222-2226) answers is what the item lands
    /// in, and the create-update carries that folder and not the packet's nil —
    /// which is why `create_new_inventory_item` builds its reply from the item
    /// after the add and not from the arguments it was given (1777).
    /// `link-lsl-creation-restricted-to-administrators` is FIX 8's, and the one
    /// case whose settings the replay takes off the recording instead of from
    /// [`recorded_link_gates`]'s bypass: its rig registered
    /// `DefaultPermissionsModule` over `allowed_script_creators = Administrators`
    /// and `allow_grid_gods = true` (`Program.cs` 2255-2286) and left
    /// `serverside_object_permissions` at its default, so 158's
    /// `m_bypassPermissions` is false and the module's own rule at 2478-2488
    /// decides. The recording's four arrays are then compared directly and all four
    /// are empty: no service call, no alert, no create-update and no callback id.
    /// What keeps those empties from being a gate that refuses everything is the
    /// pair beside it — `a_link_the_create_gate_refuses_sends_nothing` admitting the
    /// object type under the same enforced state, and
    /// `the_create_gate_reads_the_present_administrator_and_not_the_cache`
    /// admitting the LSL type on a level of 200 through the same gate — so the
    /// refusal here is 2483's LSL clause over a level the pin's own 652 read as 0.
    ///
    /// `link-refused-by-the-create-gate` is the one case Ferroan does not
    /// reproduce, and its branch below says so rather than passing over it. The rig
    /// subscribed the permissions hub's handler with a fixed answer
    /// (`Scene.Permissions.cs` 1185-1197 over a handler registered at
    /// `PermissionsModule.cs` 315) rather than registering the module, so what is
    /// recorded is the gate's effect on an object type and not the module's rule;
    /// Ferroan's gate is the module's two clauses (`PermissionsModule.cs`
    /// 2478-2488), and neither refuses an object type, so a stock region adds the
    /// item and tells the viewer where the recording says the pin refused.
    /// `link-the-first-add-is-refused` is Q941's, and the one case here whose
    /// first add is refused: 616's `AddItem` answers false, 628-650 resolve the
    /// root because a link's asset type 24 is no folder type, 652's add answers
    /// true and 658's `originalFolder.IsNotZero()` holds, so 661 runs `ChangePlacement`
    /// (674-688) and the recording carries 680's `getFolder`, 681's
    /// `removeInventoryItems`, 682's `bulkUpdateArrays`, 686's alert and then
    /// 1777's create-update over the **root** and not the folder the packet named.
    /// The branch below sets the rig's three knobs from the case's own
    /// `refuseFirstAdd` and compares all eight recorded calls, the one alert and
    /// the one create-update — and, since Q941 FIX 4, the two bodies the pin's
    /// own writers enqueued against the two Ferroan's writers rebuild off the
    /// notice (`assert_placement_bodies`), the alert coming from the recording's
    /// `agentAlerts` and the two folder names from the rig's own fakes.
    #[tokio::test]
    async fn every_recorded_link_replays() {
        let cases = recorded_edit_cases(
            "links",
            &[
                "link-a-new-item",
                "link-refused-by-the-create-gate",
                "link-with-no-presence",
                "link-an-animation-set",
                "link-into-a-nil-folder",
                "link-the-first-add-is-refused",
                "link-lsl-creation-restricted-to-administrators",
            ],
            // Q941 emptied this list: `link-the-first-add-is-refused` was the one
            // case it held and the port it waited for is this item's. The list
            // stays and its two assertions stay with it — a case both walked and
            // listed reddens, and a listed reason that names no item reddens —
            // because the next recorded case a replay cannot walk is owed the same
            // two witnesses.
            &[],
        );

        for case in &cases {
            let what = name(case);
            let present = fixture_flag(&case["input"], "present", &what);
            let admitted = fixture_flag(&case["input"], "allowCreate", &what);
            let frame = edit_frame();
            // Two things this worker reads off the frame, each awaiting its own
            // answer inside the call, so the seat is taken before them and no
            // barrier follows: 1815's presence read and — for the one case that
            // walks a successful fallback — Q941's 676–679 seat read, which
            // `placement_notice` answers with the feed this seat carries. The
            // feed value itself is not kept — since Q912 the create-failure
            // alert is a delivery of the job's own and `perform_link` sends it
            // through `send` — but its **session** is read now: the seat carries
            // it into 13574's `SessionID`, and the one case that records a
            // removal compares the bytes, so every present case seats over the
            // rig's named session and the other six never read it.
            if present {
                seated_session(&frame, editor(), fixture_uuid(EDIT_WRITER_SESSION)).await;
            }
            let mock = MockMove::new();
            *lock(&mock.type_folder) = Some(fixture_uuid(EDIT_OBJECT_FOLDER));
            // 638-650's second fallback, which `link-into-a-nil-folder` walks. The
            // rig's `EditRootFolder` (`Program.cs` 2222-2226) answers the same
            // folder on every call, so the knob is set for every case and not only
            // for the one that reads it.
            *lock(&mock.root_folder) = Some(fixture_uuid(EDIT_ROOT_FOLDER));
            // Q941's 661, and the three knobs are read off the case and not
            // hard-coded: `refuseFirstAdd` is the rig's own counter closed over
            // `ObserveLink`'s proxy (`tools/give-oracle/Program.cs` 2220), so the one
            // case that carries it walks the fallback and the other six leave every add
            // to `add_answer` exactly as before.
            if fixture_flag(&case["input"], "refuseFirstAdd", &what) {
                *lock(&mock.refuse_first_add) = 1;
                *lock(&mock.root_folder_name) = Some(EDIT_ROOT_FOLDER_NAME.to_owned());
                *lock(&mock.parent_folder) = Some((
                    fixture_uuid(EDIT_PARENT_FOLDER),
                    EDIT_PARENT_FOLDER_NAME.to_owned(),
                ));
            }
            let client = mock_service(mock.clone()).await;

            let mut delivered: Vec<OpDelivery> = Vec::new();
            perform_link(
                &link_job_from(case),
                &frame,
                &client,
                &recorded_link_gates(case),
                &mut |delivery| delivered.push(delivery),
            )
            .await;

            if !admitted {
                // The divergence, asserted. Ferroan's create gate on a stock region
                // admits an object type, so the link is added and answered; the
                // recording's call list is empty because the rig's handler answered
                // false. What is compared here is Ferroan's own answer, and the
                // masks it carries are witnessed by the admitted cases beside it.
                assert!(
                    recorded_edit_calls(case).is_empty(),
                    "{what}: the pin made no call at all, which is what this branch diverges from"
                );
                assert_eq!(
                    mock.timeline(),
                    ["METHOD=ADDITEM".to_owned()],
                    "{what}: and Ferroan adds the item where the pin refused"
                );
                // One delivery and it is the create-update, which is the whole of
                // "and raises no alert, because the add answered": 1777's road and
                // not 1781's, and `OpDelivery::FailedToCreate` is the only shape a
                // refused add takes.
                assert_eq!(delivered.len(), 1, "{what}: and tells the viewer about it");
                let (callback_id, _) = match &delivered[0] {
                    OpDelivery::CreateUpdate { callback_id, item } => (*callback_id, item.item_id),
                    _ => panic!("{what}: a link answers a create-update"),
                };
                assert_eq!(
                    callback_id,
                    fixture_number(&case["input"], "callbackId", &what) as u32,
                    "{what}: under the block's own callback id"
                );
                continue;
            }

            assert_eq!(
                mock.timeline(),
                recorded_edit_calls(case),
                "{what}: Ferroan's calls are the pin's, in the order the pin made them"
            );

            // Q941 FIX 5: the ordered delivery sequence against the recording's
            // own call list, which [`assert_delivery_order`] compares — its doc
            // gives the inversion this closes, which passed every count below it
            // and the circuit session test in `main.rs` alike.
            assert_delivery_order(&delivered, case, &what);

            // Q941: 661's three messages and the alert 1781 raises, both counted and
            // worded off the recording. 680's `getFolder` is a service call and is
            // already in the timeline above; 681 and 682 are viewer messages and stand
            // in no `served` entry, so what is left to compare here is one
            // `OpDelivery::Placement` per recorded `removeInventoryItems` — 681 and 682
            // riding the one notice, as they do at the pin — and the wording of every
            // alert the pin sent and no other, which [`assert_sent_alerts`] compares
            // and whose doc gives the reason the two folder names are the rig's and
            // the sentence is the recording's.
            let placements = delivered
                .iter()
                .filter(|delivery| matches!(delivery, OpDelivery::Placement(_)))
                .count();
            let removals = fixture_array(&case["expected"], "calls", &what)
                .iter()
                .filter(|call| call.as_str() == Some("removeInventoryItems"))
                .count();
            assert_eq!(
                placements, removals,
                "{what}: one placement per removal the pin sent, 681 and 682 riding one \
                 `OpDelivery::Placement`"
            );
            // Q941: and the count the rig took off the pin's own writers. The rig
            // builds a real `LLClientView` for this case and registers the queue it
            // already had on the scene, so 13586 and 13699 really enqueue and the
            // case records how many. The expected number is read off the
            // recording and not written here — one element per `removeInventoryItems`
            // and one per `bulkUpdateArrays` — which is zero for the six cases that
            // have no real writer and carry no call of either.
            let updates = fixture_array(&case["expected"], "calls", &what)
                .iter()
                .filter(|call| call.as_str() == Some("bulkUpdateArrays"))
                .count();
            let enqueued = case["expected"]["placementElements"]
                .as_u64()
                .unwrap_or_else(|| panic!("{what}: a recorded element count is a number"));
            assert_eq!(
                enqueued as usize,
                removals + updates,
                "{what}: one element per viewer message the pin's own writers send, \
                 and no other writer ran"
            );
            // Q941 FIX 4: and the bodies themselves. `WriterHarness`'s doc used to
            // give two reasons the bytes were drained and not kept; the first —
            // that a recorded body would pin one run's random ids — is what
            // `Placehold` now removes, so the case records what the pin's writers
            // enqueued as `placementBodies` and the one case with a writer
            // compares them below against what Ferroan's writers build.
            let bodies: Vec<String> = fixture_array(&case["expected"], "placementBodies", &what)
                .iter()
                .map(|body| {
                    body.as_str()
                        .unwrap_or_else(|| panic!("{what}: a recorded placement body is text"))
                        .to_owned()
                })
                .collect();
            assert_eq!(
                bodies.len(),
                enqueued as usize,
                "{what}: one recorded body per element the rig counted, and none lost \
                 between the queue and the recording"
            );
            assert_sent_alerts(&delivered, case, &what);

            let adds = bodies_for(&mock, "ADDITEM");
            let creates = fixture_array(&case["expected"], "createUpdates", &what);
            let callbacks: Vec<u32> = fixture_array(&case["expected"], "callbackIds", &what)
                .iter()
                .map(|callback| {
                    callback
                        .as_u64()
                        .unwrap_or_else(|| panic!("{what}: a recorded callback id is a number"))
                        as u32
                })
                .collect();
            let answers: Vec<(u32, &CreateUpdateItem)> = delivered
                .iter()
                .filter_map(|delivery| match delivery {
                    OpDelivery::CreateUpdate { callback_id, item } => Some((*callback_id, item)),
                    _ => None,
                })
                .collect();
            // Q941: the pin's call list counts the adds and not the reply list.
            // `link-the-first-add-is-refused` makes two `addItem` calls — 614's
            // refused one and 657's fallback — and still gets one create-update,
            // so `adds.len() == creates.len()` held for the other six only by
            // accident of their shape and said nothing about the seventh.
            let add_calls = fixture_array(&case["expected"], "calls", &what)
                .iter()
                .filter(|call| call.as_str() == Some("addItem"))
                .count();
            assert_eq!(
                adds.len(),
                add_calls,
                "{what}: one add per `addItem` the pin's own call list names"
            );
            assert_eq!(
                answers.len(),
                creates.len(),
                "{what}: the linker is told about as many new items as the pin told it about"
            );
            assert_eq!(
                callbacks.len(),
                creates.len(),
                "{what}: one callback id per new item, or the zips below drop a pair"
            );
            // The add whose body matches a reply is the add that *succeeded*, so
            // the replies pair with the tail of `adds` and not its head: for the
            // refused-first case that is the second add, carrying the folder 657's
            // fallback chose and not the folder the packet named, which is what
            // 1777's reply is built from. Every other case has one add and one
            // reply, so the tail is the whole list and the pairing is unchanged.
            assert!(
                adds.len() >= answers.len(),
                "{what}: every create-update has the add that made it"
            );
            let first_paired = adds.len() - answers.len();
            for (offset, (answer, (row, recorded))) in answers
                .iter()
                .zip(creates.iter().zip(&callbacks))
                .enumerate()
            {
                let &(callback_id, item) = answer;
                assert_eq!(
                    callback_id, *recorded,
                    "{what}: the block's own callback id"
                );
                assert_stored(&adds[first_paired + offset], row, &[], &what);
                assert_create_update(item, row, &what);
            }
            if creates.is_empty() {
                // Two recorded cases answer nothing and the empty timeline above is
                // the whole of each one's answer, from two different doors.
                // `link-with-no-presence` is 1815's: the gate reads the frame, finds
                // nobody seated, and 1844-1847 logs and falls out.
                // `link-lsl-creation-restricted-to-administrators` is 1812-1813's:
                // the module the rig registered answers false over 2478-2488, so the
                // return is ahead of the frame read and ahead of every folder
                // lookup. 1817-1835's duplicate-link check is commented out at the
                // pin, so neither reads a folder.
                assert!(
                    delivered.is_empty(),
                    "{what}: and the viewer is told nothing"
                );
                continue;
            }
            assert_eq!(
                body_values(&adds[first_paired], "ID"),
                vec![answers[0].1.item_id.to_string()],
                "{what}: the add and the create-update carry one item"
            );
            assert!(
                !delivered
                    .iter()
                    .any(|delivery| matches!(delivery, OpDelivery::FailedToCreate)),
                "{what}: and no refused-add alert, because the add answered"
            );
            // Q941 FIX 4: the two bodies against what Ferroan's writers build off
            // the notice the delivery carries. The one case with a real writer has
            // a `Placement` delivery and two recorded bodies; the other six have
            // neither, and the `bodies.len()` assert above already tied the empty
            // array to the zero count. The id passed in is the reply's own, which
            // the assert above tied to the add's, so the chain runs add body →
            // reply → notice → both bodies.
            match delivered.iter().find_map(|delivery| match delivery {
                OpDelivery::Placement(notice) => Some(notice),
                _ => None,
            }) {
                Some(notice) => {
                    assert_placement_bodies(notice, answers[0].1.item_id, &bodies, &what);
                }
                None => {
                    assert!(
                        bodies.is_empty(),
                        "{what}: a case with no real writer records no bodies"
                    );
                }
            }
        }
    }

    /// `Scene.AddInventoryItem`'s second fallback (638-650), which no recorded copy
    /// case reaches because the pin's fake answers `GetFolderForType` with a folder
    /// on every call. `link-into-a-nil-folder` is the one recorded case that walks
    /// the leg and it walks it without this test's zeroing, because a link's asset
    /// type 24 fails 628's `Enum.IsDefined` gate and the type lookup is never made.
    /// A copy into a nil folder with no type folder takes the root the service
    /// names, and the create-update carries the item where the fallback put it —
    /// which is why `create_new_inventory_item` builds its reply from the item after
    /// the add and not from the arguments it was given (1777).
    ///
    /// The packet is the recording's own `copy-own-item` with its `NewFolderID`
    /// zeroed, so the source row, the permissions and the masks are the pin's and
    /// only the folder is this test's.
    #[tokio::test]
    async fn a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root() {
        let what = "a copy into a nil folder with no type folder";
        let mut case = recorded_edit_case("copies", "copy-own-item");
        case["input"]["items"][0]["newFolderId"] = serde_json::json!(Uuid::nil().to_string());
        let blocks = fixture_array(&case["input"], "items", what);

        let mock = MockMove::new();
        // Both folder knobs are left at their defaults, which are the empty answer
        // 813's `folder is null` reads for the type lookup, and the root is the one
        // this test names. No frame: `perform_copy` posts to none since Q912.
        *lock(&mock.root_folder) = Some(fixture_uuid(EDIT_ROOT_FOLDER));
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", what)
                ),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=GETROOTFOLDER".to_owned(),
                "METHOD=ADDITEM".to_owned(),
            ],
            "{what}: the fallback walked the type folder, found nothing, and took the root"
        );
        let adds = bodies_for(&mock, "ADDITEM");
        assert_eq!(adds.len(), 1, "{what}: one add");
        assert_eq!(
            body_values(&adds[0], "Folder"),
            vec![EDIT_ROOT_FOLDER.to_owned()],
            "{what}: and it went to the root folder"
        );
        assert_eq!(
            delivered.len(),
            1,
            "{what}: and the viewer was told about the item"
        );
        let (callback_id, item) = match &delivered[0] {
            OpDelivery::CreateUpdate { callback_id, item } => (*callback_id, item),
            _ => panic!("{what}: a copy answers a create-update"),
        };
        assert_eq!(
            callback_id,
            fixture_number(&blocks[0], "callbackId", what) as u32,
            "{what}: under the block's own callback id"
        );
        assert_eq!(
            item.folder,
            fixture_uuid(EDIT_ROOT_FOLDER),
            "{what}: and the create-update carries the folder the fallback moved it to, not the packet's nil"
        );
        // One delivery and it is the create-update, which is also "and no alert,
        // because the add answered": 1777's road and not 1781's.
    }

    /// Q912 FIX 2's second half: a type-folder lookup the service answers with a
    /// success and no folder. The pin's connector indexes the reply for it —
    /// `BuildFolder((Dictionary<string, object>)ret["folder"])` at
    /// `XInventoryServicesConnector.cs` 198 — and nothing catches:
    /// `MakePostDicRequest` logs and rethrows at 847, `Scene.AddInventoryItem`
    /// (614-672) has no `try`, `Scene.CopyInventoryItem` (1592-1645) has none and
    /// `LLClientView.HandleCopyInventoryItem` (10511-10523) has none either, so
    /// the `KeyNotFoundException` ends the method and the packet behind it.
    ///
    /// The fold this test reddens is the one the code made. `folder_for_type`
    /// answered `Ok(None)` for a successful reply carrying no folder, which is
    /// the state the service's own empty document reads as, so 628's lookup fell
    /// through to 639's root, 652's add wrote an item the pin never wrote, and
    /// 1777 told the viewer about it. The packet is the recording's own
    /// `copy-own-item` with its folder zeroed and its one block carried twice, so
    /// the timeline below also says the block behind the throw was never read.
    ///
    /// The empty document stays `Ok(None)`, and
    /// `a_copy_into_a_nil_folder_with_no_type_folder_takes_the_root` above is the
    /// test that holds it: `XInventoryInConnector.cs` 296-310 answers a `<Server
    /// Response />` with no `RESULT` when the service has no folder of that type,
    /// `CheckReturn` reads that as false at 134 and the connector returns null.
    #[tokio::test]
    async fn a_copy_whose_type_folder_answer_names_no_folder_stops_before_the_root_and_the_write() {
        let what = "a copy whose type folder answer names no folder";
        let mut case = recorded_edit_case("copies", "copy-own-item");
        let mut blocks = fixture_array(&case["input"], "items", what);
        blocks[0]["newFolderId"] = serde_json::json!(Uuid::nil().to_string());
        // The packet's own block a second time, so a job that ran on would read
        // it and the timeline would carry a second `GETITEM`.
        blocks.push(blocks[0].clone());
        case["input"]["items"] = serde_json::Value::Array(blocks.clone());

        let mock = MockMove::new();
        // The success with no folder, and the root named behind it so that a job
        // which ran on had somewhere to write the item it should not have written.
        *lock(&mock.type_folder_body) = Some(SUCCESS_WITHOUT_FOLDER_REPLY.to_owned());
        *lock(&mock.root_folder) = Some(fixture_uuid(EDIT_ROOT_FOLDER));
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", what)
                ),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
            ],
            "{what}: the type lookup ended the method at 198, so neither the root at \
             639 nor the add at 652 nor the block behind it ran"
        );
        assert!(
            delivered.is_empty(),
            "{what}: and the viewer was told nothing, neither the create-update at \
             1777 nor the alert at 1781: {delivered:?}"
        );
    }

    /// The same lookup on the road its decode is strict for, which
    /// [`SUCCESS_WITHOUT_FOLDER_REPLY`] does not walk: a healthy status carrying
    /// a document the reader cannot parse. `folder_for_type` reads its reply
    /// through `post_raw_stream`, because `MakePostDicRequest` (791) hands the
    /// stream to the throwing overload at 841, whose parse has no `catch` of its
    /// own: 844's catch logs at 846 and rethrows at 847. 190-199's body has no
    /// `try`, `Scene.AddInventoryItem` (614-672) has none, and neither does
    /// `Scene.CopyInventoryItem` (1592-1645), so the throw ends the packet.
    ///
    /// A leg that took `post_raw` instead would swallow these bytes into the
    /// empty map 862 answers, `CheckReturn` (131-146) would read that as false,
    /// and the lookup would answer the very `Ok(None)` the service's own empty
    /// document reads as — so 628's fallback would fall through to 639's root,
    /// find the folder this test named behind it, and write. That is the fold this
    /// item's FIX 2 closed on the success-with-no-folder road, and it is measured
    /// on this one too: reverting the line answers a timeline of eight calls where
    /// the pin reached two, the packet's own block read twice and written twice.
    ///
    /// The bytes are [`MALFORMED_MOVE_REPLY`]'s, recorded against the pin's own
    /// connector at `MoveItems` and not at `GetFolderForType`; what this test
    /// pins is Ferroan's strict decode and its consequence for the job, as
    /// `a_folder_reply_the_reader_cannot_parse_ends_the_job_before_the_items`
    /// does for the folders leg, and not a recorded answer at this call site,
    /// which nothing records.
    ///
    /// The test above and the root's two are not each other's witness. This one
    /// throws in the reader at 841 and answers an `Err`; the success that names no
    /// folder passes the reader and throws at 198's index, and only that second is
    /// what FIX 2's `_ => Err` arm turns. Both roads end the job, a revert reopens
    /// each on its own body, and only a suite that sets both says so.
    #[tokio::test]
    async fn a_malformed_type_folder_reply_ends_the_copy_before_the_root_and_the_write() {
        let what = "a malformed type folder reply";
        let mut case = recorded_edit_case("copies", "copy-own-item");
        let mut blocks = fixture_array(&case["input"], "items", what);
        blocks[0]["newFolderId"] = serde_json::json!(Uuid::nil().to_string());
        // The packet's own block a second time, so a job that ran on would read
        // it and the timeline would carry a second `GETITEM`.
        blocks.push(blocks[0].clone());
        case["input"]["items"] = serde_json::Value::Array(blocks.clone());

        let mock = MockMove::new();
        // The undecodable body under a healthy status, and the root named behind
        // it so that a job which ran on had somewhere to write the item it should
        // not have written.
        *lock(&mock.type_folder_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        *lock(&mock.root_folder) = Some(fixture_uuid(EDIT_ROOT_FOLDER));
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", what)
                ),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
            ],
            "{what}: the throw left the reader at 841, so neither the root at 639 \
             nor the add at 652 nor the block behind it ran"
        );
        assert!(
            delivered.is_empty(),
            "{what}: and the viewer was told nothing, neither the create-update at \
             1777 nor the alert at 1781: {delivered:?}"
        );
    }

    /// Q912 FIX 2's second half at the root, which is the pin's other index: the
    /// type lookup answers the empty document — the state the walk on to 639
    /// reads — and the root's own answer names no folder, so `GetRootFolder`
    /// (180-188) throws at 187 and 652's add never runs.
    ///
    /// **The delivery is this test's witness and the timeline is not.** The old
    /// fold answered `Ok(None)` here too, and 652's add then read that as the
    /// refusal at 1779-1785 and posted the alert — so the timeline was already
    /// these three entries, the root lookup having run either way, and the
    /// assertion that reddened on the unfixed code is
    /// `delivered.is_empty()`: the pin throws at 187, which ends the method
    /// without 1781's alert and without 1777's create-update, and a viewer is
    /// told nothing at all.
    ///
    /// The two knobs are two because the pin's two lines are two, and a fix that
    /// answered only one of them would leave this road writing the item.
    #[tokio::test]
    async fn a_copy_whose_root_folder_answer_names_no_folder_stops_before_the_write() {
        let what = "a copy whose root folder answer names no folder";
        let mut case = recorded_edit_case("copies", "copy-own-item");
        case["input"]["items"][0]["newFolderId"] = serde_json::json!(Uuid::nil().to_string());
        let blocks = fixture_array(&case["input"], "items", what);

        let mock = MockMove::new();
        // The type folder's own empty answer, left at the knob's default, and the
        // root's body the success with no folder.
        *lock(&mock.root_folder_body) = Some(SUCCESS_WITHOUT_FOLDER_REPLY.to_owned());
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", what)
                ),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=GETROOTFOLDER".to_owned(),
            ],
            "{what}: the root lookup ended the method at 187, so the add at 652 never ran"
        );
        assert!(
            delivered.is_empty(),
            "{what}: and the viewer was told nothing: {delivered:?}"
        );
    }

    /// The root lookup on the road its decode is strict for, the same distinction
    /// the type folder above carries and for the same reason: 180-188 catches
    /// nothing, `MakePostDicRequest`'s parse throws at 841 and 847 rethrows it,
    /// and `Scene.AddInventoryItem` (614-672) has no `try` to catch it in.
    ///
    /// Under `post_raw` these bytes would answer the empty map 862 puts,
    /// `CheckReturn` (131-146) would read it as false, and 639's lookup would
    /// answer `Ok(None)` — a folder to fall through to that this packet's nil
    /// destination never had either. The fallback then has nowhere to write,
    /// answers `Ok(false)`, and `CreateNewInventoryItem` (1745-1786) reads that as
    /// the refusal at 1779-1785 and posts the alert for a copy the pin abandoned.
    ///
    /// That is measured and not predicted. Reverting this one line reddens this
    /// test alone, on `and the viewer was told nothing: [FailedToCreate]`, and
    /// leaves the type folder's and the add's malformed-body witnesses green. The
    /// test above holds the success that names no folder and reddens on the same
    /// alert through the other exception; this one holds the body that never
    /// reaches 187 at all.
    ///
    /// The bytes are [`MALFORMED_MOVE_REPLY`]'s for the reason the type folder's
    /// test gives: recorded at `MoveItems` and not at `GetRootFolder`, so what is
    /// pinned is Ferroan's strict decode and the job's end, not a recorded answer
    /// at this call site.
    #[tokio::test]
    async fn a_malformed_root_folder_reply_ends_the_copy_before_the_write() {
        let what = "a malformed root folder reply";
        let mut case = recorded_edit_case("copies", "copy-own-item");
        case["input"]["items"][0]["newFolderId"] = serde_json::json!(Uuid::nil().to_string());
        let blocks = fixture_array(&case["input"], "items", what);

        let mock = MockMove::new();
        // The type folder's own empty answer, left at the knob's default, and the
        // root's body the reader cannot parse.
        *lock(&mock.root_folder_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", what)
                ),
                "METHOD=GETFOLDERFORTYPE".to_owned(),
                "METHOD=GETROOTFOLDER".to_owned(),
            ],
            "{what}: the throw left the reader at 841, so the add at 652 never ran"
        );
        assert!(
            delivered.is_empty(),
            "{what}: and the viewer was told nothing: {delivered:?}"
        );
    }

    /// Q912 FIX 2's first half, at the write and with another block waiting
    /// behind it. `update-a-write-that-throws` is the recording's own two-block
    /// packet whose first `UpdateItem` throws at the pin, so both blocks are
    /// served rows the editor owns and the second one is a block the pin never
    /// reached: its calls stop at the first write and `threw` is true.
    ///
    /// The recorded case reaches that end through the transport road, the mock's
    /// `update_status` at 500. This is the second road and the one FIX 2 added:
    /// a healthy status carrying a document the reader cannot parse.
    /// `XInventoryServicesConnector.UpdateItem` (448-485) catches nothing, its
    /// `MakePostDicRequest` (791) tests the length at 838, hands the stream to
    /// the throwing overload at 841, catches at 844, logs at 846 and rethrows at
    /// 847 — and `Scene.UpdateInventoryItem` (1016-1166) has no `try`, so the
    /// throw leaves the method at 1141 and out of the handler's loop at 10485.
    /// The block behind is therefore neither read nor written nor answered.
    ///
    /// What the test says did **not** happen is the fold this code used to make.
    /// `update_item` read its reply through the swallowing decoder, so these same
    /// bytes answered the empty map at 862, `CheckReturn` (131-146) read it as
    /// false, the pin's 1141 discarded that false and logged nothing, and the
    /// loop went on to the second block: a second `GETITEM` and a second
    /// `UPDATEITEM` for a packet the pin had already abandoned.
    ///
    /// The bytes are [`MALFORMED_MOVE_REPLY`]'s, recorded against the pin's own
    /// connector at `MoveItems` and not at `UpdateItem`; what this test pins is
    /// Ferroan's strict decode and its consequence for the job, as
    /// `a_folder_reply_the_reader_cannot_parse_ends_the_job_before_the_items`
    /// does for the folders leg, and not a recorded answer at this call site,
    /// which nothing records.
    #[tokio::test]
    async fn a_malformed_update_reply_ends_the_packet_before_the_next_block() {
        let what = "a malformed update reply with another block behind it";
        let case = recorded_edit_case("updates", "update-a-write-that-throws");
        let blocks = fixture_array(&case["input"], "items", "update-a-write-that-throws");
        assert_eq!(
            blocks.len(),
            2,
            "{what}: the recorded packet carries two blocks, so the second one is \
             a block the pin never reached"
        );

        let mock = MockMove::new();
        // The status stays healthy and the body is the undecodable one, so the
        // only thing that can stop the job is the write's own reply.
        *lock(&mock.update_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        for row in fixture_array(&case["input"], "stored", "update-a-write-that-throws") {
            serve_edit_row(&mock, &row);
        }
        let client = mock_service(mock.clone()).await;

        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_update(&update_job_from(&case), &client, &mut |delivery| {
            delivered.push(delivery);
        })
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "itemId", "update-a-write-that-throws")
                ),
                "METHOD=UPDATEITEM".to_owned(),
            ],
            "{what}: the job ends where the pin's rethrow escapes 1141, and the \
             second block is never read"
        );
        assert!(
            delivered.is_empty(),
            "{delivered:?}: {what}: and nothing is answered, because 1157 sits \
             behind 1141 in the same method that threw"
        );
    }

    /// Q912 FIX 2's second half, at the add and with another block waiting
    /// behind it. `copy-two-blocks` is the recording's own two-block copy that
    /// writes both, so the block behind the failing add is a block the pin would
    /// have made.
    ///
    /// The add fails here on the transport road, `add_status` at 503, and the
    /// body knob reaches the same end the other way; both are exceptions and
    /// neither is the refusal. `XInventoryServicesConnector.AddItem` (413-446)
    /// catches nothing, `MakePostDicRequest` rethrows at 847, and
    /// `Scene.AddInventoryItem` (614-672) has no `try` — so the throw from 616's
    /// add ends the method before 625's fallback folder, ends
    /// `CopyInventoryItem` (1592-1645), whose own loop at 10485's counterpart
    /// carries no `try` either, and leaves the block behind unmade.
    ///
    /// The fold this code used to make is the whole of what the test says did not
    /// happen. `add_item`'s transport failure answered `false`, which is
    /// indistinguishable from the refusal 616 also answers, so the method fell
    /// through to 628's type folder and 639's root, wrote the item a **second**
    /// time into a folder the pin never chose, and then answered 1781's alert.
    /// Three wrong things from one folded `Err`: a second write, a fallback the
    /// pin did not take, and an alert for a copy that threw.
    #[tokio::test]
    async fn a_failed_add_ends_the_copy_before_the_next_block() {
        let what = "a failed add with another block behind it";
        let case = recorded_edit_case("copies", "copy-two-blocks");
        let blocks = fixture_array(&case["input"], "items", "copy-two-blocks");
        assert_eq!(
            blocks.len(),
            2,
            "{what}: the recorded packet copies two items, so the second one is a \
             block the pin would have made"
        );

        let mock = MockMove::new();
        // The add leg fails and the folder knobs stay at their defaults, so a
        // worker that folded the failure into a refusal would walk the fallback
        // and the test would see those two calls on the timeline.
        *lock(&mock.add_status) = 503;
        for row in fixture_array(&case["input"], "stored", "copy-two-blocks") {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", "copy-two-blocks")
                ),
                "METHOD=ADDITEM".to_owned(),
            ],
            "{what}: the throw left 625's fallback, the second block and every \
             call either of them would have made"
        );
        assert!(
            delivered.is_empty(),
            "{delivered:?}: {what}: and the viewer is told nothing, because 1777's \
             create-update needs an add that answered and 1781's alert needs one \
             that refused"
        );
    }

    /// The add's second road to the same end, and the one the `add_body` knob was
    /// added for. The test above reaches the exception through the transport,
    /// `add_status` at 503, which `post` refuses at 624-626 whatever decode the
    /// call site picks — so it witnesses that a failed add is not the refusal, and
    /// nothing else. These bytes answer a healthy status, and the only thing that
    /// can tell the two decodes apart is the body: `post_raw_stream` leaves them
    /// an `Err` at the reader's parse (841, rethrown at 847), `post_raw` swallows
    /// them into the empty map 862 answers, `CheckReturn` (131-146) reads that as
    /// false, and 616's add then answers the very refusal it must not answer.
    ///
    /// What that fold costs is measured, and it is not the write this item's other
    /// road makes. This packet's first block has a folder, so 616 runs and answers
    /// false, 625's fallback walks 628's type lookup and 639's root, and the knob
    /// leaves both empty — so the fallback has no folder to write into and answers
    /// `Ok(false)`, which 1779-1785 reads as the refusal. **652 is never reached on
    /// this road and this test does not claim a second write**; it is reached only
    /// when a fallback finds a folder, which is the type folder's witness and not
    /// this one. What the timeline below shows instead is the whole of it: the two
    /// lookups the pin never made, and then the second block read and walked the
    /// same two lookups, because an alert is a success to the copy's loop and the
    /// block the pin abandoned was made.
    ///
    /// This is the test the `add_body` knob exists for. Before it, no test set the
    /// knob, so reverting `add_item` to `post_raw` left the suite green while
    /// restoring all of that.
    ///
    /// The bytes are [`MALFORMED_MOVE_REPLY`]'s, recorded against the pin's own
    /// connector at `MoveItems` and not at `AddItem`: what is pinned is Ferroan's
    /// strict decode and the job's end, as
    /// `a_malformed_update_reply_ends_the_packet_before_the_next_block` pins the
    /// same road at the write, and not a recorded answer at this call site, which
    /// nothing records.
    #[tokio::test]
    async fn a_malformed_add_reply_ends_the_copy_before_the_next_block() {
        let what = "a malformed add reply with another block behind it";
        let case = recorded_edit_case("copies", "copy-two-blocks");
        let blocks = fixture_array(&case["input"], "items", what);
        assert_eq!(
            blocks.len(),
            2,
            "{what}: the recorded packet copies two items, so the second one is a \
             block the pin would have made"
        );

        let mock = MockMove::new();
        // The status stays healthy and the add's own body is the undecodable one,
        // so the only thing that can stop the job is that reply. The folder knobs
        // stay at their defaults, and a worker that folded the failure into a
        // refusal would walk both fallbacks and the test would see those calls.
        *lock(&mock.add_body) = Some(MALFORMED_MOVE_REPLY.to_owned());
        for row in fixture_array(&case["input"], "stored", what) {
            serve_edit_row(&mock, &row);
        }
        let (_tree, gates) = recorded_gates(&case, what);
        let client = mock_service(mock.clone()).await;

        // A frame for the replay, as `every_recorded_copy_replays` carries one:
        // no case here walks a fallback that succeeds, so the seat read the moved
        // arm would make is never made.
        let frame = edit_frame();
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_copy(
            &copy_job_from(&case),
            &frame,
            &client,
            &gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;

        assert_eq!(
            mock.timeline(),
            [
                format!(
                    "METHOD=GETITEM:{}",
                    fixture_text(&blocks[0], "oldItemId", "copy-two-blocks")
                ),
                "METHOD=ADDITEM".to_owned(),
            ],
            "{what}: the throw left 625's fallback, the second block and every \
             call either of them would have made"
        );
        assert!(
            delivered.is_empty(),
            "{delivered:?}: {what}: and the viewer is told nothing, because 1777's \
             create-update needs an add that answered and 1781's alert needs one \
             that refused"
        );
    }

    /// One link run under one gate, over the recording's own `link-a-new-item`
    /// packet with its inventory type moved: the calls the mock served and the
    /// deliveries the worker posted.
    async fn link_run(inv_type: i32, gates: &EditGates) -> (Vec<String>, Vec<OpDelivery>) {
        let frame = edit_frame();
        let _feed = seated(&frame, editor()).await;
        link_run_on(&frame, inv_type, gates).await
    }

    /// The same run over a frame the caller seated itself, which is what a case
    /// whose viewer has to carry something specific asks for: Q912 FIX 7's
    /// administrator is seated with an account level on its controller before
    /// the gate is asked, and the gate reads it back off that viewer.
    async fn link_run_on(
        frame: &TerrainFrame,
        inv_type: i32,
        gates: &EditGates,
    ) -> (Vec<String>, Vec<OpDelivery>) {
        let mut case = recorded_edit_case("links", "link-a-new-item");
        case["input"]["invType"] = serde_json::json!(inv_type);
        let mock = MockMove::new();
        let client = mock_service(mock.clone()).await;
        let mut delivered: Vec<OpDelivery> = Vec::new();
        perform_link(
            &link_job_from(&case),
            frame,
            &client,
            gates,
            &mut |delivery| {
                delivered.push(delivery);
            },
        )
        .await;
        settled(frame, editor()).await;
        (mock.timeline(), delivered)
    }

    /// `Permissions.CanCreateUserInventory`'s second half, which is the whole of
    /// what Ferroan's create gate does, in both directions:
    /// `PermissionsModule.CanCreateUserInventory` (`PermissionsModule.cs`
    /// 2478-2488) refuses the LSL type under `m_allowedScriptCreators ==
    /// UserSet.Administrators` at 2484 and an agent who is not an administrator,
    /// and admits every other type whatever the state — 2481 answers `true` under
    /// the bypass, and 2483's test is false for every type but LSL, so 2487 returns
    /// `true`.
    ///
    /// `link-refused-by-the-create-gate` does not witness this: its rig subscribed
    /// the permissions hub's handler with a fixed answer rather than registering the
    /// module, so what it records is the hub's effect on an object type and not the
    /// module's rule, and `every_recorded_link_replays` names that divergence rather
    /// than comparing against it. The recorded case that does witness the rule is
    /// `link-lsl-creation-restricted-to-administrators`, whose rig registered the
    /// module, and that one the replay walks under the settings the recording names.
    #[tokio::test]
    async fn a_link_the_create_gate_refuses_sends_nothing() {
        let enforced = EditGates {
            bypass: false,
            script_creators_admins_only: true,
            staff: None,
            library: Library::absent(),
        };
        let (timeline, delivered) = link_run(ferroan_scene::INV_TYPE_LSL, &enforced).await;
        assert!(
            timeline.is_empty(),
            "{timeline:?}: 1812-1813 refused the link before any folder was read"
        );
        assert!(delivered.is_empty(), "and the viewer was told nothing");

        // The same gate admits the type the recording's own links carry, which is
        // what makes the refusal above the type's and not the state's.
        let case = recorded_edit_case("links", "link-a-new-item");
        let recorded = fixture_number(
            &case["input"],
            "invType",
            "the recorded link's inventory type",
        ) as i32;
        let (timeline, delivered) = link_run(recorded, &enforced).await;
        assert_eq!(
            timeline,
            ["METHOD=ADDITEM".to_owned()],
            "2483's test is false for an object type, so 2487 admits it"
        );
        assert_eq!(delivered.len(), 1, "and the viewer is told");
    }

    /// Q911 finding 2, over the create's own call site: 170-171's gate runs ahead
    /// of 173's `GetFolder`, and a create it refuses costs the inventory service
    /// nothing at all.
    ///
    /// The rule is Q912's and `a_link_the_create_gate_refuses_sends_nothing`
    /// covers it for the link. What is new here is the create's call and its place
    /// in the order, and both directions are over one rig: the refusal as the
    /// absence of every call, which is what puts the gate ahead of the folder read
    /// and not merely ahead of the add, and the admission as the folder read and
    /// the add the pin would have made.
    ///
    /// The gates are the shipped configuration's enforcing half — `bypass` off and
    /// `script_creators_admins_only` on, which `config.rs` 3706-3709 reads off
    /// `[Permissions]` and then `[Startup]` — and `staff: None` is the pin's
    /// `IsAdministrator` for a user id it knows nothing about (617-631), which is
    /// false.
    #[tokio::test]
    async fn a_create_the_script_gate_refuses_makes_no_call() {
        let enforced = EditGates {
            bypass: false,
            script_creators_admins_only: true,
            staff: None,
            library: Library::absent(),
        };
        let frame = edit_frame();
        let _feed = seated(&frame, creator()).await;

        // A script: 2483's first clause holds on the LSL type, so the gate is
        // asked, 2484's administrator clause fails, and 171 returns. No `GETFOLDER`
        // follows it, which is the whole of the order this finding is about.
        let mock = MockCreate::new();
        mock.seed(packet_folder(), creator());
        let (client, _assets) = create_service(mock.clone()).await;
        create_job(
            create(10, ferroan_scene::INV_TYPE_LSL as i8, 3),
            &frame,
            &client,
            &enforced,
            None,
        )
        .await;
        assert_eq!(
            mock.timeline(),
            Vec::<String>::new(),
            "170-171 refused before 173's `GetFolder`, so the service was never asked"
        );

        // The control over the same rig and the same gate: a notecard, whose type
        // 2483's first clause is false for, so 2487 admits it and the create
        // reaches the calls the pin makes. Without this the empty timeline above
        // could be the rig refusing everything.
        let admitted = MockCreate::new();
        admitted.seed(packet_folder(), creator());
        let (client, _assets) = create_service(admitted.clone()).await;
        create_job(create(7, 7, 0), &frame, &client, &enforced, None).await;
        settled(&frame, creator()).await;
        assert_eq!(
            admitted.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{}", packet_folder()),
                "METHOD=ADDITEM".to_owned(),
            ],
            "2483's type test is false for 7, so the gate admits and 173 reads the folder"
        );
    }

    /// Q911 finding 2's third direction: 2484 refuses only an agent who is not an
    /// administrator, and the level it decides on is the **present** one
    /// (`PermissionsModule.cs` 650-652) — Q912 FIX 7's rule, now read at the
    /// create's call site and not only at the link's.
    #[tokio::test]
    async fn an_administrator_s_script_create_is_admitted_and_an_ordinary_one_is_not() {
        let gates = EditGates {
            bypass: false,
            script_creators_admins_only: true,
            staff: Some(grid_god_gate()),
            library: Library::absent(),
        };
        let agent = creator();

        // 650-652's presence read finds the level on the seated viewer's
        // controller, so 2484 does not refuse and the create is made.
        let frame = edit_frame();
        let _feed = seat(
            &frame,
            agent,
            ferroan_scene::GodController::default().with_user_level(crate::staff::GOD_USER_LEVEL),
            Uuid::nil(),
        )
        .await;
        let mock = MockCreate::new();
        mock.seed(packet_folder(), agent);
        let (client, _assets) = create_service(mock.clone()).await;
        create_job(
            create(10, ferroan_scene::INV_TYPE_LSL as i8, 3),
            &frame,
            &client,
            &gates,
            None,
        )
        .await;
        settled(&frame, agent).await;
        assert_eq!(
            mock.timeline(),
            vec![
                format!("METHOD=GETFOLDER:{}", packet_folder()),
                "METHOD=ADDITEM".to_owned(),
            ],
            "650-652 found the administrator on the presence, so the create was made"
        );

        // The control: the same gate and the same job over a viewer whose account
        // level is the field default (53), below the pin's 200.
        let plain = edit_frame();
        let _feed = seated(&plain, agent).await;
        let refused = MockCreate::new();
        refused.seed(packet_folder(), agent);
        let (client, _assets) = create_service(refused.clone()).await;
        create_job(
            create(10, ferroan_scene::INV_TYPE_LSL as i8, 3),
            &plain,
            &client,
            &gates,
            None,
        )
        .await;
        assert!(
            refused.timeline().is_empty(),
            "{:?}: and the same gate refuses a level below 200, so the run above turned on the level and not on a gate that admits everyone",
            refused.timeline()
        );
    }

    /// Q911 finding 2's cost clause over all six states the gate can be in. A
    /// create that cannot be refused never asks for the agent's level, so the
    /// shipped default — bypass on — puts no request on the frame's channel for
    /// any create at all, however many viewers make them.
    #[test]
    fn the_create_gate_asks_for_a_level_only_when_it_can_refuse() {
        for bypass in [false, true] {
            for admins_only in [false, true] {
                let gates = EditGates {
                    bypass,
                    script_creators_admins_only: admins_only,
                    staff: None,
                    library: Library::absent(),
                };
                assert_eq!(
                    gates.create_gate_may_refuse(ferroan_scene::INV_TYPE_LSL as i8),
                    !bypass && admins_only,
                    "bypass {bypass}, admins-only {admins_only}, the LSL type"
                );
                for inv_type in [1i8, 4, 7, 12] {
                    assert!(
                        !gates.create_gate_may_refuse(inv_type),
                        "bypass {bypass}, admins-only {admins_only}, type {inv_type}: 2483's first clause is false for every type but LSL"
                    );
                }
            }
        }
    }

    /// A `StaffGate` on the shipped `[Permissions]` section with
    /// `allow_grid_gods` on: enforcement, so the module's handler exists and
    /// [`crate::staff::StaffGate::is_god`] runs its own rules, and the grid
    /// clause live. Nothing calls `note_account`, so its level cache is empty
    /// for as long as the gate lives — which is the state Q912 FIX 7's finding
    /// names, and the state a region reaches without a fetch or after an hour's
    /// expiry, and also the state a full cache leaves an agent in
    /// (`staff.rs` 351-356).
    fn grid_god_gate() -> crate::staff::StaffGate {
        let server = ferroan_config::Config::parse(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9\n\
             [Map]\nGenerateMaptiles=false\n\
             [Permissions]\nallow_grid_gods=true\n",
        )
        .expect("the grid-god fixture server config parses");
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000007\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .expect("the grid-god fixture region config parses");
        let config = crate::config::RegionConfig::from_configs(&server, &regions)
            .expect("the grid-god fixture region config builds");
        crate::staff::StaffGate::from_config(&config)
    }

    /// Q912 FIX 7: the configured create gate with an active administrator in
    /// front of it and an empty level cache behind it.
    ///
    /// `PermissionsModule.IsGridAdministrator` (`PermissionsModule.cs` 640-660)
    /// reads the level off the **presence** at 650-652 — `ScenePresence sp =
    /// m_scene.GetScenePresence(user); if (sp is not null) return
    /// (sp.GodController.UserLevel >= 200);` — and only falls through to the
    /// account service's `GetUserAccount` at 654-656 when there is none.
    /// Ferroan's gate read that service's cache instead, whose one-hour entry
    /// expires and which `note_account` refuses to write once the cache is full
    /// (`staff.rs` 351-356), so a grid god the pin admits was refused here
    /// whenever no account had been fetched for them or the entry had gone.
    ///
    /// The cache stays empty for the whole of this test and nothing writes to
    /// it: `cached_level` is asserted `None` before the link runs, and the level
    /// the gate answers on comes off the seated viewer's controller, which is
    /// where an attach puts it (`StaffGate::god_controller` building the
    /// controller `GodController.cs` 62-66 constructs). The control run seats
    /// the same viewer at the field default 0 (53), below the pin's 200, and is
    /// refused — so the admission above turned on the level and not on a gate
    /// that admits everyone.
    #[tokio::test]
    async fn the_create_gate_reads_the_present_administrator_and_not_the_cache() {
        let gate = grid_god_gate();
        let agent = editor();

        // The two reads, on one agent, with the cache empty between them.
        assert!(
            gate.cached_level(agent).is_none(),
            "the level cache holds no entry for the administrator, so a gate reading it cannot admit them"
        );
        assert!(
            !gate.is_administrator(agent),
            "and `IsAdministrator` with no level in hand says no, because 654-656's account service has nothing to answer"
        );
        assert!(
            gate.is_administrator_with_level(agent, Some(crate::staff::GOD_USER_LEVEL)),
            "while the level a present agent's controller carries says yes at 650-652"
        );

        let gates = EditGates {
            bypass: false,
            script_creators_admins_only: true,
            staff: Some(gate),
            library: Library::absent(),
        };

        // 2483's LSL type, which is the only one the restriction reaches, on the
        // recording's own link packet: admitted on the level in front of the
        // gate.
        let frame = edit_frame();
        let _feed = seat(
            &frame,
            agent,
            ferroan_scene::GodController::default().with_user_level(crate::staff::GOD_USER_LEVEL),
            Uuid::nil(),
        )
        .await;
        let (timeline, delivered) = link_run_on(&frame, ferroan_scene::INV_TYPE_LSL, &gates).await;
        assert_eq!(
            timeline,
            ["METHOD=ADDITEM".to_owned()],
            "1812-1813 admitted the link, because 650-652 found the administrator on the presence"
        );
        assert_eq!(delivered.len(), 1, "and 1777 told the viewer");

        // The control: the same gate, the same empty cache, a viewer whose
        // account level is the field default.
        let plain = edit_frame();
        let _feed = seated(&plain, agent).await;
        let (timeline, delivered) = link_run_on(&plain, ferroan_scene::INV_TYPE_LSL, &gates).await;
        assert!(
            timeline.is_empty(),
            "{timeline:?}: and the same gate refuses a level below 200, so the run above turned on the level"
        );
        assert!(delivered.is_empty(), "and the viewer was told nothing");
    }
}
