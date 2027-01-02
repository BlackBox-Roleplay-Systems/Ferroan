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
//   Source/OpenSim.Region.CoreModules/Avatar/Inventory/Archiver/InventoryArchiverModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/EventQueue/EventQueueGetHandlers.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `UpdateClientWithLoadedNodes` (Q683, row P5.67a): the owner's client
//! receives the nodes an IAR load placed, while the owner is logged in.
//!
//! The pin's method (`InventoryArchiverModule.cs` 593–616) returns on an
//! empty dictionary, walks its scenes for the owner's presence, and at the
//! first seat where the presence exists and is not a child agent sends every
//! loaded node to that client in dictionary order and stops.
//! `SendBulkUpdateInventory` (`LLClientView.cs` 2843–2853) splits the node
//! by type: an item rides to the event queue as one LLSD event
//! (`EventQueueGetHandlers.cs` 466–516), queued here under the caller name
//! `iar-bulk-update`; a folder rides the packet walk
//! (`LLClientView.cs` 2692–2780), which [`ferroan_scene::iar::folder_packets`]
//! reproduces. Every node draws its own `UUID.Random()` transaction, as the
//! pin does when the console command passes none — one transaction per
//! folder walk, one per item event.
//!
//! The drive is not wired to a console yet — the production inventory and
//! account adapters are a follow-up row — so it takes the pieces the wiring
//! will hold: the frame, the caps registry, the inventory client and the
//! load's own [`LoadedNode`] list, in the load's order. The pin's dictionary
//! holds the placed nodes themselves; the drive reads each one back through
//! the service the load wrote to, and a read that fails stops the push the
//! way the pin's escaping exception stops its loop: the nodes after it go
//! out with the next load, not half-way.
//!
//! A folder's *contents* read is a different read from a node's, and it has two
//! answers the walk tells apart. `XInventoryServicesConnector.GetFolderContent`
//! 201–237 answers null at 215–216 and at 215–216 only, when `CheckReturn` is
//! false, and catches a timeout, a connection failure, an HTTP error status or an
//! unparseable reply at 231–234 to return the collection 203–208 built, which for
//! a read that never parsed is the empty one. The plural read this drive goes
//! through, `GetMultipleFoldersContent` 239–326, has the same two faces at
//! 248–249 and 320–323. So a **refused** read stops the walk under
//! `FetchTreeError::Refused` and a **failed** one gives that folder an empty
//! collection and goes on: 2730 has already added the folder's block by the time
//! 2738 reads its contents, so the push carries the folder with nothing in it and
//! the walk continues into the folders that collection named before the read
//! failed. Q907's review asked for that split in `crate::offer_drive`, and it is
//! made here rather than per caller because at the pin the two walks are the one
//! code at 2726–2776 and a failed read there drops nothing either.

use std::collections::HashMap;
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;

use ferroan_client::CapsRegistry;
use ferroan_diag::{IAR_WALK_FOLDERS, IAR_WALK_ITEMS, Kind, refuse};
use ferroan_scene::TerrainFrame;
use ferroan_scene::iar::{
    FolderContents, IarFolderContents, LoadedNode, NodeKind, PushFolder, PushItem, folder_packets,
    item_event,
};
use uuid::Uuid;

use crate::inventory::{Collection, InvFolder, InvItem, InventoryClient};

/// The caller name the limit readout shows for one queued event.
const CALLER: &str = "iar-bulk-update";

/// The route the two walk ceilings report under, which is the drive's own name and not
/// the caller's: `iar.walk-folders` and `iar.walk-items` are this walk's bounds and
/// [`crate::offer_drive`] names its own when it runs the same walk for an offer.
const ROUTE: &str = "iar";

/// `UpdateClientWithLoadedNodes` for one owner: the presence gate, then one
/// push per loaded node in the load's order.
pub async fn update_client_with_loaded_nodes(
    frame: &Arc<TerrainFrame>,
    caps: &CapsRegistry,
    inventory: &InventoryClient,
    agent: Uuid,
    nodes: &[LoadedNode],
) {
    // `loadedNodes.Count == 0` returns before the pin looks for a seat.
    if nodes.is_empty() {
        return;
    }
    // The pin loops its scenes and takes the first seat whose presence
    // exists and is not a child agent, then breaks. The frame holds one
    // seat per agent, so the query answers that seat directly. A stopped
    // frame answers no seat: the drive reads that as an empty scene list
    // and leaves, logging the refusal.
    let present = match frame.iar_present(agent) {
        Ok(query) => query.wait().await.unwrap_or(false),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the frame refused the presence query for {agent}: {error}"
            );
            return;
        }
    };
    if !present {
        return;
    }
    for node in nodes {
        let pushed = match node.kind {
            NodeKind::Item => push_item_node(caps, inventory, agent, node).await,
            NodeKind::Folder => push_folder_node(frame, inventory, agent, node).await,
        };
        if !pushed {
            // The pin's exception leaves the loop: the nodes after the
            // failed one are not pushed by this call.
            return;
        }
    }
}

/// One loaded item: read it back, build the event the caps module would
/// build, and queue it. `false` stops the drive, as the pin's escaping
/// exception does.
async fn push_item_node(
    caps: &CapsRegistry,
    inventory: &InventoryClient,
    agent: Uuid,
    node: &LoadedNode,
) -> bool {
    let item = match inventory.get_item(agent, node.id).await {
        Ok(Some(item)) => item,
        Ok(None) => {
            tracing::warn!(
                "ferroan-region: the inventory service has no loaded item {id} of {agent}",
                id = node.id
            );
            return false;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the inventory service failed for loaded item {id} of {agent}: {error}",
                id = node.id
            );
            return false;
        }
    };
    let push = push_item(&item);
    // `transationID ?? UUID.Random()` (EventQueueGetHandlers 474): the
    // console command passes none, so every item draws its own.
    let event = item_event(agent, &push, Uuid::new_v4());
    if let Err(error) = caps.enqueue_raw_for(agent, &event, CALLER) {
        // The queue closed under the drive — the viewer left between the
        // gate and the push. The pin's queue has no such failure; the node
        // is lost here exactly as it would be unpolled there.
        tracing::warn!(
            "ferroan-region: the bulk-update event for loaded item {id} was not queued for {agent}: {error}",
            id = node.id
        );
    }
    true
}

