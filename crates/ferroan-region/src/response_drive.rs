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
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Transfer/InventoryTransferModule.cs
//     (the InventoryAccepted arm 274-291, TaskInventoryAccepted 294-342 and
//      the InventoryDeclined/TaskInventoryDeclined arm 344-401 — the service
//      calls this worker runs and the order it runs them in; the accept arm
//      reads no service and the frame forwards it, so this worker never sees
//      it)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendBulkUpdateInventoryFolder 2693-2776 and SendInventoryItemCreateUpdate
//      2861-2920, the two deliveries the folder and item branches make)
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//     (MoveItems 487-514 and MoveFolder 368-375, the two moves, and the
//      caught-failure nulls of GetItem 536-561 and GetFolder 630-650)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's response worker for the frame's admitted accepts and declines
//! (Q665, P5.34): one task drains the queue the way the pin's packet handler
//! runs the module's decline and task-accept arms to completion, because the
//! frame thread does no I/O (D39). Each job reads the acceptor's trash folder
//! or the task accept's destination, reads the copy the session id names, moves
//! it — `MoveItems` plus a create-update for an item, `MoveFolder` plus a bulk
//! walk for a folder — and posts the answer back through
//! [`TerrainFrame::response_done`], which seats the move's packets on the
//! acceptor's viewer and the user decline's forward on the giver's. An
//! `InventoryAccepted` never queues: its arm (274-291) reads no inventory
//! service, so the frame forwards it at once.
//!
//! The decisions and the two encodings are the frame's
//! (`ferroan_scene::inventory_transfer`); this worker holds the service calls
//! and the order the pin makes them in, which `fixtures/give/cases.json`'s
//! `responses` array's `calls` records. The decline's trash read comes before
//! the session check (348 before 355), so a zero session with a missing trash
//! alerts `Trash folder not found`, not `Item or folder not found`; the task
//! accept's destination read comes before its session check (306 before 312),
//! and both return silently where the decline alerts. A refusal the service answers with
//! null is the pin's null: the connector catches its own request exceptions in
//! `GetItem` (536-561) and `GetFolder` (630-650) and answers null, so an
//! outage reads as a missing copy and the arm falls through or returns.
//!
//! The folder branch's bulk walk (`SendBulkUpdateInventoryFolder`, 2693-2776)
//! is [`ferroan_scene::iar::folder_packets`] over the collections this worker
//! prefetches, with the transaction the pin passes — the folder's own id
//! (384, 339) — and the folder's post-move parent. A collection the service
//! refuses stops the walk the way the pin's null dereference at 2738 stops it:
//! [`ResponseOutcome::Stopped`], no packet and no forward, the move the service
//! already took staying with the acceptor. The walk's two ceilings are
//! Ferroan's bounds on the same accumulation `region.give-walk-folders` and
//! `region.give-walk-items` bound for the give.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ferroan_diag::{Kind, REGION_RESPONSE_WALK_FOLDERS, REGION_RESPONSE_WALK_ITEMS, refuse};
use ferroan_scene::TerrainFrame;
use ferroan_scene::create_update::CreateUpdateItem;
use ferroan_scene::iar::{FolderContents, IarFolderContents, PushFolder, PushItem, folder_packets};
use ferroan_scene::inventory_transfer::{
    DIALOG_INVENTORY_DECLINED, DIALOG_TASK_INVENTORY_ACCEPTED, DIALOG_TASK_INVENTORY_DECLINED,
    FOLDER_TYPE_TRASH, ITEM_OR_FOLDER_NOT_FOUND, ResponseJob, ResponseOutcome, TRASH_NOT_FOUND,
};
use uuid::Uuid;

use crate::inventory::{InvFolder, InvItem, InventoryClient};

/// The most folders one response job's bulk walk reads
/// (`region.response-walk-folders`): the moved folder and its subtree, the
/// `GetFolderContent` reads `SendBulkUpdateInventoryFolderRecursive` (2738)
/// makes. The same value as the give's walk ceiling and `iar.walk-folders` —
/// the most folders one IAR load can place — so a legitimately held tree never
/// reaches it. One row in `docs/LIMITS.md`. [`folder_branch`] and [`walk_moved`]
/// take the ceilings as parameters, as `give_drive`'s `walk_copies` does, so a
/// test drives the refusal without serving sixty-five thousand rows; this is the
/// value the production path passes.
const MAX_WALK_FOLDERS: usize = 65_536;

/// The most item rows one response job's bulk walk collects
/// (`region.response-walk-items`): the rows the walk's packets accumulate
/// before the frame delivers them. The same value as the give's and
/// `iar.walk-items`. Injected in the test the same way [`MAX_WALK_FOLDERS`] is.
const MAX_WALK_ITEMS: usize = 65_536;

/// Spawn the one response worker. The inbox comes from
/// [`TerrainFrame::response_inbox`]. Shutdown aborts the task, as it aborts the
/// give worker: a decline in flight is abandoned the way the pin's handler
/// thread dies with the process.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: tokio::sync::mpsc::Receiver<ResponseJob>,
    inventory: InventoryClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(frame, inbox, inventory).await;
    })
}

async fn run(
    frame: Arc<TerrainFrame>,
    mut inbox: tokio::sync::mpsc::Receiver<ResponseJob>,
    inventory: InventoryClient,
) {
    while let Some(job) = inbox.recv().await {
        response_job(job, &frame, &inventory).await;
    }
}

/// One admitted decline or task accept: the service sequence, then the answer
/// posted back. The frame never posts an `InventoryAccepted` here — that arm
/// reads no service — so the fallback is unreachable and moves nothing.
async fn response_job(job: ResponseJob, frame: &TerrainFrame, inventory: &InventoryClient) {
    let outcome = match job.dialog {
        DIALOG_INVENTORY_DECLINED | DIALOG_TASK_INVENTORY_DECLINED => {
            decline(&job, inventory).await
        }
        DIALOG_TASK_INVENTORY_ACCEPTED => task_accept(&job, inventory).await,
        _ => ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        },
    };
    if let Err(error) = frame.response_done(job, outcome) {
        tracing::warn!("ferroan-region: the response outcome was not posted: {error}");
    }
}

/// The decline arm (344-401), shared by the user and the task decline: the
/// trash read, then the session check, then the move. The trash read comes
/// first (348), so a missing trash alerts [`TRASH_NOT_FOUND`] even when the
/// session id is zero; the zero session then alerts
/// [`ITEM_OR_FOLDER_NOT_FOUND`] (358). Either alert ends the arm — no move and
/// no forward, as the pin's `return` does.
async fn decline(job: &ResponseJob, inventory: &InventoryClient) -> ResponseOutcome {
    // 348: `GetFolderForType(agentID, FolderType.Trash)`. The connector does
    // not catch here — unlike `GetItem` and `GetFolder` beside it — but
    // Ferroan's client answers `Err` for a transport failure and the give
    // worker reads that as the null the connector's caught failures answer;
    // either way the arm alerts and returns (350-353). The divergence under an
    // outage is recorded in `docs/found/Q665.md`.
    let trash = match inventory
        .folder_for_type(job.actor, FOLDER_TYPE_TRASH)
        .await
    {
        Ok(Some(folder)) => folder,
        Ok(None) => return ResponseOutcome::Alert(TRASH_NOT_FOUND.to_owned()),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the trash-folder read failed for {}: {error}; the pin's connector rethrows here, so this alert is Ferroan's folding of the outage (docs/found/Q665.md)",
                job.actor
            );
            return ResponseOutcome::Alert(TRASH_NOT_FOUND.to_owned());
        }
    };
    // 355-359: the zero session id.
    if job.session.is_nil() {
        return ResponseOutcome::Alert(ITEM_OR_FOLDER_NOT_FOUND.to_owned());
    }
    move_copy(job.actor, job.session, trash.id, inventory).await
}

/// The task-accept arm (294-342): the destination read, then the session
/// check, then the move the decline shares. A missing destination returns
/// silently — the pin's "no where to put it" (308-309) — with no alert, and so
/// does a zero session (312-313); the frame has already refused a short bucket
/// and a zero destination at plan time (296-301).
async fn task_accept(job: &ResponseJob, inventory: &InventoryClient) -> ResponseOutcome {
    // 300-301: the frame planned a destination for every task-accept job, so
    // this is unreachable; nothing happens if it ever is not.
    let Some(destination) = job.destination else {
        return ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        };
    };
    // 306-309: `GetFolder(agentID, destinationFolderID)`. The connector catches
    // and answers null (630-650), so an outage reads as a missing folder.
    let found = match inventory.folder(job.actor, destination).await {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the destination-folder read failed for {}: {error}; the pin's connector answers null",
                destination
            );
            None
        }
    };
    if found.is_none() {
        return ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        };
    }
    // 312-313: the zero session id returns, silently.
    if job.session.is_nil() {
        return ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        };
    }
    move_copy(job.actor, job.session, destination, inventory).await
}

/// The move the decline and the task accept share (362-385 and 315-340): read
/// the copy the session id names, then move it into `destination` — the Trash
/// folder's id (348) or the task accept's bucket folder (300). The item branch
/// moves the item and sends its create-update (371, 325); the folder branch
/// moves the folder and sends the bulk walk (384, 339), which runs whether or
/// not the move happened. Both branches move only when the copy is not already
/// in `destination`, but the folder branch's walk is unconditional.
async fn move_copy(
    actor: Uuid,
    session: Uuid,
    destination: Uuid,
    inventory: &InventoryClient,
) -> ResponseOutcome {
    // 362/315: `GetItem(agentID, inventoryID)`. The connector catches and
    // answers null (536-561), so a transport failure reads as a missing item
    // and the arm falls to the folder branch, as the pin does.
    let item = match inventory.get_item(actor, session).await {
        Ok(item) => item,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the item read failed for {}: {error}; the pin's connector answers null",
                session
            );
            None
        }
    };
    if let Some(item) = item {
        item_branch(item, destination, inventory).await
    } else {
        folder_branch(
            actor,
            session,
            destination,
            inventory,
            MAX_WALK_FOLDERS,
            MAX_WALK_ITEMS,
        )
        .await
    }
}

/// The item branch (364-372 for the decline, 318-326 for the task accept): the
/// move and the create-update run only when the item is not already in the
/// destination. `MoveItems`' principal is the item's own owner (370, 324), and
/// the pin discards its answer.
async fn item_branch(
    item: InvItem,
    destination: Uuid,
    inventory: &InventoryClient,
) -> ResponseOutcome {
    if item.folder == destination {
        // Already in place: no move and no packet, and a user decline still
        // forwards (387), because the forward sits outside this branch.
        return ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        };
    }
    // 370/324: `MoveItems(item.Owner, [item])` with the item's folder set to
    // the destination. The pin discards the answer; a transport failure is the
    // connector's uncaught throw, which Ferroan logs and reads as the move the
    // service took anyway — `docs/found/Q665.md` records the divergence.
    if let Err(error) = inventory
        .move_items(item.owner, &[(item.id, destination)])
        .await
    {
        tracing::warn!(
            "ferroan-region: the move of item {} failed: {error}; the pin's connector rethrows here and sends nothing, so the update Ferroan sends is its own folding of the outage (docs/found/Q665.md)",
            item.id
        );
    }
    ResponseOutcome::Moved {
        // 371/325 send the reply with a literal zero callback id, as 635 and
        // 640 do on the copy road.
        create_update: Some(create_update_item(&item, destination, 0)),
        bulk: Vec::new(),
    }
}

/// The folder branch (375-385 for the decline, 329-340 for the task accept):
/// `GetFolder` answers null for a missing folder and the branch does nothing,
/// which a user decline still forwards. The move runs only when the parent
/// differs; the walk (384, 339) runs either way, with the folder's new parent
/// and the transaction the pin passes — the folder's own id.
async fn folder_branch(
    actor: Uuid,
    session: Uuid,
    destination: Uuid,
    inventory: &InventoryClient,
    max_folders: usize,
    max_items: usize,
) -> ResponseOutcome {
    // 377/331: `GetFolder(agentID, inventoryID)`. The connector catches and
    // answers null (630-650).
    let folder = match inventory.folder(actor, session).await {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the folder read failed for {}: {error}; the pin's connector answers null",
                session
            );
            None
        }
    };
    let Some(folder) = folder else {
        return ResponseOutcome::Moved {
            create_update: None,
            bulk: Vec::new(),
        };
    };
    let mut moved = folder;
    // 379-383/333-338: the move, only when the parent differs. `MoveFolder`'s
    // principal is the folder's own owner (371), and the pin discards its
    // answer; a transport failure is logged the way the item branch's is.
    if moved.parent_id != destination {
        moved.parent_id = destination;
        if let Err(error) = inventory.move_folder(&moved).await {
            tracing::warn!(
                "ferroan-region: the move of folder {} failed: {error}; the pin's connector rethrows here and sends nothing, so the walk Ferroan sends is its own folding of the outage (docs/found/Q665.md)",
                moved.id
            );
        }
    }
    // 384/339: `SendBulkUpdateInventory(folder, folder.ID)`.
    match walk_moved(actor, &moved, inventory, max_folders, max_items).await {
        Ok(bulk) => ResponseOutcome::Moved {
            create_update: None,
            bulk,
        },
        // The pin's null dereference at 2738 throws out of the module: the
        // packets and the forward are skipped, and the move the service already
        // took stays with the acceptor.
        Err(()) => ResponseOutcome::Stopped,
    }
}

