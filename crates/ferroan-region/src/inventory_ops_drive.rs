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
//      with the null skip 1696-1698 this worker runs; and Q855's
//      RemoveInventoryItem 1855-1863 and RemoveInventoryFolder 1871-1875, the
//      one DeleteItems or DeleteFolders call each with the circuit's agent as
//      its principal, which perform_remove runs; and Q915's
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
//      after and reusing one list between the two; and Q915's
//      HandleMoveTaskInventory 10643-10650, which raises OnMoveTaskItem with
//      the packet's folder, local id and item id and nothing else)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (MoveItems 487-514 and GetItem 536-561 — the two calls, the two parallel
//      lists MoveItems sends, and the null an outage answers with; and Q855's
//      DeleteFolders 375-378 over 385-404, whose two-argument form sends no
//      ONLYIFTRASH, and DeleteItems 516-534)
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
//! moves and removals (Q854, P5.101, and Q855, P5.102) and for the items a
//! viewer drags out of an object's contents (Q915, P5.117): one task drains the
//! queue the frame's [`TerrainFrame::inventory_move_items`],
//! [`TerrainFrame::inventory_remove_items`] and
//! [`TerrainFrame::move_task_inventory`] admit onto, because the frame thread
//! does no I/O (D39) and a move is two service calls per block.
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
//! One divergence, inherited and not added: 661's `ChangePlacement` (674-688)
//! has no Ferroan path, so an item the service places in a folder other than the
//! one the packet named is logged by that port and not announced.

use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::inventory_ops::{MoveJob, MoveTaskItemJob, OpJob, RemoveJob};
use ferroan_scene::inventory_transfer::GiveCopy;
use uuid::Uuid;

use crate::buy_drive::{create_update_item, moved_item};
use crate::inventory::{InvItem, InventoryClient};
use crate::take_drive::add_inventory_item;

/// Spawn the one inventory-operations worker. The inbox comes from
/// [`TerrainFrame::inventory_op_inbox`]. Shutdown cancels the task and joins it
/// (`ferroan_region::startup`'s `stage_shutdown`): the task owns the frame while
/// it waits for the next job, and the frame owns the sender, so a start that
/// left it running kept both alive for the life of the runtime.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<OpJob>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, inventory).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<OpJob>,
    inventory: InventoryClient,
) {
    while let Some(job) = inbox.recv().await {
        match job {
            OpJob::Move(job) => move_job(job, &frame, &inventory).await,
            OpJob::Remove(job) => remove_job(job, &inventory).await,
            OpJob::MoveTaskItem(job) => move_task_item_job(job, &frame, &inventory).await,
        }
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
    // (639-643) fallbacks. The answer is spent here exactly as 713 spends it,
    // so a service that refuses still owes the mover the reply below.
    add_inventory_item(inventory, &mut item).await;
    // 714: `remoteClient.SendInventoryItemCreateUpdate(item, 0)`, unconditional
    // and over the row as the add finally placed it — the folder a fallback
    // chose when the packet's was refused, as 635 and 642 write into `item.Folder`
    // — so the reply names the folder the item really is in. The frame resolves
    // the recipient off the row: the mover is its owner, 2062 having handed
    // `CreateAgentInventoryItemFromTask` the mover as `destAgent`, so the mover
    // hears it, as the pin's 714 does through `remoteClient`.
    if let Err(error) = frame.inventory_create_update(job.actor, create_update_item(&item)) {
        tracing::error!(
            "ferroan-region: the create-update reply for task item {} moved for {} was not posted: {error}; the mover is not told where the item landed",
            item.id,
            job.actor
        );
    }
    // 2069, posted after the reply on the same channel so the frame applies the
    // two in the pin's order and not the other way about. The row leaves the
    // part when 2034-2036 says it does, which the frame decided at admission and
    // this job carries; `drop_from_prim` false is 2069's own no-op. The
    // completion is also the job's place in `region.inventory-op-jobs` given
    // back, as [`move_job`] gives its own back through `move_job_done`.
    if let Err(error) =
        frame.move_task_item_done(job.local_id, job.item_id, job.drop_from_prim, job.slot)
    {
        tracing::error!(
            "ferroan-region: the completion of the move of task item {} out of prim {} for {} was not posted to the frame: {error}; the item stays in the part",
            job.item_id,
            job.local_id,
            job.actor
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    // The tuple's conversion, which is how a served reply with a `Content-Length`
    // is built; the chunked half builds its `Response` by hand instead, because a
    // body of unknown length is not a tuple.
    use axum::response::IntoResponse;
    use ferroan_scene::inventory_ops::{MoveItem, MoveJob, MoveSlot, RemoveJob};
    use ferroan_scene::inventory_transfer::GiveCopy;
    use uuid::Uuid;

    use super::{InventoryClient, perform_move, perform_remove};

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

    /// One mock inventory service, over the two calls a move makes: `MOVEITEMS`,
    /// whose answer the pin discards apart from one warning (1691-1692), and
    /// `GETITEM`, whose row becomes one read-back. Every request body is
    /// recorded in order, and every served request and every delivered row is
    /// pushed onto one timeline, so the assertion is on the order and on the
    /// fields and not on a sequence a test rebuilds after the fact.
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
        /// Everything that happened, in order: `METHOD=MOVEITEMS` and
        /// `METHOD=GETITEM:<id>` as the mock serves them, `METHOD=DELETEFOLDERS`
        /// and `METHOD=DELETEITEMS` for Q855's two deletes, and
        /// `bulkUpdate:<id>` as the worker delivers a row to the mover.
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

    /// The percent-decoded form fields of a posted body. A uuid's hex and
    /// hyphens encode to themselves, so only the list term's brackets are
    /// decoded here — `build_query_string` writes `IDLIST[]=` for each item of
    /// a `Field::List` (`crates/ferroan-http/src/query.rs` 334-348).
    fn form_fields(body: &str) -> Vec<(String, String)> {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| {
                (
                    name.replace("%5B", "[").replace("%5D", "]"),
                    value.to_owned(),
                )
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
        let worker = super::spawn(Arc::clone(&frame), inbox, mock_service(mock.clone()).await);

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
}