/// One loaded folder: the walk's packets over the folder's contents, all
/// carrying one transaction. `false` stops the drive.
async fn push_folder_node(
    frame: &Arc<TerrainFrame>,
    inventory: &InventoryClient,
    agent: Uuid,
    node: &LoadedNode,
) -> bool {
    let root = match inventory.folder(agent, node.id).await {
        Ok(Some(folder)) => push_folder(&folder),
        Ok(None) => {
            tracing::warn!(
                "ferroan-region: the inventory service has no loaded folder {id} of {agent}",
                id = node.id
            );
            return false;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the inventory service failed for loaded folder {id} of {agent}: {error}",
                id = node.id
            );
            return false;
        }
    };
    let mut tree = match fetch_tree(
        inventory,
        agent,
        node.id,
        MAX_WALK_FOLDERS,
        MAX_WALK_ITEMS,
        ROUTE,
    )
    .await
    {
        Ok(tree) => tree,
        Err(FetchTreeError::Refused) => {
            // 215-216's `CheckReturn` false is the one null the connector
            // answers, and the pin's walk dereferences it at 2739 and throws,
            // so the push fails instead of sending a partial walk. A read that
            // *failed* is not here: `fetch_tree` walked it empty and went on.
            tracing::warn!(
                "ferroan-region: the inventory service refused the contents of loaded folder {id} of {agent}; the pin's walk throws and the push stops",
                id = node.id
            );
            return false;
        }
        Err(FetchTreeError::TooManyFolders) => {
            // `refuse` has already reported `iar.walk-folders`; the push
            // fails as the service failure does, without a partial walk.
            tracing::warn!(
                "ferroan-region: the walk of loaded folder {id} of {agent} passed the folder ceiling and was not posted",
                id = node.id
            );
            return false;
        }
        Err(FetchTreeError::TooManyItems) => {
            // `refuse` has already reported `iar.walk-items`; the push
            // fails as the folder ceiling's does, without a partial walk.
            tracing::warn!(
                "ferroan-region: the walk of loaded folder {id} of {agent} passed the item ceiling and was not posted",
                id = node.id
            );
            return false;
        }
    };
    // `SendBulkUpdateInventoryFolder` (2692–2719) draws the transaction
    // once, and every packet of the walk carries it.
    let packets = folder_packets(agent, &root, &mut tree, Uuid::new_v4());
    if let Err(error) = frame.iar_bulk_update(agent, packets) {
        tracing::warn!(
            "ferroan-region: the bulk-update walk of loaded folder {id} was not posted for {agent}: {error}",
            id = node.id
        );
    }
    true
}

/// The walk's collections, fetched breadth-first: the pin's walk reads
/// `GetFolderContent` per folder as it goes, and the drive reads the same
/// collections up front because the walk is synchronous and the service is
/// not. The packets do not depend on the read order, and the fetch covers
/// exactly the folders the walk visits: every subfolder it discovers is one
/// it fetches. Both counts are bounded — the folder count and the item total
/// the collected collections name — because the packets the walk builds from
/// them accumulate in one `Vec` before the frame delivers them. `route` names the
/// caller in both ceilings' readouts, because the walk belongs to whoever asked for
/// it and not to the module that first wrote it.
pub(crate) async fn fetch_tree(
    inventory: &InventoryClient,
    agent: Uuid,
    root: Uuid,
    max_folders: usize,
    max_items: usize,
    route: &str,
) -> Result<WalkTree, FetchTreeError> {
    let mut contents: HashMap<Uuid, FolderContents> = HashMap::new();
    let mut items = 0usize;
    let mut pending = vec![root];
    while let Some(folder) = pending.pop() {
        if contents.contains_key(&folder) {
            continue;
        }
        // Three answers, and the pin's walk tells them apart at the one line that
        // reads the collection, `LLClientView.cs` 2738's read and 2739's `contents.Items`.
        // `GetFolderContent` (`XInventoryServicesConnector.cs` 201-237) answers
        // null at 215-216 and at 215-216 only — when `CheckReturn` is false. A
        // timeout, a connection failure, an HTTP error status or an unparseable
        // reply is caught at 231-234 and 236 returns the collection 203-208 built,
        // which for a read that never parsed is the empty one. So a refusal throws
        // and every other answer leaves the folder with nothing in it: the folder
        // block 2730 already added is still sent and the walk still goes on to the
        // folders the collection named before the read failed.
        //
        // `GetMultipleFoldersContent` (239-326) is the call this reads through, and
        // it has the same two faces: null only at 248-249's `CheckReturn`, and a
        // `catch` at 320-323 whose 325 returns the array 241 built — all nulls when
        // the request itself raised. A null *slot* is that array's answer for a
        // folder the reply named nothing about, which the singular read answers as
        // an empty collection too, so all three of those become one empty
        // collection here and only `Ok(None)` ends the walk.
        let collection = match inventory.folders_content(agent, &[folder]).await {
            Ok(None) => return Err(FetchTreeError::Refused),
            Ok(Some(collections)) => collections
                .into_iter()
                .next()
                .flatten()
                .unwrap_or_else(|| empty_collection(folder, agent)),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the inventory service failed reading the contents of folder {folder} of {agent}: {error}; the connector caught it and answered the empty collection 203-208 built, so the folder is walked empty and the walk goes on"
                );
                empty_collection(folder, agent)
            }
        };
        pending.extend(collection.folders.iter().map(|sub| sub.id));
        let mapped = folder_contents(&collection);
        items = items.saturating_add(mapped.items.len());
        contents.insert(folder, mapped);
        if contents.len() > max_folders {
            // The service is outside input: a chain of new folder ids could
            // go on forever, and the drive reads the whole tree before the
            // walk starts. Past the ceiling the push fails as the
            // null-collection refusal does, after the id reports once.
            refuse(
                IAR_WALK_FOLDERS,
                Kind::Hard,
                max_folders as u64,
                contents.len() as u64,
                route,
            );
            return Err(FetchTreeError::TooManyFolders);
        }
        if items > max_items {
            // The item half of the same accumulation: this read's rows are
            // bounded per reply by `inventory.reply`'s bytes and nowhere by
            // a row count, and a walk collects up to `max_folders` replies,
            // so the packet `Vec` the walk would build is unbounded without
            // this ceiling. Past it the push fails as the folder ceiling's
            // does, after the id reports once.
            refuse(
                IAR_WALK_ITEMS,
                Kind::Hard,
                max_items as u64,
                items as u64,
                route,
            );
            return Err(FetchTreeError::TooManyItems);
        }
    }
    Ok(WalkTree { contents })
}

/// The largest folder count one walk collects: the same value as
/// `iar.load-folders`, the most folders a single IAR load can place, so a
/// walk of a legitimately loaded tree never reaches it. One row in
/// `docs/LIMITS.md` (`iar.walk-folders`).
pub(crate) const MAX_WALK_FOLDERS: usize = 65_536;

/// The largest item count one walk collects: the same value as
/// `iar.load-items`, the most items a single IAR load can place, so a walk
/// of a legitimately loaded tree never reaches it. One row in
/// `docs/LIMITS.md` (`iar.walk-items`).
pub(crate) const MAX_WALK_ITEMS: usize = 65_536;

/// Why a walk's collection fetch stopped.
///
/// A service that *failed* a read is not one of these. `GetFolderContent`
/// (`XInventoryServicesConnector.cs` 201-237) catches what a timeout, a connection
/// failure, an error status or an unparseable reply raises at 231-234 and answers
/// the empty collection 236 returns, so the walk reads that collection and goes on;
/// only the refusal below ends it. [`give_drive`](crate::give_drive) draws the same
/// line at the same two answers for the give's own walk.
#[derive(Debug)]
pub(crate) enum FetchTreeError {
    /// `CheckReturn` was false (215-216), the only null `GetFolderContent` answers
    /// and the one the pin's walk dereferences at `LLClientView.cs` 2739 and throws
    /// on. The caller posts nothing, for either offer dialog.
    Refused,
    /// The service named more folders than the ceiling allows.
    TooManyFolders,
    /// The collected collections named more items than the ceiling allows.
    TooManyItems,
}