/// `SendInventoryItemCreateUpdate`'s item (371, 325 for the reply a copy ends
/// with, and `Scene.Inventory.cs` 1777 for the one a create answers with, Q911):
/// the fields the packet reads off the moved `InventoryItemBase`
/// (`LLClientView.cs` 2879-2906), with the folder the move put it in.
/// Everything else is the stored item's, and the CRC the packet computes is
/// `create_update_packet`'s over these.
///
/// `callback_id` is the caller's: the two copy sites pass a literal zero
/// (`InventoryAccessModule.cs` 635 and 640), while a create passes the
/// packet's own id through unmasked (`Scene.Inventory.cs` 1777 into
/// `LLClientView.cs` 2863 into 2867, the id written at 2896) — a viewer that
/// sent none waits on an
/// answer it can never match, which is the pin's rule and not a defect this
/// worker corrects. Both roads reach the two-argument overload, which stamps
/// `AgentData.TransactionID` with `UUID.Zero` (2863, read at 2878), and
/// `create_update_packet` writes that as nil.
pub(crate) fn create_update_item(
    item: &InvItem,
    folder: Uuid,
    callback_id: u32,
) -> CreateUpdateItem {
    CreateUpdateItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder,
        // `Item.CreatorIdAsUuid` (`InventoryItemBase.cs` 95-106): the creator
        // text parsed as the pin's `UUID.TryParse` accepts it, which
        // `ferroan_scene::omv_uuid` is.
        creator_id: ferroan_scene::omv_uuid(&item.creator_id),
        owner_id: item.owner,
        group_id: item.group_id,
        group_owned: item.group_owned,
        base_mask: item.base_permissions,
        owner_mask: item.current_permissions,
        group_mask: item.group_permissions,
        everyone_mask: item.everyone_permissions,
        next_owner_mask: item.next_permissions,
        asset_type: item.asset_type as i8,
        inv_type: item.inv_type as i8,
        flags: item.flags,
        sale_type: item.sale_type as u8,
        sale_price: item.sale_price,
        name: item.name.clone(),
        description: item.description.clone(),
        creation_date: item.creation_date,
        callback_id,
    }
}

/// The walk `SendBulkUpdateInventoryFolder` makes of a moved folder (Q665,
/// `LLClientView.cs` 2693-2776), over the collections read through the service
/// into the acceptor's inventory. The pin's walk reads
/// `GetFolderContent(m_agentId, folder.ID)` per folder as it goes; this reads
/// the same collections up front in the same order — depth-first, the walk's
/// own stack order — because [`folder_packets`] is synchronous and the service
/// is not, and the packets do not depend on the read order. A cycle closes
/// where the pin's recursion stack-overflows. `Err` is the stop: a refused
/// collection is the pin's null dereference at 2738, and the ceilings are
/// Ferroan's bounds on the same accumulation.
///
/// The transaction is the folder's own id (384, 339 pass `folder.ID`), not a
/// drawn one, and the root block carries the folder's post-move parent — the
/// move mutated it before the walk ran.
async fn walk_moved(
    actor: Uuid,
    folder: &InvFolder,
    inventory: &InventoryClient,
    max_folders: usize,
    max_items: usize,
) -> Result<Vec<ferroan_protocol::msgs::BulkUpdateInventory>, ()> {
    let transaction = folder.id;
    let mut tree: HashMap<Uuid, FolderContents> = HashMap::new();
    let mut visited: HashSet<Uuid> = HashSet::new();
    let mut items_total = 0usize;
    let mut stack = vec![folder.id];
    while let Some(id) = stack.pop() {
        if !visited.insert(id) {
            continue;
        }
        if visited.len() > max_folders {
            refuse(
                REGION_RESPONSE_WALK_FOLDERS,
                Kind::Hard,
                max_folders as u64,
                visited.len() as u64,
                "response",
            );
            return Err(());
        }
        let (folders, items) = match inventory.folder_content(actor, id).await {
            Ok(Some((folders, items))) => (folders, items),
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: the inventory service refused the content of the moved folder {id}; the walk stops as the pin's null dereference stops it"
                );
                return Err(());
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the inventory service failed for the content of the moved folder {id}: {error}; the connector's empty collection stands"
                );
                (Vec::new(), Vec::new())
            }
        };
        items_total = items_total.saturating_add(items.len());
        if items_total > max_items {
            refuse(
                REGION_RESPONSE_WALK_ITEMS,
                Kind::Hard,
                max_items as u64,
                items_total as u64,
                "response",
            );
            return Err(());
        }
        tree.insert(
            id,
            FolderContents {
                items: items.iter().map(push_item).collect(),
                folders: folders.iter().map(push_folder).collect(),
            },
        );
        // The pending bound, as the give's walk carries: the stack is an
        // outside-derived size and every visited folder can queue up to
        // `inventory.content-rows` children, so the queue is charged against
        // the ceiling before a push past it.
        for sub in folders.iter().rev() {
            if stack.len() >= max_folders {
                refuse(
                    REGION_RESPONSE_WALK_FOLDERS,
                    Kind::Hard,
                    max_folders as u64,
                    (stack.len() + 1) as u64,
                    "response",
                );
                return Err(());
            }
            stack.push(sub.id);
        }
    }
    let root = PushFolder {
        id: folder.id,
        parent: folder.parent_id,
        // `GenerateBulkUpdateFolderDataBlock`'s `(sbyte)folder.Type` (2789).
        type_: folder.type_code as i8,
        name: folder.name.clone(),
    };
    Ok(folder_packets(
        actor,
        &root,
        &mut ResponseTree(tree),
        transaction,
    ))
}

/// The pre-fetched collections behind the walk's synchronous read, one read
/// per folder as the give's `CopyTree` serves it.
struct ResponseTree(HashMap<Uuid, FolderContents>);

impl IarFolderContents for ResponseTree {
    fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
        match self.0.remove(&folder) {
            Some(contents) => contents,
            None => {
                // Every folder the fetch covered reads once, so a second read
                // is either a cycle closing (the fetch stopped it) or a read
                // outside the fetched set, a worker bug. Either way the walk
                // continues with the empty collection rather than panicking.
                tracing::warn!(
                    "ferroan-region: the response walk read folder {folder}, which the fetch did not cover"
                );
                FolderContents::default()
            }
        }
    }
}

/// `GenerateBulkUpdateFolderDataBlock`'s reading of a stored folder
/// (`LLClientView.cs` 2783-2797), as the walk carries it.
fn push_folder(folder: &InvFolder) -> PushFolder {
    PushFolder {
        id: folder.id,
        parent: folder.parent_id,
        // `(sbyte)folder.Type` (2789).
        type_: folder.type_code as i8,
        name: folder.name.clone(),
    }
}

