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
/// reaches it. One row in `docs/LIMITS.md`.
const MAX_WALK_FOLDERS: usize = 65_536;

/// The most item rows one response job's bulk walk collects
/// (`region.response-walk-items`): the rows the walk's packets accumulate
/// before the frame delivers them. The same value as the give's and
/// `iar.walk-items`.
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
    // not catch here, but Ferroan's client answers `Err` for a transport
    // failure and the give worker reads that as the null the connector's caught
    // failures answer; either way the arm alerts and returns (350-353).
    let trash = match inventory
        .folder_for_type(job.actor, FOLDER_TYPE_TRASH)
        .await
    {
        Ok(Some(folder)) => folder,
        Ok(None) => return ResponseOutcome::Alert(TRASH_NOT_FOUND.to_owned()),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the trash-folder read failed for {}: {error}; the pin's connector answers null",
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
        folder_branch(actor, session, destination, inventory).await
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
            "ferroan-region: the move of item {} failed: {error}; the pin ignores the answer and sends the update",
            item.id
        );
    }
    ResponseOutcome::Moved {
        create_update: Some(create_update_item(&item, destination)),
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
                "ferroan-region: the move of folder {} failed: {error}; the pin ignores the answer and walks it",
                moved.id
            );
        }
    }
    // 384/339: `SendBulkUpdateInventory(folder, folder.ID)`.
    match walk_moved(actor, &moved, inventory).await {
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

/// `SendInventoryItemCreateUpdate`'s item (371, 325): the fields the packet
/// reads off the moved `InventoryItemBase` (`LLClientView.cs` 2879-2907), with
/// the folder the move put it in. Everything else is the stored item's, and the
/// CRC the packet computes is `create_update_packet`'s over these.
fn create_update_item(item: &InvItem, folder: Uuid) -> CreateUpdateItem {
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
        if visited.len() > MAX_WALK_FOLDERS {
            refuse(
                REGION_RESPONSE_WALK_FOLDERS,
                Kind::Hard,
                MAX_WALK_FOLDERS as u64,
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
        if items_total > MAX_WALK_ITEMS {
            refuse(
                REGION_RESPONSE_WALK_ITEMS,
                Kind::Hard,
                MAX_WALK_ITEMS as u64,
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
            if stack.len() >= MAX_WALK_FOLDERS {
                refuse(
                    REGION_RESPONSE_WALK_FOLDERS,
                    Kind::Hard,
                    MAX_WALK_FOLDERS as u64,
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
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use ferroan_scene::inventory_transfer::{
        DIALOG_INVENTORY_DECLINED, DIALOG_TASK_INVENTORY_ACCEPTED, ITEM_OR_FOLDER_NOT_FOUND,
        ResponseJob, ResponseOutcome, TRASH_NOT_FOUND,
    };
    use uuid::Uuid;

    use super::{InventoryClient, decline, task_accept};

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
        /// The `GETFOLDERFORTYPE` answer (the trash); empty answers
        /// `RESULT False`, the null the arm alerts on (350-353).
        trash: Arc<Mutex<Option<String>>>,
        /// The `GETITEM` answers by item id; an id the map lacks answers
        /// `RESULT False`, the connector's null (536-561).
        items: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The `GETFOLDER` answers by folder id; an id the map lacks answers
        /// `RESULT False`, the null the connector folds a refusal into
        /// (630-650).
        folders: Arc<Mutex<HashMap<Uuid, String>>>,
        /// The `GETFOLDERCONTENT` answers by folder id; an id the map lacks
        /// answers the empty collection.
        contents: Arc<Mutex<HashMap<Uuid, String>>>,
        /// Folder ids whose `GETFOLDERCONTENT` answers `RESULT False` — the
        /// refusal the pin's null dereference at 2738 throws on.
        refused: Arc<Mutex<Vec<Uuid>>>,
        recorded: Arc<Mutex<Vec<String>>>,
    }

    impl MockResponse {
        fn new() -> Self {
            Self {
                trash: Arc::new(Mutex::new(None)),
                items: Arc::new(Mutex::new(HashMap::new())),
                folders: Arc::new(Mutex::new(HashMap::new())),
                contents: Arc::new(Mutex::new(HashMap::new())),
                refused: Arc::new(Mutex::new(Vec::new())),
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
                    let reply = if body.contains("METHOD=GETITEM") {
                        let id = form_uuid(&body, "ID");
                        lock(&mock.items)
                            .get(&id)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false))
                    } else if body.contains("METHOD=GETFOLDERFORTYPE") {
                        lock(&mock.trash).clone().unwrap_or_default()
                    } else if body.contains("METHOD=GETFOLDERCONTENT") {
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
                        let folder = form_uuid(&body, "ID");
                        lock(&mock.folders)
                            .get(&folder)
                            .cloned()
                            .unwrap_or_else(|| result_reply(false))
                    } else {
                        // MOVEITEMS, MOVEFOLDER and anything else: the pin
                        // discards the answer, so this is always true.
                        result_reply(true)
                    };
                    (axum::http::StatusCode::OK, reply)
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
    /// move the service already took stays (the pin's throw at 2738).
    #[tokio::test]
    async fn a_refused_walk_collection_stops_the_job() {
        let mock = MockResponse::new();
        *lock(&mock.trash) = Some(getfolder_reply(TRASH, Uuid::nil(), 14));
        lock(&mock.folders).insert(COPY_FOLDER, getfolder_reply(COPY_FOLDER, OBJECT_FOLDER, 6));
        lock(&mock.refused).push(COPY_FOLDER);
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&job(DIALOG_INVENTORY_DECLINED, COPY_FOLDER, None), &client).await;
        assert!(
            mock.methods().contains(&&"METHOD=MOVEFOLDER".to_string()),
            "the move ran before the walk stopped"
        );
        assert!(
            matches!(outcome, ResponseOutcome::Stopped),
            "a refused collection stops the job: {outcome:?}"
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

    /// Q665: the fixture's own plain decline through the worker. The mock is
    /// seeded under the ids the recording was made over — the acceptor's copy
    /// under the fixture's object folder — and the comparison is the
    /// recording's own: the call order, the move's principal, id and
    /// destination as the pin made them, and the create-update's folder. The
    /// literal tests above carry the same shapes against their own constants;
    /// this is the recording's copy of them, so a worker that queried, moved
    /// or reported anything else fails here.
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
        lock(&mock.items).insert(copy, owned_item_reply(copy, OBJECT_FOLDER, actor));
        let (_base, client) = mock_service(mock.clone()).await;
        let outcome = decline(&fixture_job(DIALOG_INVENTORY_DECLINED, copy, None), &client).await;
        assert_eq!(
            mock.methods(),
            recorded_response_calls(&case),
            "the pin's decline order"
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
        assert!(bulk.is_empty(), "the item branch sends no bulk walk");
        let item = create_update.expect("the item branch sends a create-update");
        assert_eq!(item.item_id, ids[1]);
        assert_eq!(item.folder, ids[2], "the update carries the moved folder");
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

    /// Q665: the fixture's folder decline through the worker — the item read
    /// misses, the folder read finds the copy, the folder moves under the
    /// trash with its own owner as the principal (379-383), and the walk runs
    /// over the empty copy with the folder's own id as the transaction (384).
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
            assert!(
                matches!(&outcome, ResponseOutcome::Alert(text) if *text == want),
                "{name}: the worker alerts the recording's own string: {outcome:?}"
            );
        }
    }
}