/// The collection the pin's connector answers when the read raised and its
/// `catch` at 231-234 ran: the one 203-208 built before the request, with the
/// principal it was built for and nothing in it.
fn empty_collection(folder: Uuid, owner: Uuid) -> Collection {
    Collection {
        folder_id: folder,
        owner_id: owner,
        version: -1,
        folders: Vec::new(),
        items: Vec::new(),
    }
}

/// The fetched collections behind the walk's synchronous read.
#[derive(Debug)]
pub(crate) struct WalkTree {
    contents: HashMap<Uuid, FolderContents>,
}

impl IarFolderContents for WalkTree {
    fn folder_content(&mut self, _agent: Uuid, folder: Uuid) -> FolderContents {
        match self.contents.remove(&folder) {
            Some(contents) => contents,
            None => {
                // Every folder the fetch covered reads once — the
                // collection is removed as it is read — so a second read
                // of the same id is either a cycle closing (the pin's
                // native recursion stack-overflows there) or a read
                // outside the fetched set, a drive bug. Either way the
                // walk continues with the empty collection rather than
                // panicking in the frame's caller.
                tracing::warn!(
                    "ferroan-region: the walk read folder {folder}, which the fetch did not cover"
                );
                FolderContents::default()
            }
        }
    }
}

/// One collection as the walk reads it: the items and the subfolders in the
/// service's order, which is the storage order the pin's walk takes them
/// from.
fn folder_contents(collection: &Collection) -> FolderContents {
    FolderContents {
        items: collection.items.iter().map(push_item).collect(),
        folders: collection.folders.iter().map(push_folder).collect(),
    }
}