/// `GenerateBulkUpdateItemDataBlock`'s reading of a stored item
/// (`LLClientView.cs` 2804-2841), as the walk carries it. The creator id is
/// the pin's `CreatorIdAsUuid`, as [`create_update_item`]'s is.
fn push_item(item: &InvItem) -> PushItem {
    PushItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        creator_id: ferroan_scene::omv_uuid(&item.creator_id),
        owner_id: item.owner,
        group_id: item.group_id,
        group_owned: item.group_owned,
        base_mask: item.base_permissions,
        owner_mask: item.current_permissions,
        group_mask: item.group_permissions,
        everyone_mask: item.everyone_permissions,
        next_owner_mask: item.next_permissions,
        asset_type: item.asset_type as i8,
        inv_type: item.inv_type as i8,
        flags: item.flags,
        sale_type: item.sale_type as u8,
        sale_price: item.sale_price,
        name: item.name.clone(),
        description: item.description.clone(),
        creation_date: item.creation_date,
        // Only the 267 writer reads the callback id; a bulk-update block has
        // none to carry (Q911).
        callback_id: 0,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use base64::Engine as _;
    use ferroan_scene::inventory_transfer::{
        DIALOG_INVENTORY_DECLINED, DIALOG_TASK_INVENTORY_ACCEPTED, DIALOG_TASK_INVENTORY_DECLINED,
        ITEM_OR_FOLDER_NOT_FOUND, ResponseJob, ResponseOutcome, TRASH_NOT_FOUND,
    };
    use uuid::Uuid;

    use super::{
        InventoryClient, MAX_WALK_FOLDERS, MAX_WALK_ITEMS, REGION_RESPONSE_WALK_FOLDERS,
        REGION_RESPONSE_WALK_ITEMS, TerrainFrame, decline, folder_branch, response_job,
        task_accept,
    };

    /// The acceptor — the offer's recipient, whose inventory holds the copy.
    const ACTOR: Uuid = Uuid::from_u128(2);
    /// The offer's giver, the forward's address.
    const GIVER: Uuid = Uuid::from_u128(1);
    /// The copy the session id names, when it is an item.
    const COPY_ITEM: Uuid = Uuid::from_u128(0x40);
    /// A folder copy the session id names.
    const COPY_FOLDER: Uuid = Uuid::from_u128(0x665_0080);
    /// The Trash folder the decline reads (348).
    const TRASH: Uuid = Uuid::from_u128(0x14);
    /// The task accept's destination folder (300).
    const DEST: Uuid = Uuid::from_u128(0x665_0090);
    /// The folder the item copy sits in before the move.
    const OBJECT_FOLDER: Uuid = Uuid::from_u128(0x10);
    const ASSET: Uuid = Uuid::from_u128(0x41);
    const CREATOR: Uuid = Uuid::from_u128(4);
    /// An owner neither the actor nor the giver: the move's principal is the
    /// copy's own owner (370, 371), so a worker that moved under the actor or
    /// the giver instead reads back wrong here.
    const OWNER: Uuid = Uuid::from_u128(9);
    /// `Mask.AllEffective`, the fixture's `FullPerm`.
    const FULL: u32 = 0x0009_e000;
    /// The fixture's `ItemNext` default: `Mask.Move | Mask.Transfer`.
    const NEXT: u32 = 0x0008_2000;

    /// One mock inventory service. Every request body is recorded in order and
    /// every reply is a string the test chose, so the assertion is on the order
    /// the worker made the calls and on what it posted back.
    #[derive(Clone)]
    struct MockResponse {
        /// The `GETFOLDERFORTYPE` answer (the trash); `None` answers
        /// `RESULT False`, the refusal the connector folds into the null the
        /// arm alerts on (350-353).
        trash: Arc<Mutex<Option<String>>>,
        /// The status that answer carries: `200` on the refusal and the found
        /// roads, and `500` in the test that drives the transport failure —
        /// the decline's one read whose failure the pin's connector does not
        /// catch (348, `docs/found/Q665.md`'s outage entry).
        trash_status: Arc<Mutex<u16>>,
        /// The `GETITEM` answers by item id; an id the map lacks answers
        /// `RESULT False`, the connector's null (536-561).
        items: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The status `GETITEM` carries: `200` on the served and the refused
        /// roads, and `500` in the test that drives the transport failure the
        /// connector catches and folds into the missing item — the copy read's
        /// `Err` arm, whose log line and fall to the folder branch the test
        /// pins from outside.
        item_status: Arc<Mutex<u16>>,
        /// The `GETFOLDER` answers by folder id; an id the map lacks answers
        /// `RESULT False`, the null the connector folds a refusal into
        /// (630-650).
        folders: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The status `GETFOLDER` carries: `200` on the served and the refused
        /// roads, and `500` in the tests that drive the transport failure the
        /// connector catches and folds into the missing folder — the task
        /// accept's destination read and the folder branch's copy read, whose
        /// `Err` arms log the fold and answer the null road's silence.
        folder_status: Arc<Mutex<u16>>,
        /// The `GETFOLDERCONTENT` answers by folder id; an id the map lacks
        /// answers the empty collection.
        contents: Arc<Mutex<HashMap<Uuid, String>>>,
        /// Folder ids whose `GETFOLDERCONTENT` answers `RESULT False` — the
        /// refusal the pin's null dereference at 2738 throws on.
        refused: Arc<Mutex<Vec<Uuid>>>,
        /// The status `GETFOLDERCONTENT` carries: `200` on the served, empty
        /// and refused roads, and `500` in the test that drives the transport
        /// failure the connector's empty collection stands in for — the walk's
        /// `Err` road, beside the refusal's `Ok(None)` stop.
        content_status: Arc<Mutex<u16>>,
        /// The status `MOVEITEMS` and `MOVEFOLDER` carry: `200` with the
        /// answer the pin discards, and `500` in the test that drives the
        /// transport failure the pin's connector rethrows and Ferroan logs.
        move_status: Arc<Mutex<u16>>,
        recorded: Arc<Mutex<Vec<String>>>,
    }

    impl MockResponse {
        fn new() -> Self {
            Self {
                trash: Arc::new(Mutex::new(None)),
                trash_status: Arc::new(Mutex::new(200)),
                items: Arc::new(Mutex::new(HashMap::new())),
                item_status: Arc::new(Mutex::new(200)),
                folders: Arc::new(Mutex::new(HashMap::new())),
                folder_status: Arc::new(Mutex::new(200)),
                contents: Arc::new(Mutex::new(HashMap::new())),
                refused: Arc::new(Mutex::new(Vec::new())),
                content_status: Arc::new(Mutex::new(200)),
                move_status: Arc::new(Mutex::new(200)),
                recorded: Arc::new(Mutex::new(Vec::new())),
            }
        }
        fn methods(&self) -> Vec<String> {
            lock(&self.recorded)
                .iter()
                .filter_map(|body| body.split('&').next().map(str::to_owned))
                .collect()
        }
        fn body(&self, method: &str) -> String {
            lock(&self.recorded)
                .iter()
                .find(|body| body.contains(&format!("METHOD={method}")))
                .cloned()
                .unwrap_or_default()
        }
    }

    fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        cell.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// The lines a capturing subscriber wrote, as `terrain_save.rs`'s and the
    /// scene frame's log tests read them. The decline's two trash roads answer
    /// the same alert and make the same calls, so the worker's own log line is
    /// the only thing that tells them apart from outside.
    #[derive(Clone)]
    struct CapturedLines(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// Install a capturing subscriber as this thread's default and hand back
    /// its buffer with the guard that keeps it installed. The runtime is
    /// current-thread, so the awaited call is polled on this thread and its
    /// events reach this subscriber; a global install would be process-wide
    /// state shared with every other test in the binary, and one subscriber
    /// per process is all there is.
    fn capture() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        (
            Arc::clone(&lines),
            ferroan_testkit::log_capture::set_default(subscriber),
        )
    }

    fn captured(lines: &Arc<Mutex<Vec<u8>>>) -> String {
        String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    fn form_field(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    /// One item row — a `GETITEM` answer's `item` map. The owner is `OWNER`,
    /// not the actor, so the move's principal reads back as the copy's own.
    fn item_row(id: Uuid, folder: Uuid) -> String {
        owned_item_row(id, folder, OWNER)
    }

    /// The same row under an explicit owner: the fixture-driven tests seed the
    /// copy under the fixture's own acceptor.
    fn owned_item_row(id: Uuid, folder: Uuid, owner: Uuid) -> String {
        format!(
            "<AssetID>{ASSET}</AssetID><AssetType>6</AssetType><BasePermissions>{FULL}</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{CREATOR}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{FULL}</CurrentPermissions><Description>a description</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>0</Flags><Folder>{folder}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{id}</ID><InvType>6</InvType><Name>Copy</Name><NextPermissions>{NEXT}</NextPermissions><Owner>{owner}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType>"
        )
    }

    fn item_reply(id: Uuid, folder: Uuid) -> String {
        owned_item_reply(id, folder, OWNER)
    }

    /// The same answer under an explicit owner.
    fn owned_item_reply(id: Uuid, folder: Uuid, owner: Uuid) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{}</item></ServerResponse>"#,
            owned_item_row(id, folder, owner)
        )
    }

    /// The `GETITEM` row the fixture-driven create-update test seeds: the same
    /// shape as [`owned_item_row`] but under the oracle's own source asset and
    /// creator ([`SOURCE_ASSET`], [`CREATOR_ID`]), which carry the rig's middle
    /// segment and so equal the recording's `createUpdates` ids. The owner is
    /// the fixture's acceptor, as the recording's move principal is.
    fn fixture_item_row(id: Uuid, folder: Uuid, owner: Uuid) -> String {
        format!(
            "<AssetID>{SOURCE_ASSET}</AssetID><AssetType>6</AssetType><BasePermissions>{FULL}</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{CREATOR_ID}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{FULL}</CurrentPermissions><Description>a description</Description><EveryOnePermissions>0</EveryOnePermissions><Flags>0</Flags><Folder>{folder}</Folder><GroupID>00000000-0000-0000-0000-000000000000</GroupID><GroupOwned>False</GroupOwned><GroupPermissions>0</GroupPermissions><ID>{id}</ID><InvType>6</InvType><Name>Copy</Name><NextPermissions>{NEXT}</NextPermissions><Owner>{owner}</Owner><SalePrice>0</SalePrice><SaleType>0</SaleType>"
        )
    }

    fn fixture_item_reply(id: Uuid, folder: Uuid, owner: Uuid) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{}</item></ServerResponse>"#,
            fixture_item_row(id, folder, owner)
        )
    }

    /// The same row under an explicit owner and name: the fixture-driven tests
    /// seed the copy folder as the fixture seeded it.
    fn owned_folder_row(id: Uuid, parent: Uuid, type_code: i32, owner: Uuid) -> String {
        format!(
            "<ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>1</Version><Name>Copy Folder</Name><Owner>{owner}</Owner><ID>{id}</ID>"
        )
    }

    fn getfolder_reply(id: Uuid, parent: Uuid, type_code: i32) -> String {
        owned_folder_reply(id, parent, type_code, OWNER)
    }

    /// The same answer under an explicit owner.
    fn owned_folder_reply(id: Uuid, parent: Uuid, type_code: i32, owner: Uuid) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List">{}</folder></ServerResponse>"#,
            owned_folder_row(id, parent, type_code, owner)
        )
    }

    fn content_reply(items: &[String]) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><FOLDERS type="List"></FOLDERS><ITEMS type="List">{}</ITEMS></ServerResponse>"#,
            items
                .iter()
                .enumerate()
                .map(|(index, row)| format!(r#"<item_{index} type="List">{row}</item_{index}>"#))
                .collect::<Vec<_>>()
                .join("")
        )
    }

    fn empty_content() -> String {
        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><FOLDERS type="List"></FOLDERS><ITEMS type="List"></ITEMS></ServerResponse>"#.to_owned()
    }

    /// A `GETFOLDERCONTENT` answer carrying both collections, in the reply's own
    /// order, as `give_drive`'s `content_reply` writes it: the `folder_i` and
    /// `item_i` keys the connector ignores, the map values it reads.
    fn tree_content(folders: &[String], items: &[String]) -> String {
        let mut out = String::from(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><FOLDERS type="List">"#,
        );
        for (index, row) in folders.iter().enumerate() {
            out.push_str(&format!(
                r#"<folder_{index} type="List">{row}</folder_{index}>"#
            ));
        }
        out.push_str(r#"</FOLDERS><ITEMS type="List">"#);
        for (index, row) in items.iter().enumerate() {
            out.push_str(&format!(
                r#"<item_{index} type="List">{row}</item_{index}>"#
            ));
        }
        out.push_str("</ITEMS></ServerResponse>");
        out
    }

    /// A stored folder row under an explicit name and type, for the walk's child
    /// block: [`owned_folder_row`] fixes the name at `Copy Folder`.
    fn named_folder_row(id: Uuid, parent: Uuid, type_code: i32, name: &str, owner: Uuid) -> String {
        format!(
            "<ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>1</Version><Name>{name}</Name><Owner>{owner}</Owner><ID>{id}</ID>"
        )
    }

    // Q665 check 7: the rich row's values, each distinct from every other field
    // `create_update_item` and `push_item` map. The recording's own seed cannot
    // show a swap — its base and owner masks are the one `FullPerm` and its
    // everyone, group and flags masks are all zero — so the rich row carries a
    // distinct value in every field, the way `give_drive`'s walk test does.
    const RICH_ASSET: Uuid = Uuid::from_u128(0xb1);
    const RICH_CREATOR: Uuid = Uuid::from_u128(0xc4);
    const RICH_GROUP: Uuid = Uuid::from_u128(0xc5);
    const RICH_FOLDER: Uuid = Uuid::from_u128(0xc6);
    const RICH_BASE: u32 = 0x0000_0001;
    const RICH_CURRENT: u32 = 0x0000_0002;
    const RICH_NEXT: u32 = 0x0000_0004;
    const RICH_EVERYONE: u32 = 0x0000_0008;
    const RICH_GROUP_MASK: u32 = 0x0000_0010;
    /// `0x0021_00ff`, a bit outside the pin's `0x2000ff` wire mask
    /// (`LLClientView.cs` 2821), so the walk's block reads back masked and the
    /// create-update's raw struct reads back unmasked.
    const RICH_FLAGS: u32 = 0x0021_00ff;
    const RICH_SALE_TYPE: i32 = 2;
    const RICH_SALE_PRICE: i32 = 137;
    const RICH_CREATION: i32 = 1_600_000_000;
    /// The rich copy's item id, distinct from [`COPY_ITEM`].
    const RICH_ITEM: Uuid = Uuid::from_u128(0x71);

    /// The rich `GETITEM` row: every field [`create_update_item`] and
    /// [`push_item`] map carries a distinct value, the asset type 6 and the
    /// inventory type 8 apart, `GroupOwned` true and the group id set, so a
    /// swapped mask pair, a dropped sale field, a mis-read creator or an unmasked
    /// flags write reads back wrong.
    fn item_row_rich(id: Uuid, owner: Uuid) -> String {
        format!(
            "<AssetID>{RICH_ASSET}</AssetID><AssetType>6</AssetType><BasePermissions>{RICH_BASE}</BasePermissions><CreationDate>{RICH_CREATION}</CreationDate><CreatorId>{RICH_CREATOR}</CreatorId><CreatorData></CreatorData><CurrentPermissions>{RICH_CURRENT}</CurrentPermissions><Description>a rich description</Description><EveryOnePermissions>{RICH_EVERYONE}</EveryOnePermissions><Flags>{RICH_FLAGS}</Flags><Folder>{RICH_FOLDER}</Folder><GroupID>{RICH_GROUP}</GroupID><GroupOwned>True</GroupOwned><GroupPermissions>{RICH_GROUP_MASK}</GroupPermissions><ID>{id}</ID><InvType>8</InvType><Name>RichItem</Name><NextPermissions>{RICH_NEXT}</NextPermissions><Owner>{owner}</Owner><SalePrice>{RICH_SALE_PRICE}</SalePrice><SaleType>{RICH_SALE_TYPE}</SaleType>"
        )
    }

    fn item_reply_rich(id: Uuid, owner: Uuid) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{}</item></ServerResponse>"#,
            item_row_rich(id, owner)
        )
    }

    /// One refusal counter's value from a metrics snapshot, as `give_drive`'s
    /// ceiling tests read it.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The walk's ceiling tests read the process-global refusal counters and
    /// must not interleave, as `give_drive`'s do.
    static WALK_METRICS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn mock_service(mock: MockResponse) -> (String, InventoryClient) {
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
                    // The status the `GETFOLDERFORTYPE` test asked for: 200 on
                    // the refusal and the found roads, and 500 on the outage
                    // road, which no body can drive — the XML reader folds a
                    // bad document into the empty map `check_return` reads as
                    // false, so an unparseable answer takes the null road too.
                    let status;
                    let reply = if body.contains("METHOD=GETITEM") {
                        status = axum::http::StatusCode::from_u16(*lock(&mock.item_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let id = form_uuid(&body, "ID");
                        lock(&mock.items)
                            .get(&id)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false))
                    } else if body.contains("METHOD=GETFOLDERFORTYPE") {
                        status = axum::http::StatusCode::from_u16(*lock(&mock.trash_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        lock(&mock.trash)
                            .clone()
                            .unwrap_or_else(|| result_reply(false))
                    } else if body.contains("METHOD=GETFOLDERCONTENT") {
                        status = axum::http::StatusCode::from_u16(*lock(&mock.content_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let folder = form_uuid(&body, "FOLDER");
                        if lock(&mock.refused).contains(&folder) {
                            result_reply(false)
                        } else {
                            lock(&mock.contents)
                                .get(&folder)
                                .cloned()
                                .unwrap_or_else(empty_content)
                        }
                    } else if body.contains("METHOD=GETFOLDER&") {
                        status = axum::http::StatusCode::from_u16(*lock(&mock.folder_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        let folder = form_uuid(&body, "ID");
                        lock(&mock.folders)
                            .get(&folder)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false))
                    } else {
                        // MOVEITEMS, MOVEFOLDER and anything else: the pin
                        // discards the answer, so this is always true — unless
                        // the move_status knob asks for the outage the
                        // connector rethrows and Ferroan logs.
                        status = axum::http::StatusCode::from_u16(*lock(&mock.move_status))
                            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        result_reply(true)
                    };
                    (status, reply)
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
        let client = InventoryClient::new(&base, http).unwrap();
        (base, client)
    }

    fn form_uuid(body: &str, key: &str) -> Uuid {
        Uuid::parse_str(&form_field(body, key))
            .unwrap_or_else(|_| panic!("the recorded {key} is a uuid: {body}"))
    }

    fn job(dialog: u8, session: Uuid, destination: Option<Uuid>) -> ResponseJob {
        ResponseJob {
            actor: ACTOR,
            giver: GIVER,
            dialog,
            session,
            destination,
            forward: None,
        }
    }

    // Q665: the fixture's own ids, which the fixture-driven tests serve under
    // (`tools/give-oracle/Program.cs` 309-311 and the rig's fixed agents at
    // 52-55). They carry the middle segment the rig's ids carry, which the
    // module-local constants above do not.
    const RECIPIENT_ID: &str = "00000000-0000-4000-8000-000000000002";
    const SENDER_ID: &str = "00000000-0000-4000-8000-000000000001";
    const OTHER_ID: &str = "00000000-0000-4000-8000-000000000003";
    const COPY_ID: &str = "00000000-0000-4000-8000-0000000000a0";
    const TRASH_ID: &str = "00000000-0000-4000-8000-0000000000a1";
    const DEST_ID: &str = "00000000-0000-4000-8000-0000000000a2";
    // The oracle's own source asset and creator (`tools/give-oracle/Program.cs`
    // 55, 57), with the rig's middle segment. The recording's `createUpdates`
    // carries these two ids, and the module-local `ASSET` and `CREATOR` above
    // drop the middle segment, so the fixture-driven create-update comparison
    // seeds the row under these instead.
    const SOURCE_ASSET: &str = "00000000-0000-4000-8000-000000000041";
    const CREATOR_ID: &str = "00000000-0000-4000-8000-000000000004";

    fn fixture_uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's uuid {text}: {error}"))
    }

    /// One recorded response case, read back out of the fixture the response
    /// recording carries — `fixtures/give/cases.json`'s `responses` section —
    /// as `give_drive`'s `recorded_case` reads the offer's.
    fn recorded_response_case(name: &str) -> serde_json::Value {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/give/cases.json"))
                .expect("the give fixture parses");
        fixture["responses"]
            .as_array()
            .expect("the fixture carries a responses array")
            .iter()
            .find(|case| case["input"]["name"].as_str() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("the fixture carries no response case named {name}"))
    }

    /// The recording's own `calls` array for one case, narrowed to the service
    /// methods the response worker makes and mapped to the mock's wire names.
    /// The viewer's own sends — the recording's `agentAlert`, `createUpdate`,
    /// `recipientMessage` and `transferSend` — end the comparison: they answer
    /// through the frame, not the mock service. The walk's viewer-side
    /// recordings (`bulkUpdate`, `bulkUpdateFolder`) sit *between* service
    /// calls — the walk's own content read follows them — so they are skipped
    /// rather than ending it. A name outside both sets fails the test rather
    /// than slipping past the comparison.
    fn recorded_response_calls(case: &serde_json::Value) -> Vec<String> {
        let name = case["input"]["name"]
            .as_str()
            .expect("the case names itself");
        let calls = case["expected"]["calls"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: the case carries no calls"));
        let mut out = Vec::new();
        for call in calls {
            let call = call
                .as_str()
                .unwrap_or_else(|| panic!("{name}: a recorded call is not text"));
            let method = match call {
                "getItem" => "METHOD=GETITEM",
                "getFolder" => "METHOD=GETFOLDER",
                "getFolderContent" => "METHOD=GETFOLDERCONTENT",
                "moveItems" => "METHOD=MOVEITEMS",
                "moveFolder" => "METHOD=MOVEFOLDER",
                other if other.starts_with("folderForType:") => "METHOD=GETFOLDERFORTYPE",
                "bulkUpdate" | "bulkUpdateFolder" => continue,
                // The viewer's own sends end the service-call comparison.
                "agentAlert" | "createUpdate" | "recipientMessage" | "transferSend" => break,
                unknown => panic!(
                    "{name}: the recording carries the call {unknown}, which is neither a service method nor the viewer's own send"
                ),
            };
            out.push(method.to_owned());
        }
        out
    }

    /// The folder type codes the case's recorded `folderForType:<code>` calls
    /// name — the pin's own numbers, read out of the recording rather than
    /// written as literals beside this test. The mock answers
    /// `GETFOLDERFORTYPE` without reading the request's `TYPE` field and
    /// `methods()` compares method names only, so without this the recorded
    /// comparison cannot tell a decline that asked for the Trash from one
    /// that asked for any other folder type; each recorded decline test
    /// asserts the worker's request carries these codes.
    fn recorded_folder_type_codes(case: &serde_json::Value) -> Vec<String> {
        case["expected"]["calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|call| call.as_str())
            .filter_map(|call| call.strip_prefix("folderForType:"))
            .map(str::to_owned)
            .collect()
    }

    /// One recorded move, parsed: the kind, then the ids the mock's request
    /// body must carry — the principal, the moved id and the destination for an
    /// item; the id, the new parent and the owner for a folder.
    fn recorded_move(case: &serde_json::Value, index: usize) -> (String, Vec<Uuid>) {
        let name = case["input"]["name"]
            .as_str()
            .expect("the case names itself");
        let text = case["expected"]["moved"]
            .as_array()
            .and_then(|moves| moves.get(index))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("{name}: the case carries no move {index}"));
        let mut parts = text.split(':');
        let kind = parts.next().unwrap_or_default().to_owned();
        let ids = parts.map(fixture_uuid).collect::<Vec<_>>();
        (kind, ids)
    }

    /// The job the fixture's own acceptor and giver post: the recording's ids,
    /// not the module-local constants.
    fn fixture_job(dialog: u8, session: Uuid, destination: Option<Uuid>) -> ResponseJob {
        ResponseJob {
            actor: fixture_uuid(RECIPIENT_ID),
            giver: fixture_uuid(SENDER_ID),
            dialog,
            session,
            destination,
            forward: None,
        }
    }

    /// A plain decline of an item: read the trash, read the copy, move it under
    /// the item's own owner (370), and send its create-update with the folder
    /// the move put it in (371).
    #[tokio::test]
    async fn a_decline_of_an_item_moves_it_to_the_trash_and_sends_the_update() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_ITEM, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=MOVEITEMS"
            ],
            "the pin's order: the trash, the copy, the move"
        );
        let moved = mock.body("MOVEITEMS");
        assert!(
            moved.contains(&format!("PRINCIPAL={OWNER}")),
            "the move's principal is the item's own owner (370): {moved}"
        );
        assert!(
            moved.contains(&format!("DESTLIST%5B%5D={TRASH}"))
                || moved.contains(&format!("DESTLIST[]={TRASH}")),
            "the item moves under the trash: {moved}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved item answers a create-update");
        };
        assert!(bulk.is_empty(), "the item branch sends no bulk walk");
        let item = create_update.expect("the item branch sends a create-update");
        assert_eq!(item.item_id, COPY_ITEM);
        assert_eq!(item.folder, TRASH, "the update carries the new folder");
        assert_eq!(item.owner_id, OWNER);
        assert_eq!(item.asset_id, ASSET);
    }

    /// The trash read comes before the session check (348 before 355), so a
    /// zero session with a missing trash alerts `Trash folder not found`, not
    /// `Item or folder not found`, and reads nothing else.
    #[tokio::test]
    async fn a_decline_reads_the_trash_before_the_session_id() {
        let mock = MockResponse::new();
        // No trash: the GETFOLDERFORTYPE answers RESULT False.
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, Uuid::nil(), None), &client).await;
        assert_eq!(mock.methods(), ["METHOD=GETFOLDERFORTYPE"]);
        assert!(
            matches!(&outcome, ResponseOutcome::Alert(text) if text == TRASH_NOT_FOUND),
            "the missing trash is the first alert: {outcome:?}"
        );
    }

    /// The missing trash is the connector's null and not an outage. The
    /// service's `RESULT False` answer folds into `Ok(None)` — `check_return`
    /// reads a refusal as the refusal it is — and the arm alerts on that road
    /// (350-353) with nothing logged. The outage test below asserts the line
    /// this one asserts is absent, so neither arm passes for the other's road;
    /// the session id is a real one here because the read comes first and the
    /// order test above already drives the zero session.
    #[tokio::test]
    async fn a_missing_trash_alerts_on_the_caught_null_road_and_logs_no_outage() {
        let mock = MockResponse::new();
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_ITEM, None), &client).await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDERFORTYPE"],
            "the null ends the arm before the copy read"
        );
        assert!(
            matches!(&outcome, ResponseOutcome::Alert(text) if text == TRASH_NOT_FOUND),
            "the caught null is the alert the pin raises at 351: {outcome:?}"
        );
        let out = captured(&lines);
        assert!(
            !out.contains("the trash-folder read failed"),
            "a refused read is not a failed one, so the arm logs no outage; what it logged was: {out}"
        );
    }

    /// The trash read is the decline's one read whose transport failure the
    /// pin's connector does not catch: 348 reaches `MakeRequest` bare, unlike
    /// `GetItem` (536-561) and `GetFolder` (630-650) beside it, so at the pin
    /// an outage throws out of the module and the acceptor is told nothing,
    /// while Ferroan's client answers `Err` and the arm folds it into the same
    /// alert on its own logged road (`docs/found/Q665.md`'s outage entry). A
    /// 500 drives that arm; an unparseable body does not, because the XML
    /// reader folds a bad document into the empty map `check_return` reads as
    /// false and the arm takes the null road above. The logged line's wording
    /// is pinned too: it names the pin's rethrow on this read and never claims
    /// the null answer the caught reads beside it answer.
    #[tokio::test]
    async fn an_out_during_the_trash_read_alerts_on_the_logged_outage_road() {
        let mock = MockResponse::new();
        *lock(&mock.trash_status) = 500;
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_ITEM, None), &client).await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDERFORTYPE"],
            "the outage ends the arm before the copy read"
        );
        assert!(
            matches!(&outcome, ResponseOutcome::Alert(text) if text == TRASH_NOT_FOUND),
            "the arm folds the outage into the missing trash's alert: {outcome:?}"
        );
        let out = captured(&lines);
        assert!(
            out.contains("the trash-folder read failed"),
            "the outage road logs the failure the pin's throw leaves nobody to log: {out}"
        );
        assert!(
            out.contains(&ACTOR.to_string()),
            "the line names the acceptor whose read failed: {out}"
        );
        assert!(
            out.contains("the pin's connector rethrows here"),
            "the line names the pin's truth for this read - the connector catches nothing here, so the outage throws out of the pin's module and the alert is Ferroan's folding: {out}"
        );
        assert!(
            !out.contains("answers null"),
            "the pin's connector does not catch this read, so the logged line must never claim it answers null: {out}"
        );
    }

    /// A zero session with a trash present alerts `Item or folder not found`
    /// (358) and moves nothing.
    #[tokio::test]
    async fn a_decline_with_a_zero_session_alerts_after_the_trash_read() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, Uuid::nil(), None), &client).await;
        assert_eq!(mock.methods(), ["METHOD=GETFOLDERFORTYPE"]);
        assert!(
            matches!(&outcome, ResponseOutcome::Alert(text) if text == ITEM_OR_FOLDER_NOT_FOUND),
            "the zero session is the second alert: {outcome:?}"
        );
    }

    /// An item already in the trash moves nothing and sends nothing (364's test
    /// fails), and a user decline still forwards — the frame's decision, from
    /// the job's forward, which this worker does not touch.
    #[tokio::test]
    async fn a_decline_of_an_item_already_in_the_trash_moves_nothing() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, TRASH));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_ITEM, None), &client).await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDERFORTYPE", "METHOD=GETITEM"],
            "no move for an item already in the trash"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("nothing moved");
        };
        assert!(create_update.is_none() && bulk.is_empty());
    }

    /// A folder decline: the item read misses, the folder read finds it, the
    /// folder moves under its own owner (371), and the bulk walk runs with the
    /// folder's own id as the transaction (384).
    #[tokio::test]
    async fn a_decline_of_a_folder_moves_it_and_walks_it() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        // The copy is a folder, so GETITEM misses and GETFOLDER finds it.
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        lock(&mock.contents).insert(
            COPY_FOLDER,
            content_reply(&[item_row(Uuid::from_u128(0x71), OBJECT_FOLDER)]),
        );
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER",
                "METHOD=MOVEFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ],
            "the pin's folder-branch order: trash, item miss, folder, move, walk"
        );
        let moved = mock.body("MOVEFOLDER");
        assert!(
            moved.contains(&format!("PRINCIPAL={OWNER}")),
            "the folder move's principal is the folder's own owner (371): {moved}"
        );
        assert!(
            moved.contains(&format!("ParentID={TRASH}")),
            "the folder moves under the trash: {moved}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved folder answers a bulk walk");
        };
        assert!(
            create_update.is_none(),
            "the folder branch sends no create-update"
        );
        assert!(!bulk.is_empty(), "the folder branch walks");
        let packet = &bulk[0];
        assert_eq!(
            packet.agent_data.transaction_id, COPY_FOLDER,
            "the transaction is the folder's own id (384), not a drawn one"
        );
        assert_eq!(packet.agent_data.agent_id, ACTOR);
        assert_eq!(packet.folder_data[0].folder_id, COPY_FOLDER);
        assert_eq!(
            packet.folder_data[0].parent_id, TRASH,
            "the root block carries the post-move parent"
        );
    }

    /// A walk the service refuses stops the job: `Stopped`, no packet, and the
    /// move the service already took stays (the pin's throw at 2738). The
    /// refusal road's own log line is part of what the job answers from
    /// outside: the content read's two failure roads make the same calls up
    /// to the read, so the capture pins the refusal's line present and the
    /// outage's line absent — the way the outage test below pins its own from
    /// both sides, and the way the trash read's two roads are told apart.
    #[tokio::test]
    async fn a_refused_walk_collection_stops_the_job() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        lock(&mock.refused).push(COPY_FOLDER);
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert!(
            mock.methods().contains(&"METHOD=MOVEFOLDER".to_string()),
            "the move ran before the walk stopped"
        );
        assert!(
            matches!(outcome, ResponseOutcome::Stopped),
            "a refused collection stops the job: {outcome:?}"
        );
        let out = captured(&lines);
        assert!(
            out.contains("the inventory service refused the content"),
            "the refusal road's own line: {out}"
        );
        assert!(
            !out.contains("the inventory service failed for the content"),
            "the outage road's line would mean the fold: {out}"
        );
    }

    /// The walk's content read has two failure roads and only one is the stop:
    /// the refusal `Ok(None)` is the pin's null dereference at 2738 and stops
    /// the job with no packet and no forward, while the transport failure
    /// `Err` — the read the connector does not catch — leaves its empty
    /// collection standing, so the walk answers the moved folder with no
    /// children and the delivery the outcome drives goes out
    /// (`docs/found/Q665.md`'s refused-collection entry). A 500 on
    /// `GETFOLDERCONTENT` drives the `Err` road; the refused-collection test
    /// above drives the other, and folding the two would leave both green —
    /// the log text is what tells the roads apart, the way the trash read's
    /// two roads are told apart.
    #[tokio::test]
    async fn an_out_during_the_content_read_walks_empty_and_still_answers() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        // The served row the failed read must not walk: the answer's
        // collection is replaced by the empty one that stands in for it.
        lock(&mock.contents).insert(
            COPY_FOLDER,
            content_reply(&[item_row(Uuid::from_u128(0x71), OBJECT_FOLDER)]),
        );
        *lock(&mock.content_status) = 500;
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER",
                "METHOD=MOVEFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ],
            "the walk still reads the moved folder's content"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a failed read walks empty, it does not stop: {outcome:?}");
        };
        assert!(create_update.is_none());
        assert!(!bulk.is_empty(), "the bulk packet still answers");
        let packet = &bulk[0];
        assert_eq!(packet.agent_data.transaction_id, COPY_FOLDER);
        assert_eq!(packet.folder_data[0].folder_id, COPY_FOLDER);
        assert_eq!(packet.folder_data[0].parent_id, TRASH);
        assert!(
            packet.item_data.is_empty(),
            "the served row is not walked when the read failed"
        );
        let out = captured(&lines);
        assert!(
            out.contains("the inventory service failed for the content"),
            "the failed road logs on its own line: {out}"
        );
        assert!(
            !out.contains("refused the content"),
            "the refusal road's line would mean the fold: {out}"
        );
    }

    /// The folder branch's copy read (377/331) fails the same way the pin's
    /// caught failure does: the connector's `GetFolder` catches and answers
    /// null (630-650), so an outage reads as the missing folder and the
    /// branch answers the empty move before any move or walk — no MOVEFOLDER,
    /// no GETFOLDERCONTENT — and the read the client does not catch is logged
    /// on its own line first. A 500 on `GETFOLDER` drives the `Err` arm
    /// beside the served `RESULT False`
    /// `the_recorded_decline_of_a_copy_that_is_neither_item_nor_folder_moves_nothing`
    /// drives, and the capture pins the line's wording.
    #[tokio::test]
    async fn an_out_during_the_folder_read_moves_nothing_on_the_logged_road() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        // The copy is in neither map, so the item read answers `RESULT False`
        // and the branch takes the folder read — which the 500 turns into
        // the transport failure first.
        *lock(&mock.folder_status) = 500;
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER"
            ],
            "the outage stops the branch before the move and the walk"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("the outage reads as the missing folder: {outcome:?}");
        };
        assert!(create_update.is_none() && bulk.is_empty());
        let out = captured(&lines);
        assert!(
            out.contains("the folder read failed"),
            "the folder read's failed road logs on its own line: {out}"
        );
        assert!(
            out.contains("the pin's connector answers null"),
            "the line names the pin's fold: {out}"
        );
    }

    /// The copy read (362/315) carries the same fold: the connector's
    /// `GetItem` catches and answers null (536-561), so an outage reads as
    /// the missing item and the arm falls to the folder branch, as the pin
    /// does — the walk answers the served folder and the bulk packet still
    /// goes out — and the read the client does not catch is logged on its
    /// own line first. A 500 on `GETITEM` drives the `Err` arm beside the
    /// served `RESULT False`; an implementation that alerted or stopped on
    /// the failed item read, or skipped the folder branch, fails here.
    #[tokio::test]
    async fn an_out_during_the_item_read_falls_to_the_folder_branch_on_the_logged_road() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        *lock(&mock.item_status) = 500;
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER",
                "METHOD=MOVEFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ],
            "the failed item read falls to the folder branch, which moves and walks"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("the folder branch answers the walk: {outcome:?}");
        };
        assert!(create_update.is_none());
        assert!(!bulk.is_empty(), "the walk still answers");
        let out = captured(&lines);
        assert!(
            out.contains("the item read failed"),
            "the item read's failed road logs on its own line: {out}"
        );
        assert!(
            out.contains("the pin's connector answers null"),
            "the line names the pin's fold: {out}"
        );
    }

    /// The two move calls' transport failure is the pin's uncaught throw — the
    /// connector rethrows where `GetItem` and `GetFolder` are caught — and the
    /// recorded divergence is that Ferroan logs it and carries on: the item
    /// branch still answers the create-update and the folder branch still
    /// walks, the pin discarding the answer either way
    /// (`docs/found/Q665.md`'s moves' entry, read the give's `AddFolder`
    /// throw). A 500 on the move drives both roads; the mock's standing
    /// `RESULT True` at 200 drove neither, so a worker that stopped the job on
    /// a failed move — the pin's own throw road — would have passed every
    /// test in the crate. The two logged lines carry the pin's truth — the
    /// connector rethrows here, the packets are Ferroan's folding — and the
    /// test pins the wording from both sides, as the trash read's does.
    #[tokio::test]
    async fn a_failed_move_still_answers_the_create_update_and_still_walks() {
        {
            // The item branch: the move fails, the log names the pin's
            // rethrow and Ferroan's folding, and the create-update answers
            // the trash move anyway.
            let mock = MockResponse::new();
            *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
            lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
            *lock(&mock.move_status) = 500;
            let (lines, _capture) = capture();
            let (_base, client) = mock_service(mock.clone()).await;
            let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_ITEM, None), &client).await;
            assert_eq!(
                mock.methods(),
                [
                    "METHOD=GETFOLDERFORTYPE",
                    "METHOD=GETITEM",
                    "METHOD=MOVEITEMS"
                ],
                "the move ran and the arm did not stop"
            );
            let ResponseOutcome::Moved {
                create_update,
                bulk,
            } = outcome
            else {
                panic!("the failed move still answers the create-update");
            };
            assert!(bulk.is_empty());
            let update = create_update.expect("the create-update still answers");
            assert_eq!(update.item_id, COPY_ITEM);
            assert_eq!(update.folder, TRASH);
            let out = captured(&lines);
            assert!(
                out.contains("the move of item")
                    && out.contains("the pin's connector rethrows here"),
                "the item road logs its own line, the pin's truth for it: {out}"
            );
            assert!(
                !out.contains("ignores the answer"),
                "the pin's throw road sends nothing, so the line must never claim the pin sends the update: {out}"
            );
        }
        {
            // The folder branch: the move fails, and the walk runs for the
            // folder under the content the reads still answer.
            let mock = MockResponse::new();
            *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
            lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
            lock(&mock.contents).insert(
                COPY_FOLDER,
                content_reply(&[item_row(Uuid::from_u128(0x71), OBJECT_FOLDER)]),
            );
            *lock(&mock.move_status) = 500;
            let (lines, _capture) = capture();
            let (_base, client) = mock_service(mock.clone()).await;
            let outcome =
                decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
            assert!(
                mock.methods().contains(&"METHOD=MOVEFOLDER".to_string()),
                "the move ran before the walk"
            );
            let ResponseOutcome::Moved {
                create_update,
                bulk,
            } = outcome
            else {
                panic!("the failed move still walks");
            };
            assert!(create_update.is_none());
            assert!(!bulk.is_empty(), "the walk still answers");
            assert_eq!(bulk[0].agent_data.transaction_id, COPY_FOLDER);
            assert_eq!(bulk[0].folder_data[0].parent_id, TRASH);
            assert!(
                !bulk[0].item_data.is_empty(),
                "the walk serves the content the reads still answer"
            );
            let out = captured(&lines);
            assert!(
                out.contains("the move of folder")
                    && out.contains("the pin's connector rethrows here"),
                "the folder road logs its own line, the pin's truth for it: {out}"
            );
            assert!(
                !out.contains("ignores the answer"),
                "the pin's throw road walks nothing, so the line must never claim the pin walks the folder: {out}"
            );
        }
    }

    /// The folder branch's move is conditional but its walk is not: a copy
    /// already at the destination skips `MoveFolder` — the recording's
    /// `decline-folder-already-in-trash` case, `alreadyInPlace` — yet the
    /// delivery still goes out, `SendBulkUpdateInventory(folder, folder.ID)`
    /// (384/339) running whatever the parent was. Every other worker test
    /// seeds the copy under `OBJECT_FOLDER`, and the recorded case is
    /// replayed only at scene level (`every_recorded_response_replays`
    /// compares call lists; it never drives `folder_branch`), so dropping
    /// the `!= destination` guard or making the walk conditional on the
    /// move would leave the suite green; this drives the road from outside,
    /// the way the item arm's already-in-trash test drives its own.
    #[tokio::test]
    async fn a_decline_of_a_folder_already_in_the_trash_moves_nothing_but_still_walks() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        // The copy already sits under the destination: the guard's false road.
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, TRASH, 6));
        // The served row a successful walk carries into the packet — the
        // failed-read test above asserts its row is not walked.
        lock(&mock.contents).insert(
            COPY_FOLDER,
            content_reply(&[item_row(Uuid::from_u128(0x72), OBJECT_FOLDER)]),
        );
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER",
                "METHOD=GETFOLDERCONTENT"
            ],
            "no move for a copy already at its destination; the walk still runs"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("the walk still answers: {outcome:?}");
        };
        assert!(create_update.is_none());
        assert!(!bulk.is_empty(), "the bulk packet still answers");
        let packet = &bulk[0];
        assert_eq!(packet.agent_data.transaction_id, COPY_FOLDER);
        assert_eq!(packet.folder_data[0].folder_id, COPY_FOLDER);
        assert_eq!(packet.folder_data[0].parent_id, TRASH);
        assert!(
            !packet.item_data.is_empty(),
            "the successful walk carries the served row"
        );
    }

    /// A task accept reads the destination first (306), then the copy, then
    /// moves it under the destination (324-325) — and never the trash.
    #[tokio::test]
    async fn a_task_accept_moves_the_copy_into_the_destination() {
        let mock = MockResponse::new();
        lock(&mock.folders).insert(DEST, getfolder_reply(DEST, Uuid::nil(), 6));
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &job(DIALOG_TASK_INVENTORY_ACCEPTED, COPY_ITEM, Some(DEST)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDER", "METHOD=GETITEM", "METHOD=MOVEITEMS"],
            "the pin's task-accept order: the destination, the copy, the move"
        );
        let moved = mock.body("MOVEITEMS");
        assert!(
            moved.contains(&format!("DESTLIST%5B%5D={DEST}"))
                || moved.contains(&format!("DESTLIST[]={DEST}")),
            "the item moves under the destination: {moved}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved item answers a create-update");
        };
        assert!(bulk.is_empty());
        assert_eq!(create_update.expect("the create-update").folder, DEST);
    }

    /// A task accept whose destination is missing returns silently (308-309) —
    /// no alert, no copy read, no move.
    #[tokio::test]
    async fn a_task_accept_with_a_missing_destination_moves_nothing() {
        let mock = MockResponse::new();
        // No folder served for DEST: GETFOLDER answers RESULT False.
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &job(DIALOG_TASK_INVENTORY_ACCEPTED, COPY_ITEM, Some(DEST)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDER"],
            "a missing destination stops before the copy read"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("nothing moved");
        };
        assert!(create_update.is_none() && bulk.is_empty());
    }

    /// A task accept's zero session returns silently (312-313), after the
    /// destination read and before the copy read.
    #[tokio::test]
    async fn a_task_accept_with_a_zero_session_moves_nothing() {
        let mock = MockResponse::new();
        lock(&mock.folders).insert(DEST, getfolder_reply(DEST, Uuid::nil(), 6));
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &job(DIALOG_TASK_INVENTORY_ACCEPTED, Uuid::nil(), Some(DEST)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDER"],
            "a zero session stops before the copy read"
        );
        assert!(matches!(outcome, ResponseOutcome::Moved { .. }));
    }

    /// The task accept's destination read (306-309) fails the same way the
    /// pin's caught failure does: the connector's `GetFolder` catches and
    /// answers null (630-650), so an outage reads as the missing folder and
    /// the arm answers the empty move silently — no copy read, no move — and
    /// the read the client does not catch is logged on its own line first.
    /// The destination and the copy are both served in the mock, so a fold
    /// that let the outage through to the move — or an alert, or a stop —
    /// fails here, beside the served `RESULT False` the missing-destination
    /// test drives.
    #[tokio::test]
    async fn an_out_during_the_destination_read_moves_nothing_on_the_logged_road() {
        let mock = MockResponse::new();
        lock(&mock.folders).insert(DEST, getfolder_reply(DEST, Uuid::nil(), 6));
        lock(&mock.items).insert(COPY_ITEM, item_reply(COPY_ITEM, OBJECT_FOLDER));
        *lock(&mock.folder_status) = 500;
        let (lines, _capture) = capture();
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &job(DIALOG_TASK_INVENTORY_ACCEPTED, COPY_ITEM, Some(DEST)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            ["METHOD=GETFOLDER"],
            "the outage stops before the copy read, as the missing folder does"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("the outage reads as the missing folder: {outcome:?}");
        };
        assert!(create_update.is_none() && bulk.is_empty());
        let out = captured(&lines);
        assert!(
            out.contains("the destination-folder read failed"),
            "the destination read's failed road logs on its own line: {out}"
        );
        assert!(
            out.contains("the pin's connector answers null"),
            "the line names the pin's fold: {out}"
        );
    }

    /// Q665: the fixture's own plain decline through the worker. The mock is
    /// seeded under the ids the recording was made over — the acceptor's copy
    /// under the fixture's object folder, over the oracle's own source asset and
    /// creator — and the comparison is the recording's own: the call order, the
    /// move's principal, id and destination as the pin made them, and the
    /// create-update's **every field** against the recording's `createUpdates[0]`
    /// (Q665 check 7), so a mis-mapped mask, sale field, creator, flags or
    /// creation date fails here and not only in the literal tests. The literal
    /// tests above carry the same shapes against their own constants; this is
    /// the recording's copy of them, so a worker that queried, moved or reported
    /// anything else fails here.
    #[tokio::test]
    async fn the_recorded_decline_replays_through_the_worker() {
        let case = recorded_response_case("decline-item");
        let actor = fixture_uuid(RECIPIENT_ID);
        let copy = fixture_uuid(COPY_ID);
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(owned_folder_reply(
            fixture_uuid(TRASH_ID),
            Uuid::nil(),
            14,
            actor,
        ));
        lock(&mock.items).insert(copy, fixture_item_reply(copy, OBJECT_FOLDER, actor));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&fixture_job(DIALOG_INVENTORY_DECLINED, copy, None), &client).await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's decline order"
        );
        let read = mock.body("GETFOLDERFORTYPE");
        for code in recorded_folder_type_codes(&case) {
            assert!(
                read.split('&').any(|field| field == format!("TYPE={code}")),
                "the trash read asks for the pin's folder type {code}: {read}"
            );
        }
        let (kind, ids) = recorded_move(&case, 0);
        assert_eq!(kind, "moveItems", "the item branch moves");
        let body = mock.body("MOVEITEMS");
        assert!(
            body.contains(&format!("PRINCIPAL={}", ids[0])),
            "the move's principal is the recording's: {body}"
        );
        assert!(
            body.contains(&format!("IDLIST%5B%5D={}", ids[1]))
                || body.contains(&format!("IDLIST[]={}", ids[1])),
            "the move names the recording's copy: {body}"
        );
        assert!(
            body.contains(&format!("DESTLIST%5B%5D={}", ids[2]))
                || body.contains(&format!("DESTLIST[]={}", ids[2])),
            "the move carries the recording's destination: {body}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved item answers a create-update");
        };
        assert!(bulk.is_empty(), "the item branch sends no bulk walk");
        let item = create_update.expect("the item branch sends a create-update");
        assert_eq!(item.item_id, ids[1]);
        assert_eq!(item.folder, ids[2], "the update carries the moved folder");
        // Q665 check 7: the create-update's every field against the recording's
        // own `createUpdates[0]`. The seed above is the oracle's own, so this is
        // Ferroan's mapping of that row read back against what the pinned module
        // wrote — a field mapped from the wrong source, a dropped sale value, a
        // mis-parsed creator or an unmasked write reads back wrong here.
        let cu = &case["expected"]["createUpdates"][0];
        let cu_uuid = |key: &str| {
            fixture_uuid(
                cu[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("the recording's createUpdates carries {key}")),
            )
        };
        let cu_int = |key: &str| {
            cu[key]
                .as_i64()
                .unwrap_or_else(|| panic!("the recording's createUpdates carries {key}"))
        };
        assert_eq!(item.folder, cu_uuid("folder"), "the update's folder");
        assert_eq!(item.asset_id, cu_uuid("asset_id"), "the asset");
        assert_eq!(
            item.creator_id,
            cu_uuid("creator_id"),
            "the creator, through the pin's parse"
        );
        assert_eq!(
            item.owner_id,
            cu_uuid("owner"),
            "the owner the move's principal was"
        );
        assert_eq!(item.group_id, cu_uuid("group_id"), "the group");
        assert_eq!(
            item.group_owned,
            cu["group_owned"].as_bool().expect("group_owned"),
            "group-owned"
        );
        assert_eq!(item.base_mask, cu_int("base_mask") as u32, "the base mask");
        assert_eq!(
            item.owner_mask,
            cu_int("owner_mask") as u32,
            "the owner mask"
        );
        assert_eq!(
            item.group_mask,
            cu_int("group_mask") as u32,
            "the group mask"
        );
        assert_eq!(
            item.everyone_mask,
            cu_int("everyone_mask") as u32,
            "the everyone mask"
        );
        assert_eq!(
            item.next_owner_mask,
            cu_int("next_mask") as u32,
            "the next-owner mask"
        );
        assert_eq!(
            item.asset_type,
            cu_int("asset_type") as i8,
            "the asset type"
        );
        assert_eq!(
            item.inv_type,
            cu_int("inv_type") as i8,
            "the inventory type"
        );
        assert_eq!(item.flags, cu_int("flags") as u32, "the flags");
        assert_eq!(item.sale_type, cu_int("sale_type") as u8, "the sale type");
        assert_eq!(
            item.sale_price,
            cu_int("sale_price") as i32,
            "the sale price"
        );
        assert_eq!(
            item.name,
            cu["name"].as_str().expect("the name"),
            "the name"
        );
        assert_eq!(
            item.description,
            cu["description"].as_str().expect("the description"),
            "the description"
        );
        assert_eq!(
            item.creation_date,
            cu_int("creation_date") as i32,
            "the creation date"
        );
    }

    /// Q665: the fixture's task accept through the worker — the destination
    /// read first (305), then the copy, then the move under the destination
    /// (324-325), and never the trash.
    #[tokio::test]
    async fn the_recorded_task_accept_replays_through_the_worker() {
        let case = recorded_response_case("task-accept-item");
        let actor = fixture_uuid(RECIPIENT_ID);
        let copy = fixture_uuid(COPY_ID);
        let dest = fixture_uuid(DEST_ID);
        let mock = MockResponse::new();
        lock(&mock.folders).insert(dest, owned_folder_reply(dest, Uuid::nil(), 6, actor));
        lock(&mock.items).insert(copy, owned_item_reply(copy, OBJECT_FOLDER, actor));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &fixture_job(DIALOG_TASK_INVENTORY_ACCEPTED, copy, Some(dest)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's task-accept order"
        );
        let (kind, ids) = recorded_move(&case, 0);
        assert_eq!(kind, "moveItems", "the item branch moves");
        let body = mock.body("MOVEITEMS");
        assert!(
            body.contains(&format!("PRINCIPAL={}", ids[0])),
            "the move's principal is the recording's: {body}"
        );
        assert!(
            body.contains(&format!("IDLIST%5B%5D={}", ids[1]))
                || body.contains(&format!("IDLIST[]={}", ids[1])),
            "the move names the recording's copy: {body}"
        );
        assert!(
            body.contains(&format!("DESTLIST%5B%5D={}", ids[2]))
                || body.contains(&format!("DESTLIST[]={}", ids[2])),
            "the move carries the recording's destination: {body}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved item answers a create-update");
        };
        assert!(bulk.is_empty());
        assert_eq!(
            create_update.expect("the create-update").folder,
            ids[2],
            "the update carries the moved folder"
        );
    }

    /// Q665 self-review: the road where the session id names neither an item nor
    /// a folder. Every other worker test that reaches [`move_copy`] serves
    /// `GETITEM` or `GETFOLDER`, so the folder branch's silent return — the
    /// pin's own, where `GetItem` answers null at 362 and the `else` at 374 takes
    /// `GetFolder` at 376, whose null the test at 377 declines to act on: no
    /// alert, no move, no create-update and no bulk walk, while a user decline
    /// still forwards at 388 — was unobserved. Measured: turning that return
    /// into the 358 alert left all twenty-four worker tests green. This drives
    /// the recording's own `decline-item-missing` case through the worker over a
    /// trash that is there and a copy that is neither, and compares the call
    /// order with the recording's, which ends at `recipientMessage` — the
    /// frame's forward, not the worker's — so a worker that alerted, moved or
    /// walked, or one that stopped before the folder read, fails here.
    #[tokio::test]
    async fn the_recorded_decline_of_a_copy_that_is_neither_item_nor_folder_moves_nothing() {
        let case = recorded_response_case("decline-item-missing");
        // The case is the pin's own: nothing answered but the three reads and
        // the forward. Asserted here so a recording that gained an alert, a
        // move, a create-update or a bulk folder fails this test instead of
        // quietly changing what it means.
        for field in ["agentAlerts", "moved", "createUpdates"] {
            assert!(
                case["expected"][field]
                    .as_array()
                    .is_some_and(|rows| rows.is_empty()),
                "the recording's {field} is not empty, so this case is no longer the missing copy"
            );
        }
        assert!(
            case["expected"]
                .get("bulkFolder")
                .is_some_and(serde_json::Value::is_null),
            "the recording's bulkFolder key is absent or not null, so this case is no longer the missing copy"
        );
        let actor = fixture_uuid(RECIPIENT_ID);
        let copy = fixture_uuid(COPY_ID);
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(owned_folder_reply(
            fixture_uuid(TRASH_ID),
            Uuid::nil(),
            14,
            actor,
        ));
        // Neither the item nor the folder is served: both reads answer RESULT
        // False, the null the connector folds into (536-561 and 630-650).
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&fixture_job(DIALOG_INVENTORY_DECLINED, copy, None), &client).await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's decline order for a copy that is neither an item nor a folder"
        );
        assert_eq!(
            mock.methods(),
            [
                "METHOD=GETFOLDERFORTYPE",
                "METHOD=GETITEM",
                "METHOD=GETFOLDER"
            ],
            "and the three reads the recording names, spelled out"
        );
        let read = mock.body("GETFOLDERFORTYPE");
        for code in recorded_folder_type_codes(&case) {
            assert!(
                read.split('&').any(|field| field == format!("TYPE={code}")),
                "the trash read asks for the pin's folder type {code}: {read}"
            );
        }
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!(
                "the pin's missing copy answers no alert, so the worker answers no alert either: {outcome:?}"
            );
        };
        assert!(
            create_update.is_none(),
            "no create-update: the recording carries none"
        );
        assert!(
            bulk.is_empty(),
            "no bulk walk: the recording carries no bulk folder"
        );
    }

    /// Q665 self-review: the routing itself. [`response_job`] is the only place
    /// that decides which arm a dialog code takes — the pin's 387 test sends
    /// dialog 11 down the decline's trash path, the task decline sharing the
    /// move and forwarding nothing — and every worker test above calls the arm
    /// it expects directly, so a swap of the two declines' codes would leave
    /// every suite green. These drive `response_job` over the three codes the
    /// worker admits and compare the mock's call order with each case's own
    /// recording: both declines read the trash first (348) and move the copy
    /// under the trash (370), while the task accept reads its destination
    /// first (305) and never the trash.
    #[tokio::test]
    async fn the_worker_routes_each_admitted_dialog_to_the_arms_recording_names() {
        for (dialog, name) in [
            (DIALOG_INVENTORY_DECLINED, "decline-item"),
            (DIALOG_TASK_INVENTORY_DECLINED, "task-decline-item"),
            (DIALOG_TASK_INVENTORY_ACCEPTED, "task-accept-item"),
        ] {
            let case = recorded_response_case(name);
            let actor = fixture_uuid(RECIPIENT_ID);
            let copy = fixture_uuid(COPY_ID);
            let dest = fixture_uuid(DEST_ID);
            let mock = MockResponse::new();
            *lock(&mock.trash) = Some(owned_folder_reply(
                fixture_uuid(TRASH_ID),
                Uuid::nil(),
                14,
                actor,
            ));
            lock(&mock.folders).insert(dest, owned_folder_reply(dest, Uuid::nil(), 6, actor));
            lock(&mock.items).insert(copy, fixture_item_reply(copy, OBJECT_FOLDER, actor));
            let (_base, client) = mock_service(mock.clone()).await;
            let frame = TerrainFrame::start_without_map().unwrap();
            response_job(
                fixture_job(
                    dialog,
                    copy,
                    (dialog == DIALOG_TASK_INVENTORY_ACCEPTED).then_some(dest),
                ),
                &frame,
                &client,
            )
            .await;
            assert_eq!(
                mock.methods(),
                recorded_response_calls(&case),
                "{name}: dialog {dialog} takes the arm the pin's recording names"
            );
            let read = mock.body("GETFOLDERFORTYPE");
            for code in recorded_folder_type_codes(&case) {
                assert!(
                    read.split('&').any(|field| field == format!("TYPE={code}")),
                    "{name}: the trash read asks for the pin's folder type {code}: {read}"
                );
            }
        }
    }

    /// Q665: the fixture's folder decline through the worker — the item read
    /// misses, the folder read finds the copy, the folder moves under the
    /// trash with its own owner as the principal (379-383), and the walk runs
    /// over the empty copy with the folder's own id as the transaction (384).
    /// The root folder block's every field is compared against the recording's
    /// `bulkFolder[0].folders[0]` (Q665 check 7), so a mis-mapped type or a
    /// dropped or mis-encoded name fails here and not only the id and parent.
    #[tokio::test]
    async fn the_recorded_folder_decline_replays_through_the_worker() {
        let case = recorded_response_case("decline-folder");
        let actor = fixture_uuid(RECIPIENT_ID);
        let copy = fixture_uuid(COPY_ID);
        let trash = fixture_uuid(TRASH_ID);
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(owned_folder_reply(trash, Uuid::nil(), 14, actor));
        lock(&mock.folders).insert(copy, owned_folder_reply(copy, OBJECT_FOLDER, 6, actor));
        lock(&mock.contents).insert(copy, empty_content());
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&fixture_job(DIALOG_INVENTORY_DECLINED, copy, None), &client).await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's folder-branch order"
        );
        let read = mock.body("GETFOLDERFORTYPE");
        for code in recorded_folder_type_codes(&case) {
            assert!(
                read.split('&').any(|field| field == format!("TYPE={code}")),
                "the folder decline's trash read asks for the pin's folder type {code}: {read}"
            );
        }
        let (kind, ids) = recorded_move(&case, 0);
        assert_eq!(kind, "moveFolder", "the folder branch moves");
        let body = mock.body("MOVEFOLDER");
        assert!(
            body.contains(&format!("ID={}", ids[0])),
            "the move names the recording's folder: {body}"
        );
        assert!(
            body.contains(&format!("ParentID={}", ids[1])),
            "the move carries the recording's new parent: {body}"
        );
        assert!(
            body.contains(&format!("PRINCIPAL={}", ids[2])),
            "the folder move's principal is the recording's owner: {body}"
        );
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved folder answers a bulk walk");
        };
        assert!(
            create_update.is_none(),
            "the folder branch sends no create-update"
        );
        assert_eq!(bulk.len(), 1, "the empty copy walks to one root packet");
        let packet = &bulk[0];
        assert_eq!(
            packet.agent_data.transaction_id, copy,
            "the transaction is the folder's own id (384), as the fixture recorded"
        );
        assert_eq!(packet.agent_data.agent_id, actor);
        assert_eq!(packet.folder_data[0].folder_id, copy);
        assert_eq!(
            packet.folder_data[0].parent_id, ids[1],
            "the root block carries the post-move parent"
        );
        // Q665 check 7: the root block's type and name against the recording's
        // own folder row, so `push_folder`'s mapping of the stored row is read
        // back against what the pin encoded — the name through the pin's
        // terminator and base64, the type through the `(sbyte)` cast.
        let row = &case["expected"]["bulkFolder"][0]["folders"][0];
        assert_eq!(
            packet.folder_data[0].type_,
            row["type"].as_i64().expect("the folder type") as i8,
            "the root block carries the folder's type"
        );
        let want_name = base64::engine::general_purpose::STANDARD
            .decode(row["name"].as_str().expect("the folder name"))
            .expect("the recording's folder name is base64");
        assert_eq!(
            packet.folder_data[0].name, want_name,
            "the root block carries the folder's name as the pin encoded it"
        );
        assert_eq!(
            packet.folder_data[0].name.len(),
            row["name_len"].as_u64().expect("the name length") as usize,
            "the name's length is the recording's"
        );
    }

    /// Q665: the fixture's owned-by-other copies through the worker — the
    /// decline's item branch moving under the rig's other agent (370), and the
    /// task accept's folder branch moving under the copy's own owner (371,
    /// 324). The offer's give can leave a copy under another owner — a gift
    /// forwarded, a group-held item — and then the acceptor's id appears
    /// nowhere in the move: the service decides whether the acceptor was
    /// allowed to move it at all. Two sources meet here and neither feeds the
    /// other: the seed's owner is the rig's fixed other agent (`OTHER_ID`),
    /// and the expectation is the recording's own `moved` string. A worker
    /// that moved under the acceptor fails here, where the plain cases —
    /// seeded under the acceptor — cannot tell the two apart.
    #[tokio::test]
    async fn the_recorded_owned_by_other_moves_carry_the_copy_s_own_owner() {
        // The item branch: the decline moves the copy under its own owner.
        let case = recorded_response_case("decline-item-owned-by-other");
        let actor = fixture_uuid(RECIPIENT_ID);
        let other = fixture_uuid(OTHER_ID);
        let copy = fixture_uuid(COPY_ID);
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(owned_folder_reply(
            fixture_uuid(TRASH_ID),
            Uuid::nil(),
            14,
            actor,
        ));
        lock(&mock.items).insert(copy, owned_item_reply(copy, OBJECT_FOLDER, other));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&fixture_job(DIALOG_INVENTORY_DECLINED, copy, None), &client).await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's decline order"
        );
        let read = mock.body("GETFOLDERFORTYPE");
        for code in recorded_folder_type_codes(&case) {
            assert!(
                read.split('&').any(|field| field == format!("TYPE={code}")),
                "the trash read asks for the pin's folder type {code}: {read}"
            );
        }
        let (kind, ids) = recorded_move(&case, 0);
        assert_eq!(kind, "moveItems", "the item branch moves");
        assert_eq!(
            ids[0], other,
            "the rig's other agent is the recording's principal"
        );
        let body = mock.body("MOVEITEMS");
        assert!(
            body.contains(&format!("PRINCIPAL={}", ids[0])),
            "the move's principal is the copy's own owner, not the acceptor's: {body}"
        );
        assert!(
            matches!(
                outcome,
                ResponseOutcome::Moved {
                    create_update: Some(_),
                    ..
                }
            ),
            "the item branch answers a create-update"
        );

        // The folder branch: the task accept moves the folder under its own
        // owner and walks it.
        let case = recorded_response_case("task-accept-folder-owned-by-other");
        let dest = fixture_uuid(DEST_ID);
        let mock = MockResponse::new();
        lock(&mock.folders).insert(dest, owned_folder_reply(dest, Uuid::nil(), 6, actor));
        lock(&mock.folders).insert(copy, owned_folder_reply(copy, OBJECT_FOLDER, 6, other));
        lock(&mock.contents).insert(copy, empty_content());
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = task_accept(
            &fixture_job(DIALOG_TASK_INVENTORY_ACCEPTED, copy, Some(dest)),
            &client,
        )
        .await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's task-accept order"
        );
        let (kind, ids) = recorded_move(&case, 0);
        assert_eq!(kind, "moveFolder", "the folder branch moves");
        assert_eq!(
            ids[2], other,
            "the rig's other agent is the recording's folder owner"
        );
        let body = mock.body("MOVEFOLDER");
        assert!(
            body.contains(&format!("PRINCIPAL={}", ids[2])),
            "the folder move's principal is the copy's own owner, not the acceptor's: {body}"
        );
        assert!(
            matches!(
                outcome,
                ResponseOutcome::Moved {
                    create_update: None,
                    ..
                }
            ),
            "the folder branch answers no create-update"
        );
    }

    /// Q665: the fixture's two decline alerts are the pin's own strings. The
    /// literal tests above compare a constant against itself; these compare
    /// the worker's alert against the recording's text, so a reworded constant
    /// fails here.
    #[tokio::test]
    async fn the_recorded_decline_alerts_are_the_pinned_strings() {
        for (name, trash_present) in [("decline-no-trash", false), ("decline-zero-session", true)] {
            let case = recorded_response_case(name);
            let want = case["expected"]["agentAlerts"]
                .as_array()
                .and_then(|alerts| alerts.first())
                .and_then(serde_json::Value::as_str)
                .unwrap_or_else(|| panic!("{name}: the case carries no alert"))
                .to_owned();
            let mock = MockResponse::new();
            if trash_present {
                *lock(&mock.trash) = Some(owned_folder_reply(
                    fixture_uuid(TRASH_ID),
                    Uuid::nil(),
                    14,
                    fixture_uuid(RECIPIENT_ID),
                ));
            }
            let session = if name == "decline-zero-session" {
                Uuid::nil()
            } else {
                fixture_uuid(COPY_ID)
            };
            let (_base, client) = mock_service(mock.clone()).await;
            let outcome = decline(
                &fixture_job(DIALOG_INVENTORY_DECLINED, session, None),
                &client,
            )
            .await;
            assert_eq!(
                mock.methods(),
                recorded_response_calls(&case),
                "{name}: the read the recording shows"
            );
            let read = mock.body("GETFOLDERFORTYPE");
            for code in recorded_folder_type_codes(&case) {
                assert!(
                    read.split('&').any(|field| field == format!("TYPE={code}")),
                    "{name}: the trash read asks for the pin's folder type {code}: {read}"
                );
            }
            assert!(
                matches!(&outcome, ResponseOutcome::Alert(text) if *text == want),
                "{name}: the worker alerts the recording's own string: {outcome:?}"
            );
        }
    }

    /// Q665 check 7: the item branch's `create_update_item` over a rich row, every
    /// field against the value the row carries. The recording's own seed cannot
    /// show a swap — its base and owner masks are the one `FullPerm` and its
    /// everyone, group and flags masks are all zero — so this row gives every
    /// field a distinct value, the way `give_drive`'s walk test does: a swapped
    /// mask pair, a dropped sale field, a mis-read creator, an unmasked flags
    /// write or a folder taken from the row instead of the move fails here.
    #[tokio::test]
    async fn the_decline_s_create_update_maps_every_field() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.items).insert(RICH_ITEM, item_reply_rich(RICH_ITEM, OWNER));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, RICH_ITEM, None), &client).await;
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved item answers a create-update");
        };
        assert!(bulk.is_empty(), "the item branch sends no bulk walk");
        let cu = create_update.expect("the item branch sends a create-update");
        assert_eq!(cu.item_id, RICH_ITEM, "the moved copy");
        assert_eq!(
            cu.asset_id, RICH_ASSET,
            "the asset, and not another field's"
        );
        assert_eq!(
            cu.folder, TRASH,
            "the folder the move put it in, not the row's own"
        );
        assert_eq!(
            cu.creator_id, RICH_CREATOR,
            "the creator text through the pin's parse"
        );
        assert_eq!(cu.owner_id, OWNER, "the row's owner");
        assert_eq!(cu.group_id, RICH_GROUP, "the group id");
        assert!(cu.group_owned, "the row's GroupOwned");
        assert_eq!(
            cu.base_mask, RICH_BASE,
            "the base mask, and not the owner's"
        );
        assert_eq!(cu.owner_mask, RICH_CURRENT, "the current permissions");
        assert_eq!(cu.group_mask, RICH_GROUP_MASK, "the group mask");
        assert_eq!(cu.everyone_mask, RICH_EVERYONE, "the everyone mask");
        assert_eq!(
            cu.next_owner_mask, RICH_NEXT,
            "the next-owner mask, and not the current one"
        );
        assert_eq!(
            cu.asset_type, 6,
            "the asset type, and not the inventory type"
        );
        assert_eq!(cu.inv_type, 8, "the inventory type, and not the asset type");
        assert_eq!(
            cu.flags, RICH_FLAGS,
            "the raw flags, before the packet's mask"
        );
        assert_eq!(cu.sale_type, RICH_SALE_TYPE as u8, "the sale type");
        assert_eq!(cu.sale_price, RICH_SALE_PRICE, "the sale price");
        assert_eq!(cu.name, "RichItem", "the name");
        assert_eq!(cu.description, "a rich description", "the description");
        assert_eq!(cu.creation_date, RICH_CREATION, "the creation date");
    }

    /// Q665 check 7: the folder branch's bulk walk over a rich row, the way
    /// `give_drive`'s walk test asserts all twenty block fields. The response
    /// recording's folder copies are empty, so its walk carries no item row to
    /// compare against; this serves one inside the copy and reads the worker's
    /// own `push_item` and `push_folder` — not the scene's reproduction — back
    /// field by field, the root block's type and name included.
    #[tokio::test]
    async fn the_walk_carries_every_field_of_the_stored_row() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        lock(&mock.contents).insert(
            COPY_FOLDER,
            tree_content(&[], &[item_row_rich(RICH_ITEM, OWNER)]),
        );
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        let ResponseOutcome::Moved {
            create_update,
            bulk,
        } = outcome
        else {
            panic!("a moved folder answers a bulk walk");
        };
        assert!(
            create_update.is_none(),
            "the folder branch sends no create-update"
        );
        assert_eq!(bulk.len(), 1, "the one-item copy walks to one packet");
        let packet = &bulk[0];
        assert_eq!(packet.agent_data.transaction_id, COPY_FOLDER);
        assert_eq!(packet.agent_data.agent_id, ACTOR);
        // The root folder block: `push_folder`'s reading of the stored copy.
        assert_eq!(packet.folder_data[0].folder_id, COPY_FOLDER);
        assert_eq!(
            packet.folder_data[0].parent_id, TRASH,
            "the post-move parent"
        );
        assert_eq!(packet.folder_data[0].type_, 6, "the folder's type");
        assert_eq!(
            packet.folder_data[0].name,
            b"Copy Folder\0".as_slice(),
            "the folder's name through the pin's terminator"
        );
        // The item block: `push_item`'s reading of the stored row, every field.
        assert_eq!(packet.item_data.len(), 1, "the copy's one item");
        let rich = &packet.item_data[0];
        assert_eq!(rich.item_id, RICH_ITEM);
        assert_eq!(rich.asset_id, RICH_ASSET, "the asset id");
        assert_eq!(rich.folder_id, RICH_FOLDER, "the folder the row names");
        assert_eq!(
            rich.creator_id, RICH_CREATOR,
            "the creator through the pin's parse"
        );
        assert_eq!(rich.owner_id, OWNER, "the row's owner");
        assert_eq!(rich.group_id, RICH_GROUP, "the group id");
        assert!(rich.group_owned, "the row's GroupOwned");
        assert_eq!(
            rich.base_mask, RICH_BASE,
            "the base mask, and not the owner's"
        );
        assert_eq!(rich.owner_mask, RICH_CURRENT, "the current permissions");
        assert_eq!(rich.group_mask, RICH_GROUP_MASK, "the group mask");
        assert_eq!(rich.everyone_mask, RICH_EVERYONE, "the everyone mask");
        assert_eq!(
            rich.next_owner_mask, RICH_NEXT,
            "the next-owner mask, and not the current one"
        );
        assert_eq!(rich.type_, 6, "the asset type, and not the inventory type");
        assert_eq!(
            rich.inv_type, 8,
            "the inventory type, and not the asset type"
        );
        assert_eq!(
            rich.flags,
            RICH_FLAGS & 0x0020_00ff,
            "the pin's 0x2000ff wire mask (2821) over the row's 0x0021_00ff"
        );
        assert_eq!(rich.sale_type, RICH_SALE_TYPE as u8, "the sale type");
        assert_eq!(rich.sale_price, RICH_SALE_PRICE, "the sale price");
        assert_eq!(rich.name, b"RichItem\0".as_slice(), "the name's terminator");
        assert_eq!(
            rich.description,
            b"a rich description\0".as_slice(),
            "and the description's"
        );
        assert_eq!(rich.creation_date, RICH_CREATION, "the creation date");
    }

    /// Q665's self-review, check 4, the half the injected ceilings cannot reach.
    /// `move_copy` passes these two constants at 262-263 and nothing else reads
    /// them, so the ceiling test below pins the refusal road and not the number
    /// the production path carries: loosening either constant to an absurd value
    /// would leave every suite green while
    /// `docs/limits/region.response-walk-folders.md` and
    /// `region.response-walk-items.md` went on documenting sixty-five thousand
    /// six hundred and thirty-six. That is the drift the frame's own bound is
    /// pinned against at `the_response_queue_binds_at_sixteen_and_reports_the_bound`.
    /// The call site is exercised under the real constants by every folder case
    /// that reaches `move_copy` through `decline` or `task_accept`; serving a tree
    /// past sixty-five thousand folders is what taking the ceilings as parameters
    /// exists to avoid, so this test pins the value and not a walk of it.
    #[test]
    fn the_walk_ceilings_are_the_numbers_the_limits_document() {
        assert_eq!(
            MAX_WALK_FOLDERS, 65_536,
            "region.response-walk-folders documents it"
        );
        assert_eq!(
            MAX_WALK_ITEMS, 65_536,
            "region.response-walk-items documents it"
        );
    }

    /// Q665 check 4: the walk's two ceilings and its pending bound, injected the
    /// way `give_drive`'s `walk_copies` test takes them — `folder_branch` receives
    /// both ceilings as parameters, so a test drives the refusals without serving
    /// sixty-five thousand rows. Each ceiling stops the job with `Stopped` and
    /// its own readout reported once, the pending queue past the folder ceiling
    /// refuses before it reads a queued child's collection, and under both
    /// ceilings the same tree walks into its packets.
    #[tokio::test]
    async fn the_response_walk_ceiling_stops_the_walk_and_reports_the_bound() {
        let _guard = WALK_METRICS.lock().await;
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        // The moved copy holds one child and two items: past one folder and past
        // one item.
        let child = Uuid::from_u128(0x665_0081);
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        lock(&mock.contents).insert(
            COPY_FOLDER,
            tree_content(
                &[named_folder_row(child, COPY_FOLDER, 6, "Child", OWNER)],
                &[
                    item_row(Uuid::from_u128(0x72), COPY_FOLDER),
                    item_row(Uuid::from_u128(0x73), COPY_FOLDER),
                ],
            ),
        );
        let (_base, client) = mock_service(mock.clone()).await;

        // Under both ceilings the tree walks.
        match folder_branch(ACTOR, COPY_FOLDER, TRASH, &client, 10, 10).await {
            ResponseOutcome::Moved {
                create_update: None,
                bulk,
            } => assert!(
                !bulk.is_empty(),
                "under both ceilings the walk completes into its packets"
            ),
            other => panic!("under both ceilings the walk completes: {other:?}"),
        }

        // The item ceiling: the copy's two items are past one.
        let items_before = refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_ITEMS);
        let items = folder_branch(ACTOR, COPY_FOLDER, TRASH, &client, 10, 1).await;
        assert!(
            matches!(items, ResponseOutcome::Stopped),
            "a walk past the item ceiling stops instead of collecting it whole: {items:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_ITEMS),
            items_before + 1,
            "the refusal reports `region.response-walk-items` once"
        );

        // The folder ceiling: the copy and its child are past one folder.
        let folders_before = refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_FOLDERS);
        let folders = folder_branch(ACTOR, COPY_FOLDER, TRASH, &client, 1, 10).await;
        assert!(
            matches!(folders, ResponseOutcome::Stopped),
            "a walk past the folder ceiling stops instead of collecting it whole: {folders:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_FOLDERS),
            folders_before + 1,
            "the refusal reports `region.response-walk-folders` once"
        );

        // The pending bound: a wide copy names three children, so a two-folder
        // ceiling is past before any child is visited — the queue itself is
        // charged, not only the folders walked, and the walk stops before it
        // reads any queued child's collection.
        let wide = Uuid::from_u128(0x665_0082);
        lock(&mock.folders).insert(wide, getfolder_reply(wide, OBJECT_FOLDER, 6));
        lock(&mock.contents).insert(
            wide,
            tree_content(
                &(0..3u128)
                    .map(|step| {
                        named_folder_row(Uuid::from_u128(0x665_0090 + step), wide, 6, "Wide", OWNER)
                    })
                    .collect::<Vec<_>>(),
                &[],
            ),
        );
        let reads = || {
            lock(&mock.recorded)
                .iter()
                .filter(|body| body.contains("METHOD=GETFOLDERCONTENT"))
                .count()
        };
        let pending_before = refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_FOLDERS);
        let reads_before = reads();
        let pending = folder_branch(ACTOR, wide, TRASH, &client, 2, 10).await;
        assert!(
            matches!(pending, ResponseOutcome::Stopped),
            "a pending queue past the ceiling stops the walk: {pending:?}"
        );
        assert_eq!(
            refuse_count(&ferroan_diag::metrics(), REGION_RESPONSE_WALK_FOLDERS),
            pending_before + 1,
            "the pending bound reports `region.response-walk-folders` too"
        );
        assert_eq!(
            reads(),
            reads_before + 1,
            "the queue bound stops the walk before it reads any queued child's collection"
        );
    }
}