/// `InventoryItemBase` to the fields both bulk-update paths read — the same
/// mapping the create-update reply makes: the creator text parsed as the
/// uuid and zero when it does not parse, and the `(sbyte)` casts.
pub(crate) fn push_item(item: &InvItem) -> PushItem {
    PushItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        creator_id: Uuid::parse_str(&item.creator_id).unwrap_or_default(),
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

/// `InventoryFolderBase` to the fields the folder block reads, with the
/// `(sbyte)` cast the pin's block makes.
pub(crate) fn push_folder(folder: &InvFolder) -> PushFolder {
    PushFolder {
        id: folder.id,
        parent: folder.parent_id,
        type_: folder.type_code as i8,
        name: folder.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::terse::ViewerFeed;
    use ferroan_scene::{AvatarLook, AvatarPacket, DeleteRights, Presence, ViewerLink};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    // The owner and the tree the mock service serves: a root with an empty
    // subfolder, a Loot folder of seven items with a Deep folder of two, and
    // one loaded item the walk never visits. The ids keep the fixture's
    // shape so a wrong read names the wrong node.
    fn agent() -> Uuid {
        Uuid::from_u128(0x683)
    }
    fn root() -> Uuid {
        Uuid::from_u128(0x683_0001)
    }
    fn loot() -> Uuid {
        Uuid::from_u128(0x683_0002)
    }
    fn deep() -> Uuid {
        Uuid::from_u128(0x683_0003)
    }
    fn empty_folder() -> Uuid {
        Uuid::from_u128(0x683_0004)
    }
    fn loose_item() -> Uuid {
        Uuid::from_u128(0x683_0005)
    }
    fn loot_item(slot: u128) -> Uuid {
        Uuid::from_u128(0x683_1000 + slot)
    }
    fn deep_item(slot: u128) -> Uuid {
        Uuid::from_u128(0x683_2000 + slot)
    }
    fn asset(slot: u128) -> Uuid {
        Uuid::from_u128(0x683_8000 + slot)
    }

    /// One served folder: its row, its items in storage order and its
    /// subfolders in storage order.
    struct Served {
        folder: InvFolder,
        items: Vec<InvItem>,
        subfolders: Vec<InvFolder>,
    }

    struct MockInventory {
        served: HashMap<Uuid, Served>,
        /// The item the load placed in no folder, served by `GETITEM`.
        loose: Option<InvItem>,
        calls: Mutex<Vec<String>>,
        count: AtomicUsize,
    }

    fn served_tree() -> MockInventory {
        let owner = agent();
        let folder = |id: Uuid, parent: Uuid, name: &str| InvFolder {
            id,
            parent_id: parent,
            name: name.to_owned(),
            type_code: -1,
            version: 1,
            owner,
        };
        let item = |id: Uuid, folder: Uuid, name: &str, slot: u128| InvItem {
            id,
            asset_id: asset(slot),
            folder,
            name: name.to_owned(),
            description: format!("the {name} description"),
            asset_type: 1,
            inv_type: 1,
            current_permissions: 0x1000_0000 + slot as u32,
            next_permissions: 0x2000_0000 + slot as u32,
            everyone_permissions: 0x3000_0000 + slot as u32,
            base_permissions: 0x4000_0000 + slot as u32,
            group_permissions: 0x5000_0000 + slot as u32,
            flags: 0x0020_0000 + slot as u32,
            creator_id: Uuid::from_u128(0x683_9000 + slot).to_string(),
            creator_data: String::new(),
            owner,
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 0,
            sale_type: 0,
            creation_date: 1_700_000_000 + slot as i32,
            experience_id: Uuid::nil(),
        };
        let mut served: HashMap<Uuid, Served> = HashMap::new();
        served.insert(
            root(),
            Served {
                folder: folder(root(), Uuid::nil(), "My Inventory"),
                items: Vec::new(),
                subfolders: vec![
                    folder(loot(), root(), "Loot"),
                    folder(empty_folder(), root(), "Empty"),
                ],
            },
        );
        served.insert(
            loot(),
            Served {
                folder: folder(loot(), root(), "Loot"),
                items: (0..7)
                    .map(|slot| item(loot_item(slot), loot(), &format!("LootItem{slot}"), slot))
                    .collect(),
                subfolders: vec![folder(deep(), loot(), "Deep")],
            },
        );
        served.insert(
            deep(),
            Served {
                folder: folder(deep(), loot(), "Deep"),
                items: (0..2)
                    .map(|slot| {
                        item(
                            deep_item(slot),
                            deep(),
                            &format!("DeepItem{slot}"),
                            100 + slot,
                        )
                    })
                    .collect(),
                subfolders: Vec::new(),
            },
        );
        served.insert(
            empty_folder(),
            Served {
                folder: folder(empty_folder(), root(), "Empty"),
                items: Vec::new(),
                subfolders: Vec::new(),
            },
        );
        MockInventory {
            served,
            loose: Some(item(loose_item(), loot(), "LooseItem", 0x55)),
            calls: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        }
    }

    impl MockInventory {
        fn record(&self, call: String) {
            self.calls.lock().unwrap().push(call);
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }

        /// The method's `ID`/`FOLDERS` field, and the reply the served tree
        /// answers.
        fn reply(&self, body: &str) -> String {
            let method = form_field(body, "METHOD");
            let id = Uuid::parse_str(&form_field(body, "ID")).unwrap_or_default();
            let folders = form_field(body, "FOLDERS");
            self.record(format!("{method}:{id}:{folders}"));
            let owner = agent();
            match method.as_str() {
                "GETFOLDER" => {
                    let Some(served) = self.served.get(&id) else {
                        return result_reply(false);
                    };
                    format!(
                        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List">{}</folder></ServerResponse>"#,
                        folder_xml(&served.folder)
                    )
                }
                "GETITEM" => {
                    if let Some(item) = &self.loose
                        && item.id == id
                    {
                        return item_reply(item);
                    }
                    for served in self.served.values() {
                        if let Some(item) = served.items.iter().find(|item| item.id == id) {
                            return item_reply(item);
                        }
                    }
                    result_reply(false)
                }
                "GETMULTIPLEFOLDERSCONTENT" => {
                    let folder_id = Uuid::parse_str(folders.split(',').next().unwrap_or_default())
                        .unwrap_or_default();
                    let Some(served) = self.served.get(&folder_id) else {
                        return result_reply(false);
                    };
                    let folders_tag = if served.subfolders.is_empty() {
                        r#"<FOLDERS type="List" />"#.to_owned()
                    } else {
                        let rows = served
                            .subfolders
                            .iter()
                            .enumerate()
                            .map(|(index, sub)| {
                                format!(
                                    r#"<folder_{index} type="List">{}</folder_{index}>"#,
                                    folder_xml(sub)
                                )
                            })
                            .collect::<String>();
                        format!(r#"<FOLDERS type="List">{rows}</FOLDERS>"#)
                    };
                    let items_tag = if served.items.is_empty() {
                        r#"<ITEMS type="List" />"#.to_owned()
                    } else {
                        let rows = served
                            .items
                            .iter()
                            .enumerate()
                            .map(|(index, item)| {
                                format!(
                                    r#"<item_{index} type="List">{}</item_{index}>"#,
                                    item_xml(item)
                                )
                            })
                            .collect::<String>();
                        format!(r#"<ITEMS type="List">{rows}</ITEMS>"#)
                    };
                    format!(
                        r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><F_{folder_id} type="List"><FID>{folder_id}</FID><OWNER>{owner}</OWNER><VERSION>1</VERSION>{folders_tag}{items_tag}</F_{folder_id}></ServerResponse>"#
                    )
                }
                _ => result_reply(false),
            }
        }
    }

    fn form_field(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    fn result_reply(success: bool) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>"#,
            if success { "True" } else { "False" }
        )
    }

    fn item_reply(item: &InvItem) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List">{}</item></ServerResponse>"#,
            item_xml(item)
        )
    }

    fn folder_xml(folder: &InvFolder) -> String {
        format!(
            "<ParentID>{parent}</ParentID><Type>{type_code}</Type><Version>{version}</Version><Name>{name}</Name><Owner>{owner}</Owner><ID>{id}</ID>",
            parent = folder.parent_id,
            type_code = folder.type_code,
            version = folder.version,
            name = folder.name,
            owner = folder.owner,
            id = folder.id,
        )
    }

    fn item_xml(item: &InvItem) -> String {
        format!(
            "<ID>{id}</ID><AssetID>{asset_id}</AssetID><Name>{name}</Name><Description>{description}</Description><Owner>{owner}</Owner><Folder>{folder}</Folder><CreatorId>{creator_id}</CreatorId><CreatorData></CreatorData><NextPermissions>{next_permissions}</NextPermissions><CurrentPermissions>{current_permissions}</CurrentPermissions><BasePermissions>{base_permissions}</BasePermissions><EveryOnePermissions>{everyone_permissions}</EveryOnePermissions><GroupPermissions>{group_permissions}</GroupPermissions><GroupID>{group_id}</GroupID><GroupOwned>{group_owned}</GroupOwned><SalePrice>{sale_price}</SalePrice><SaleType>{sale_type}</SaleType><Flags>{flags}</Flags><CreationDate>{creation_date}</CreationDate><InvType>{inv_type}</InvType><AssetType>{asset_type}</AssetType>",
            id = item.id,
            asset_id = item.asset_id,
            name = item.name,
            description = item.description,
            owner = item.owner,
            folder = item.folder,
            creator_id = item.creator_id,
            next_permissions = item.next_permissions,
            current_permissions = item.current_permissions,
            base_permissions = item.base_permissions,
            everyone_permissions = item.everyone_permissions,
            group_permissions = item.group_permissions,
            group_id = item.group_id,
            group_owned = if item.group_owned { "true" } else { "false" },
            sale_price = item.sale_price,
            sale_type = item.sale_type,
            flags = item.flags,
            creation_date = item.creation_date,
            inv_type = item.inv_type,
            asset_type = item.asset_type,
        )
    }

    /// The frame, the feed and the caps registry a drive run needs, with the
    /// owner attached and logged in unless the case says otherwise.
    struct Harness {
        frame: Arc<TerrainFrame>,
        feed: Arc<ViewerFeed>,
        caps: CapsRegistry,
        mock: Arc<MockInventory>,
    }

    /// The mock `xinventory` service on a loopback port — the harness and
    /// the collection tests both need it without the frame.
    async fn serve_mock(mock: Arc<MockInventory>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let route_mock = Arc::clone(&mock);
        let app = axum::Router::new().route(
            "/xinventory",
            axum::routing::post(move |request: axum::extract::Request| {
                let mock = Arc::clone(&route_mock);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    mock.count.fetch_add(1, Ordering::SeqCst);
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    let reply = mock.reply(&body);
                    (axum::http::StatusCode::OK, reply)
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base
    }

    async fn harness(attach_owner: bool) -> (Harness, String) {
        harness_with(served_tree(), attach_owner).await
    }

    async fn harness_with(mock: MockInventory, attach_owner: bool) -> (Harness, String) {
        let mock = Arc::new(mock);
        let base = serve_mock(Arc::clone(&mock)).await;

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let feed = frame.new_feed();
        let caps = CapsRegistry::new("http://127.0.0.1:9").unwrap();
        caps.register_agent(&format!("/CAPS/{}0000/", agent()), agent())
            .unwrap();
        if attach_owner {
            frame
                .attach(
                    agent(),
                    ViewerLink {
                        feed: Arc::clone(&feed),
                        seeds_sent: Arc::new(AtomicBool::new(false)),
                        circuit_open: Arc::new(AtomicBool::new(true)),
                        look: Arc::new(AvatarLook {
                            outfit: Default::default(),
                            first_name: "Percy".into(),
                            last_name: "Shelley".into(),
                            title: String::new(),
                            visual_params: vec![1],
                            texture: vec![2],
                            height: 1.9,
                            hover: 0.0,
                        }),
                        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                        rights: DeleteRights::default(),
                        god: ferroan_scene::GodController::default(),
                    },
                )
                .unwrap()
                .wait()
                .await
                .unwrap();
            let pose = Presence {
                position: [96.0, 96.0, 20.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0, 0.0, 0.0],
                control_flags: 0,
                draw_distance: 255.0,
            };
            frame
                .post_login(agent(), pose, Uuid::nil())
                .unwrap()
                .wait()
                .await
                .unwrap();
            // The arrival is what makes the seat a root agent: a login pose
            // holds the actor until the arrival packet samples it, and the
            // pin's `!IsChildAgent` reads a not-yet-rooted presence as a
            // child (`ScenePresence.cs` 1001, 1185, 1484).
            frame
                .arrive(agent(), pose, [1.0, 0.0, 0.0])
                .unwrap()
                .wait()
                .await
                .unwrap();
        }
        (
            Harness {
                frame,
                feed,
                caps,
                mock: Arc::clone(&mock),
            },
            base,
        )
    }

    fn client(base: &str) -> InventoryClient {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        InventoryClient::new(base, http).expect("the client builds from the base url")
    }

    fn loaded_nodes() -> Vec<LoadedNode> {
        vec![
            LoadedNode {
                id: loot(),
                kind: NodeKind::Folder,
                name: "Loot".to_owned(),
            },
            LoadedNode {
                id: loose_item(),
                kind: NodeKind::Item,
                name: "LooseItem".to_owned(),
            },
        ]
    }

    /// Poll `source` until `enough` items have been taken, or `budget` has run
    /// out, and return everything taken.
    ///
    /// Every poll's result is **appended**, never assigned. The feed drains:
    /// `ViewerFeed::take_avatar_packets` hands out the oldest packets and
    /// removes them (`AvatarPackets::take` drains the waiting deque,
    /// `crates/ferroan-scene/src/avatars.rs`), so a delivery that straddles two
    /// polls would lose the part the first poll already took the moment the
    /// second poll's result replaced it. `enough` is the count the caller
    /// asserts, so the wait cannot stop short of the assertion it feeds.
    async fn drain_until<T, F>(
        enough: usize,
        interval: Duration,
        budget: Duration,
        mut source: F,
    ) -> Vec<T>
    where
        F: FnMut() -> Vec<T>,
    {
        let deadline = tokio::time::Instant::now() + budget;
        let mut taken = Vec::new();
        loop {
            taken.extend(source());
            if taken.len() >= enough || tokio::time::Instant::now() >= deadline {
                return taken;
            }
            tokio::time::sleep(interval).await;
        }
    }

    /// The feed's bulk-update packets, in order; the other kinds an arrival
    /// queues stay out of the comparison.
    fn bulk_packets(feed: &ViewerFeed) -> Vec<ferroan_protocol::msgs::BulkUpdateInventory> {
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::BulkUpdate(packet) => Some(*packet),
                _ => None,
            })
            .collect()
    }

    /// A delivery that straddles two polls is taken whole. The feed drains, so
    /// the second poll returns what arrived after the first took its share;
    /// assigning each poll's result instead of appending it would leave this
    /// with the last poll's two items and drop the first poll's one.
    #[tokio::test]
    async fn a_delivery_that_straddles_two_polls_is_taken_whole() {
        let batches: Vec<Vec<u32>> = vec![vec![7], vec![8, 9], vec![]];
        let polled = std::cell::Cell::new(0usize);
        let taken = drain_until(
            3,
            Duration::from_millis(0),
            Duration::from_millis(200),
            || {
                let batch = batches.get(polled.get()).cloned().unwrap_or_default();
                polled.set(polled.get() + 1);
                batch
            },
        )
        .await;
        assert_eq!(
            taken,
            vec![7, 8, 9],
            "the second poll's items are appended to the first poll's, not put in its place; {} polls",
            polled.get()
        );
    }

    /// The owner is logged in as a plain agent: the folder node's walk goes
    /// out as the three packets the pin's walk sends over this tree, all
    /// carrying one transaction, and the item node queues its event. The
    /// event's bytes are the encoder's, rebuilt here from the transaction
    /// the drive drew and the item the service served, so a wrong node,
    /// mapping or gate fails the comparison.
    #[tokio::test]
    async fn the_logged_in_owner_receives_the_loaded_nodes() {
        let (harness, base) = harness(true).await;
        let inventory = client(&base);
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &loaded_nodes(),
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();

        // The delivery rides the frame thread, so the feed is polled the way
        // the take drive polls it; the failure message names where the drive
        // stopped by the service's own call log.
        let packets = drain_until(
            3,
            Duration::from_millis(50),
            Duration::from_secs(20),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert_eq!(
            packets.len(),
            3,
            "the walk's packets: five items, two, two — no block is left for a \
             flush because Deep's items packet consumed its block (the recorded \
             four-packet walk in the fixture carries the Empty folder's block); \
             service calls {:?}, queued events {}",
            harness.mock.calls(),
            harness.caps.queued_events(agent()).unwrap().len()
        );
        // The storage order the mock serves is LootItem0..6; the pin's walk
        // takes five from the end, then the rest from the end, then Deep's
        // two from the end after Deep's block.
        let item_ids = |index: usize| -> Vec<Uuid> {
            packets[index]
                .item_data
                .iter()
                .map(|block| block.item_id)
                .collect()
        };
        assert_eq!(
            item_ids(0),
            (2..=6u128).rev().map(loot_item).collect::<Vec<_>>(),
            "the first packet takes five from the end"
        );
        assert_eq!(
            item_ids(1),
            vec![loot_item(1), loot_item(0)],
            "the second carries the rest, from the end"
        );
        assert_eq!(
            item_ids(2),
            vec![deep_item(1), deep_item(0)],
            "Deep's items follow their folder's block"
        );
        let folder_ids = |index: usize| -> Vec<Uuid> {
            packets[index]
                .folder_data
                .iter()
                .map(|block| block.folder_id)
                .collect()
        };
        assert_eq!(
            folder_ids(0),
            vec![loot()],
            "the walk starts at the loaded folder"
        );
        assert_eq!(
            folder_ids(1),
            vec![loot()],
            "the rest of the items re-add it"
        );
        assert_eq!(
            folder_ids(2),
            vec![deep()],
            "Deep's block waits for its items"
        );
        let transaction = packets[0].agent_data.transaction_id;
        assert_ne!(
            transaction,
            Uuid::nil(),
            "the walk drew a random transaction"
        );
        for (index, packet) in packets.iter().enumerate() {
            assert_eq!(
                packet.agent_data.agent_id,
                agent(),
                "packet {index}: the agent"
            );
            assert_eq!(
                packet.agent_data.transaction_id, transaction,
                "packet {index}: one transaction for the whole walk"
            );
        }

        // The item node's event: the drive drew a transaction the test
        // cannot predict, so it reads it back out of the queued bytes and
        // rebuilds the event from the served item.
        let queued = harness.caps.queued_events(agent()).unwrap();
        assert_eq!(queued.len(), 1, "one event for the one loaded item");
        let event = &queued[0];
        let text = String::from_utf8_lossy(event).into_owned();
        let marker = "<key>TransactionID</key><uuid>";
        let start = text
            .find(marker)
            .unwrap_or_else(|| panic!("the queued event carries no TransactionID: {text}"))
            + marker.len();
        let drawn = Uuid::parse_str(&text[start..start + 36])
            .unwrap_or_else(|error| panic!("the drawn transaction is not a uuid: {error}"));
        assert_ne!(drawn, transaction, "the item drew its own transaction");
        let expected = item_event(
            agent(),
            &PushItem {
                item_id: loose_item(),
                asset_id: asset(0x55),
                folder: loot(),
                creator_id: Uuid::from_u128(0x683_9055),
                owner_id: agent(),
                group_id: Uuid::nil(),
                group_owned: false,
                base_mask: 0x4000_0055,
                owner_mask: 0x1000_0055,
                group_mask: 0x5000_0055,
                everyone_mask: 0x3000_0055,
                next_owner_mask: 0x2000_0055,
                asset_type: 1,
                inv_type: 1,
                flags: 0x0020_0055,
                sale_type: 0,
                sale_price: 0,
                name: "LooseItem".to_owned(),
                description: "the LooseItem description".to_owned(),
                // The mock stamps `1_700_000_000 + slot`, and the slot is the
                // hex `0x55` — eighty-five, not fifty-five.
                creation_date: 1_700_000_085,
            },
            drawn,
        );
        assert_eq!(event, expected.as_slice(), "the queued event differs");
    }

    /// No presence at all: the gate stops the drive before any node, and the
    /// service is never read.
    #[tokio::test]
    async fn an_absent_owner_receives_nothing_and_the_service_is_not_read() {
        let (harness, base) = harness(false).await;
        let inventory = client(&base);
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &loaded_nodes(),
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();
        // A short window, so "nothing arrived" is a wait that ended empty
        // rather than a read taken before delivery could happen.
        let received = drain_until(
            1,
            Duration::from_millis(25),
            Duration::from_millis(500),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert!(
            received.is_empty(),
            "the absent owner's client received {} packets",
            received.len()
        );
        assert!(
            harness.caps.queued_events(agent()).unwrap().is_empty(),
            "the absent owner's queue received an event"
        );
        assert_eq!(
            harness.mock.count.load(Ordering::SeqCst),
            0,
            "the drive read the service for an absent owner"
        );
    }

    /// A presence that is a child agent: the pin's `!IsChildAgent` gate
    /// refuses it exactly as it refuses the absent owner.
    #[tokio::test]
    async fn a_child_agent_receives_nothing() {
        let (harness, base) = harness(true).await;
        harness.frame.set_child(agent(), true).unwrap();
        harness.frame.frames().unwrap().wait().await.unwrap();
        let inventory = client(&base);
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &loaded_nodes(),
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();
        let received = drain_until(
            1,
            Duration::from_millis(25),
            Duration::from_millis(500),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert!(
            received.is_empty(),
            "the child agent's client received {} packets",
            received.len()
        );
        assert!(
            harness.caps.queued_events(agent()).unwrap().is_empty(),
            "the child agent's queue received an event"
        );
        assert_eq!(
            harness.mock.count.load(Ordering::SeqCst),
            0,
            "the drive read the service for a child agent"
        );
    }

    /// The refusal, which is the one answer that ends the walk.
    ///
    /// `GetFolderContent` (`XInventoryServicesConnector.cs` 201-237) answers null
    /// at 215-216 and at 215-216 only — when `CheckReturn` is false — and the
    /// pin's walk dereferences that null at `LLClientView.cs` 2739 and throws, so
    /// the caller posts nothing. The mock answers a folder it does not serve with
    /// `RESULT False`, which reads as that refusal.
    #[tokio::test]
    async fn a_refused_contents_read_ends_the_walk() {
        let mock = Arc::new(MockInventory {
            served: HashMap::new(),
            loose: None,
            calls: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        });
        let base = serve_mock(mock).await;
        let tree = fetch_tree(
            &client(&base),
            agent(),
            root(),
            MAX_WALK_FOLDERS,
            MAX_WALK_ITEMS,
            ROUTE,
        )
        .await;
        assert!(
            matches!(tree, Err(FetchTreeError::Refused)),
            "the service's refusal is the pin's null and ends the walk: {tree:?}"
        );
    }

    /// A read that *failed* is not the refusal, and this is the pair the
    /// review's FIX named: both used to fold into one `FetchTreeError::Service`
    /// and both stopped the push.
    ///
    /// The connector catches what `MakeRequest` raised — a timeout, a connection
    /// failure, an error status, an unparseable reply — at 231-234, and 236
    /// returns the collection 203-208 built, which for a read that never parsed is
    /// the empty one. So the folder is collected empty and the walk goes on: the
    /// pin sends 2730's folder block with no contents instead of throwing. An
    /// unreachable service is that transport failure, which `InventoryClient`
    /// answers `InventoryError::Transport` and the connector would have caught.
    #[tokio::test]
    async fn a_failed_contents_read_walks_the_folder_empty_and_goes_on() {
        let inventory = client("http://127.0.0.1:1");
        let tree = fetch_tree(
            &inventory,
            agent(),
            root(),
            MAX_WALK_FOLDERS,
            MAX_WALK_ITEMS,
            ROUTE,
        )
        .await
        .expect("a failed read is the connector's caught exception and not its null");
        assert_eq!(
            tree.contents.len(),
            1,
            "the folder is still collected, with the empty collection the pin \
             answers: {:?}",
            tree.contents.keys().collect::<Vec<_>>()
        );
        let collected = tree
            .contents
            .get(&root())
            .expect("the folder the walk was asked for");
        assert!(
            collected.items.is_empty() && collected.folders.is_empty(),
            "nothing was read, so nothing is in the collection: {:?}",
            collected
        );
    }

    /// The collection ceiling: a service naming more folders than the
    /// ceiling allows fails the folder's push instead of fetching without
    /// end. The test injects a small ceiling; the drive's own call passes
    /// [`MAX_WALK_FOLDERS`] and [`MAX_WALK_ITEMS`], and the item half's
    /// production wiring is pinned on the real path below.
    #[tokio::test]
    async fn a_service_naming_past_the_folder_ceiling_fails_the_walk() {
        // A chain of ten folders, each naming the next.
        let mut served = HashMap::new();
        for step in 0..10u128 {
            let id = Uuid::from_u128(0x684_0000 + step);
            let parent = if step == 0 {
                Uuid::nil()
            } else {
                Uuid::from_u128(0x684_0000 + step - 1)
            };
            let subfolders: Vec<InvFolder> = if step + 1 < 10 {
                vec![InvFolder {
                    id: Uuid::from_u128(0x684_0000 + step + 1),
                    parent_id: id,
                    name: format!("Chain{}", step + 1),
                    type_code: -1,
                    version: 0,
                    owner: agent(),
                }]
            } else {
                Vec::new()
            };
            served.insert(
                id,
                Served {
                    folder: InvFolder {
                        id,
                        parent_id: parent,
                        name: format!("Chain{step}"),
                        type_code: -1,
                        version: 0,
                        owner: agent(),
                    },
                    items: Vec::new(),
                    subfolders,
                },
            );
        }
        let mock = Arc::new(MockInventory {
            served,
            loose: None,
            calls: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        });
        let base = serve_mock(mock).await;
        let client = client(&base);
        let root = Uuid::from_u128(0x684_0000);

        let tree = fetch_tree(&client, agent(), root, 2, MAX_WALK_ITEMS, ROUTE).await;
        assert!(
            matches!(tree, Err(FetchTreeError::TooManyFolders)),
            "a chain past the ceiling fails the walk instead of fetching it whole: {tree:?}"
        );

        let tree = fetch_tree(&client, agent(), root, 99, MAX_WALK_ITEMS, ROUTE)
            .await
            .unwrap();
        assert_eq!(
            tree.contents.len(),
            10,
            "under the ceiling the whole chain is collected"
        );
    }

    /// Serializes the two walk-ceiling tests' metrics reads: the refusal
    /// counter is process-global, and each test asserts its own refusal's
    /// delta, the way the inventory row-cap test guards its readout. An
    /// async mutex, because the refusal it guards happens across awaits.
    static WALK_ITEMS_METRICS: std::sync::LazyLock<tokio::sync::Mutex<()>> =
        std::sync::LazyLock::new(|| tokio::sync::Mutex::new(()));

    /// The refusal counter for one limit id, read out of the metrics render.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// One served item for the walk-ceiling tests: the fields the read-back
    /// maps, with distinct ids per slot.
    fn walk_item(slot: u128) -> InvItem {
        InvItem {
            id: Uuid::from_u128(0x687_0000_0000 + slot),
            asset_id: asset(slot),
            folder: Uuid::nil(),
            name: format!("WalkItem{slot}"),
            description: String::new(),
            asset_type: 1,
            inv_type: 1,
            current_permissions: 0x1000_0000 + slot as u32,
            next_permissions: 0x2000_0000 + slot as u32,
            everyone_permissions: 0x3000_0000 + slot as u32,
            base_permissions: 0x4000_0000 + slot as u32,
            group_permissions: 0x5000_0000 + slot as u32,
            flags: 0x0020_0000 + slot as u32,
            creator_id: Uuid::from_u128(0x683_9000 + slot).to_string(),
            creator_data: String::new(),
            owner: agent(),
            group_id: Uuid::nil(),
            group_owned: false,
            sale_price: 0,
            sale_type: 0,
            creation_date: 1_700_000_000,
            experience_id: Uuid::nil(),
        }
    }

    /// The item ceiling: a service whose collections name more items than
    /// the ceiling allows fails the walk instead of building packets without
    /// end. The test injects a small ceiling; the drive's own call passes
    /// [`MAX_WALK_ITEMS`], which the real-path test below pins on the wire.
    #[tokio::test]
    async fn a_service_naming_past_the_item_ceiling_fails_the_walk() {
        let _guard = WALK_ITEMS_METRICS.lock().await;
        let count = || refuse_count(&ferroan_diag::metrics(), IAR_WALK_ITEMS);

        // A chain of five folders, one item each.
        let mut served = HashMap::new();
        for step in 0..5u128 {
            let id = Uuid::from_u128(0x686_0000 + step);
            let parent = if step == 0 {
                Uuid::nil()
            } else {
                Uuid::from_u128(0x686_0000 + step - 1)
            };
            let subfolders: Vec<InvFolder> = if step + 1 < 5 {
                vec![InvFolder {
                    id: Uuid::from_u128(0x686_0000 + step + 1),
                    parent_id: id,
                    name: format!("Chain{}", step + 1),
                    type_code: -1,
                    version: 0,
                    owner: agent(),
                }]
            } else {
                Vec::new()
            };
            served.insert(
                id,
                Served {
                    folder: InvFolder {
                        id,
                        parent_id: parent,
                        name: format!("Chain{step}"),
                        type_code: -1,
                        version: 0,
                        owner: agent(),
                    },
                    items: vec![walk_item(step)],
                    subfolders,
                },
            );
        }
        let mock = Arc::new(MockInventory {
            served,
            loose: None,
            calls: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        });
        let base = serve_mock(mock).await;
        let client = client(&base);
        let root = Uuid::from_u128(0x686_0000);

        let before = count();
        let tree = fetch_tree(&client, agent(), root, usize::MAX, 2, ROUTE).await;
        assert!(
            matches!(tree, Err(FetchTreeError::TooManyItems)),
            "a walk past the item ceiling fails instead of collecting it whole: {tree:?}"
        );
        assert_eq!(
            count(),
            before + 1,
            "the refusal reports `iar.walk-items` once"
        );

        let tree = fetch_tree(&client, agent(), root, usize::MAX, 99, ROUTE)
            .await
            .unwrap();
        assert_eq!(
            tree.contents.len(),
            5,
            "under the ceiling the whole chain is collected"
        );
    }

    /// The production ceilings on the real path: the drive's own call passes
    /// [`MAX_WALK_FOLDERS`] and [`MAX_WALK_ITEMS`], and a walk whose
    /// collections name 66,000 items — under every per-reply bound, the 66
    /// folders each well under `inventory.reply`'s 8 MiB — fails the push
    /// the way the injected-ceiling test shows: no packets post, the refusal
    /// reports once under `iar.walk-items`, and the drive stops before the
    /// node after it, as a failed read does.
    #[tokio::test]
    async fn the_production_item_ceiling_refuses_the_walk_on_the_real_path() {
        let _guard = WALK_ITEMS_METRICS.lock().await;
        let count = || refuse_count(&ferroan_diag::metrics(), IAR_WALK_ITEMS);

        // The root names 66 subfolders of 1,000 items each: 66,000 items,
        // past the production 65,536 and under the folder ceiling.
        let mut served = HashMap::new();
        let subs: Vec<InvFolder> = (0..66u128)
            .map(|step| InvFolder {
                id: Uuid::from_u128(0x688_0000 + step),
                parent_id: root(),
                name: format!("Sub{step}"),
                type_code: -1,
                version: 0,
                owner: agent(),
            })
            .collect();
        served.insert(
            root(),
            Served {
                folder: InvFolder {
                    id: root(),
                    parent_id: Uuid::nil(),
                    name: "My Inventory".to_owned(),
                    type_code: -1,
                    version: 1,
                    owner: agent(),
                },
                items: Vec::new(),
                subfolders: subs,
            },
        );
        for step in 0..66u128 {
            let id = Uuid::from_u128(0x688_0000 + step);
            served.insert(
                id,
                Served {
                    folder: InvFolder {
                        id,
                        parent_id: root(),
                        name: format!("Sub{step}"),
                        type_code: -1,
                        version: 0,
                        owner: agent(),
                    },
                    items: (0..1000u128)
                        .map(|slot| walk_item(step * 1000 + slot))
                        .collect(),
                    subfolders: Vec::new(),
                },
            );
        }
        // The node after the folder answers an item, so a drive that carried
        // on would queue its event and the assertions below would see it.
        let mut loose = walk_item(999_999);
        loose.id = loose_item();
        let mock = MockInventory {
            served,
            loose: Some(loose),
            calls: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        };
        let (harness, base) = harness_with(mock, true).await;
        let inventory = client(&base);
        let before = count();
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &[
                LoadedNode {
                    id: root(),
                    kind: NodeKind::Folder,
                    name: "My Inventory".to_owned(),
                },
                LoadedNode {
                    id: loose_item(),
                    kind: NodeKind::Item,
                    name: "LooseItem".to_owned(),
                },
            ],
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();
        let received = drain_until(
            1,
            Duration::from_millis(25),
            Duration::from_millis(500),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert!(
            received.is_empty(),
            "the refused walk posted {} packets",
            received.len()
        );
        assert!(
            harness.caps.queued_events(agent()).unwrap().is_empty(),
            "the queue holds the item after the refused folder"
        );
        let calls = harness.mock.calls();
        assert!(
            calls
                .iter()
                .any(|call| call.starts_with("GETMULTIPLEFOLDERSCONTENT")),
            "the walk was never read: {calls:?}"
        );
        assert!(
            !calls.iter().any(|call| call.starts_with("GETITEM")),
            "the node after the refused folder was read: {calls:?}"
        );
        assert_eq!(
            count(),
            before + 1,
            "the refusal reports `iar.walk-items` once on the production path"
        );
    }

    /// The walk ceilings are the load caps' values: the `docs/limits/` entries
    /// for `iar.walk-folders` and `iar.walk-items` each name the most one IAR
    /// load can place, and the production call in `push_folder_node` passes
    /// these two constants. Reading the rows out of those files fails
    /// an edit that moves a constant off the row the refusal reports, in
    /// either direction.
    #[test]
    fn the_walk_ceiling_constants_match_their_rows() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/limits"));
        for (id, constant) in [
            ("iar.walk-folders", MAX_WALK_FOLDERS),
            ("iar.walk-items", MAX_WALK_ITEMS),
        ] {
            let path = dir.join(format!("{id}.md"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            let row = text
                .lines()
                .find(|line| line.starts_with(&format!("| `{id}`")))
                .unwrap_or_else(|| panic!("docs/limits/{id}.md has no {id} row"));
            let value = row
                .split('|')
                .nth(2)
                .unwrap_or_default()
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .replace(',', "");
            let parsed = value.parse::<usize>().unwrap_or_else(|error| {
                panic!("the {id} row's value {value:?} is not a number: {error}")
            });
            assert_eq!(
                parsed, constant,
                "the {id} row and the drive's constant disagree"
            );
        }
    }

    /// A collection that names a folder already read: the pin's native
    /// recursion stack-overflows there; the drive's read-once collections
    /// end the walk where the cycle closes, and the repeat read finds none.
    #[test]
    fn a_collection_that_names_itself_ends_the_walk() {
        let x = PushFolder {
            id: Uuid::from_u128(0x685_0001),
            parent: Uuid::nil(),
            type_: -1,
            name: "X".to_owned(),
        };
        let mut contents = HashMap::new();
        contents.insert(
            x.id,
            FolderContents {
                items: Vec::new(),
                folders: vec![x.clone()],
            },
        );
        let mut tree = WalkTree { contents };
        let packets = folder_packets(Uuid::from_u128(9), &x, &mut tree, Uuid::from_u128(77));
        assert_eq!(packets.len(), 1, "one flush packet");
        assert_eq!(
            packets[0].folder_data.len(),
            2,
            "the cycle's block rides twice"
        );
        for block in &packets[0].folder_data {
            assert_eq!(block.folder_id, x.id);
        }
        assert!(tree.contents.is_empty(), "the collection was read once");
    }

    /// The drive's stop-on-failure: a node whose read answers no row stops
    /// the loop, as the pin's escaping exception leaves it — the nodes after
    /// the failed one are neither read, posted nor queued. Every other drive
    /// test serves a mock that answers everything, so this is the only run
    /// that walks the failing path.
    #[tokio::test]
    async fn a_failed_node_read_stops_the_nodes_after_it() {
        let mut mock = served_tree();
        mock.loose = None; // the item's GETITEM answers no row
        let (harness, base) = harness_with(mock, true).await;
        let inventory = client(&base);
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &[
                LoadedNode {
                    id: loose_item(),
                    kind: NodeKind::Item,
                    name: "LooseItem".to_owned(),
                },
                LoadedNode {
                    id: loot(),
                    kind: NodeKind::Folder,
                    name: "Loot".to_owned(),
                },
            ],
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();
        let received = drain_until(
            1,
            Duration::from_millis(25),
            Duration::from_millis(500),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert!(
            received.is_empty(),
            "the folder after the failed item was posted: {} packets",
            received.len()
        );
        assert!(
            harness.caps.queued_events(agent()).unwrap().is_empty(),
            "the queue holds an event the drive should not have sent"
        );
        let calls = harness.mock.calls();
        assert!(
            calls.iter().any(|call| call.starts_with("GETITEM")),
            "the failed item was never read: {calls:?}"
        );
        assert!(
            !calls.iter().any(|call| call.starts_with("GETFOLDER")
                || call.starts_with("GETMULTIPLEFOLDERSCONTENT")),
            "the folder after the failed item was read: {calls:?}"
        );
    }

    /// The queue closed under the drive — the viewer left between the gate
    /// and the push: the item's event is lost where the pin would lose it
    /// unpolled, and the drive carries on to the nodes after it. The enqueue
    /// failure must not stop the loop, or the folder's packets never post.
    #[tokio::test]
    async fn a_closed_queue_loses_the_node_and_the_drive_carries_on() {
        let (harness, base) = harness(true).await;
        let inventory = client(&base);
        // The seat stays — the frame's gate passes — and only the caps
        // queue closes.
        harness.caps.clear_agent(agent());
        update_client_with_loaded_nodes(
            &harness.frame,
            &harness.caps,
            &inventory,
            agent(),
            &[
                LoadedNode {
                    id: loose_item(),
                    kind: NodeKind::Item,
                    name: "LooseItem".to_owned(),
                },
                LoadedNode {
                    id: loot(),
                    kind: NodeKind::Folder,
                    name: "Loot".to_owned(),
                },
            ],
        )
        .await;
        harness.frame.frames().unwrap().wait().await.unwrap();
        let received = drain_until(
            3,
            Duration::from_millis(25),
            Duration::from_secs(20),
            || bulk_packets(&harness.feed),
        )
        .await;
        assert!(
            harness.caps.queued_events(agent()).is_err(),
            "the queue was not closed under the drive"
        );
        assert_eq!(
            received.len(),
            3,
            "the drive stopped at the closed queue instead of carrying on: {} packets",
            received.len()
        );
        assert_eq!(
            received[0].item_data.len(),
            5,
            "the Loot walk's first packet"
        );
        assert_eq!(
            received[1].item_data.len(),
            2,
            "the Loot walk's second packet"
        );
    }
}
