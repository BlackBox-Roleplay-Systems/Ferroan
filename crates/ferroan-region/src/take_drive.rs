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
//   Source/OpenSim.Region.Framework/Scenes/AsyncSceneObjectGroupDeleter.cs
//     (DeleteToInventory 71–106, InventoryDeQueueAndDelete 112–154)
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//     (CopyBundleToInventory 496–650, the HTTP face of CreateAsset 1411–1420)
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//     (AddInventoryItem 614–672, ChangePlacement 674–688)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's copy worker for the frame's admitted Take, TakeCopy and
//! Delete-with-trash jobs (Q212, P2.8d1; the delete side Q213, P2.8d2). One
//! task drains the take channel the way `InventoryDeQueueAndDelete` drains the
//! deleter queue: each job's owner bundles are planned by [`plan_bundles`],
//! serialized, stored as assets and added as items over HTTP, and a take's or
//! a trashed delete's store rows are queued for deletion once the copy ran
//! (`DeleteSceneObject`, `AsyncSceneObjectGroupDeleter.cs` 131–135). Each
//! added item ends with the `UpdateCreateInventoryItem` reply
//! (`CopyBundleToInventory` 623–640): the worker posts it to the frame, which
//! resolves the recipient — the deleter when the item owner is the deleter,
//! the item owner's presence otherwise. C# ignores the asset store and item
//! add results and swallows a failed batch; this logs and keeps draining, and
//! only a bundle whose XML cannot be built stops the rest of its job, the way
//! a serializer exception does.
//!
//! A job carrying [`TakeJob::report`] — one the frame parked a script call on
//! (Q451) — answers when it finishes: the worker posts whether every bundle
//! copied, and the frame gates the object's removal on that verdict the way
//! the pin's `CopyToInventory` return does before its `DeleteSceneObject`
//! (`LSLSystemAPI.cs` 10642–10651). A failure posts too, and the object stays.
//! Shutdown still aborts the task, as it aborts the child drive: a copy in
//! flight is abandoned the way the pin's worker thread dies with the process.

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ferroan_scene::inventory_transfer::folder_type_defined;
use ferroan_scene::placement::PlacementNotice;
use ferroan_scene::{
    ASSET_TYPE_OBJECT, BackupBatch, CreateUpdateItem, DerezAction, FolderSpec, QueuedBackup,
    TakeBundle, TakeInbox, TakeJob, TerrainFrame, to_coalesced_xml, to_original_xml,
};
use ferroan_services::Asset;
use uuid::Uuid;

use crate::inventory::{InvFolder, InvItem, InventoryClient, InventoryError};
use crate::remote_asset::AssetClient;

/// `InventoryType.Object`, the item's `InvType` (`Enums.cs`).
const INV_TYPE_OBJECT: i32 = 6;
/// A store-delete send waits this long. The HTTP clients carry the same
/// bound; a sender that never frees is a stopped backup writer.
const SEND_TIMEOUT: Duration = Duration::from_secs(30);

/// Spawn the one copy worker. The inbox comes from `TerrainFrame::take_inbox`
/// and carries the frame's `region.take-jobs` slot counter: taking a job back
/// frees its slot, so the frame's reservations keep counting the jobs accepted
/// and untaken. `backup_tx` is the frame's backup sender, `None` when the
/// region's store is not SQLite and takes no writes. `frame` carries each
/// added item's `UpdateCreateInventoryItem` reply to the scene thread, which
/// resolves its recipient. `propagate` is the region's `PropagatePermissions()`
/// answer.
pub fn spawn(
    inbox: TakeInbox,
    inventory: InventoryClient,
    assets: AssetClient,
    backup_tx: Option<tokio::sync::mpsc::Sender<QueuedBackup>>,
    frame: Arc<TerrainFrame>,
    propagate: bool,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        run(inbox, inventory, assets, backup_tx, frame, propagate).await;
    })
}

async fn run(
    mut inbox: TakeInbox,
    inventory: InventoryClient,
    assets: AssetClient,
    backup_tx: Option<tokio::sync::mpsc::Sender<QueuedBackup>>,
    frame: Arc<TerrainFrame>,
    propagate: bool,
) {
    while let Some(job) = inbox.recv().await {
        // The call identifier and the root count are read before the job is
        // moved into the copy: `plan_bundles` inside the copy may coalesce or
        // drop groups, and the verdict rides the identifier and not the roots.
        let count = job.root_ids().len();
        let call = job.call;
        let copied = copy_job(
            job,
            &inventory,
            &assets,
            backup_tx.as_ref(),
            &frame,
            propagate,
        )
        .await;
        if let Some(call) = call
            && let Err(error) = frame.take_verdict(call, copied)
        {
            // The frame is stopped or its channel is gone: the parked script
            // call is behind the same stop, so nothing has to be said here.
            tracing::error!(
                "ferroan-region: the copy verdict for {count} roots was not posted: {error}"
            );
        }
    }
}

/// One holder: the `try` block of `InventoryDeQueueAndDelete` (123–146). The
/// store rows go once every bundle ran; a serializer refusal stops the job
/// before them, as the C# exception skips every `DeleteSceneObject` with it.
/// The answer is whether every bundle copied: the caller posts it as a job's
/// verdict, and the pin's own code reads it the same way — the delete at
/// `LSLSystemAPI.cs` 10650 runs only when `CopyToInventory` 10642 returned.
async fn copy_job(
    job: TakeJob,
    inventory: &InventoryClient,
    assets: &AssetClient,
    backup_tx: Option<&tokio::sync::mpsc::Sender<QueuedBackup>>,
    frame: &Arc<TerrainFrame>,
    propagate: bool,
) -> bool {
    let TakeJob {
        agent,
        action,
        destination,
        groups,
        named_item,
        // The roots and the call identifier were read before the move; the
        // copy itself needs neither.
        ..
    } = job;
    let bundles = ferroan_scene::plan_bundles_named(
        agent,
        action,
        destination,
        groups,
        propagate,
        named_item,
    );
    let store_deletes = store_delete_ids(action, &bundles);
    // Q512: a job that named an item has to answer the frame one way or the
    // other, because the frame may be holding a ground drop's delete behind that
    // item's reply. `copy_bundle` answers it with the item's own reply, or with
    // the same notice when it makes no item; a plan that came out empty answers
    // it here, since no bundle ran at all and so none will.
    if bundles.is_empty()
        && let Some(item) = named_item
    {
        report_unmade(agent, item, frame);
    }
    for bundle in &bundles {
        if !copy_bundle(bundle, agent, action, frame, destination, inventory, assets).await {
            tracing::error!(
                "ferroan-region: a take bundle had no XML; the rest of the job and its store deletes were skipped"
            );
            return false;
        }
    }
    if let Some(backup_tx) = backup_tx
        && !store_deletes.is_empty()
    {
        queue_store_deletes(backup_tx, store_deletes).await;
    }
    true
}

/// Tell the frame that a copy which named this item made no item, so a ground
/// drop the frame is holding behind the item's reply is released instead of
/// waiting for one that cannot come (Q512). A stopped frame refuses the post and
/// the scene goes with it, so the failure is a line and not a retry. The frame
/// ignores an id it never armed, which is every packet's take and every
/// attachment copy whose reply rode.
fn report_unmade(agent: Uuid, item: Uuid, frame: &Arc<TerrainFrame>) {
    if let Err(error) = frame.attachment_copy_unmade(agent, item) {
        tracing::error!(
            "ferroan-region: the frame could not be told that the copy of item {item} made no item: {error}"
        );
    }
}

/// The roots whose store rows the job deletes: every admitted group for a
/// take or a trashed delete, none for a take-copy that leaves the prims.
fn store_delete_ids(action: DerezAction, bundles: &[TakeBundle]) -> Vec<Uuid> {
    if action == DerezAction::TakeCopy {
        return Vec::new();
    }
    bundles
        .iter()
        .flat_map(|bundle| bundle.groups.iter())
        .filter_map(|group| group.parts.first())
        .map(|part| part.uuid)
        .collect()
}

/// `CopyBundleToInventory` (496–650) over HTTP. The frame already narrowed
/// each root's next-owner mask (`take_copy_prepare`) and snapshotted the group,
/// so the XML carries the narrowed mask the C# worker would have serialized.
/// The position and rotation restores (547–567) change nothing for a
/// non-attachment group, and attachments never reach this code. `false` is the
/// refusal that stops the job.
///
/// A bundle that makes no item answers the frame before it goes (Q512): the
/// reply at 623–640 is the only thing that releases a ground drop the frame is
/// holding behind an item's name, so the two paths that make no reply — the
/// zero-owner skip and the serialization refusal — post the frame's notice
/// instead, keyed by the item this bundle named. Only the first bundle of a
/// named job carries that id (`plan_bundles_named`), so the notice goes at most
/// once and only from the bundle whose reply would have answered it.
async fn copy_bundle(
    bundle: &TakeBundle,
    agent: Uuid,
    action: DerezAction,
    frame: &Arc<TerrainFrame>,
    destination: Uuid,
    inventory: &InventoryClient,
    assets: &AssetClient,
) -> bool {
    // `CreateItemForObject`'s zero-userID guard (764–767): an item whose
    // owner is zero — a group-owned delete whose last owner was never set —
    // is skipped whole: no folder lookup, no asset, no item, no reply. The
    // job's store rows still go, as the worker's `DeleteSceneObject` ignores
    // the copy result. `plan_bundles_named` gives a take-copy the taker as its
    // item owner, so this cannot happen to the attachment copy the frame arms;
    // the notice is here so its hold cannot leak whatever the plan does.
    if bundle.item_owner.is_nil() {
        if let Some(item) = bundle.item_id {
            report_unmade(agent, item, frame);
        }
        return true;
    }
    let xml = if bundle.groups.len() > 1 {
        match to_coalesced_xml(&bundle.groups) {
            Some(text) => text,
            None => {
                if let Some(item) = bundle.item_id {
                    report_unmade(agent, item, frame);
                }
                return false;
            }
        }
    } else {
        match bundle.groups.first() {
            Some(group) => to_original_xml(group),
            None => {
                if let Some(item) = bundle.item_id {
                    report_unmade(agent, item, frame);
                }
                return false;
            }
        }
    };
    // `CreateAsset` stores the text `Utils.StringToBytes` produced (605–609,
    // 1411–1420), and that conversion terminates the text with a NUL byte;
    // the stored asset carries it, so the comparison at the other end sees it.
    let mut data = xml.as_bytes().to_vec();
    data.push(0);
    let asset = Asset {
        id: Uuid::new_v4(),
        name: bundle.root.name.clone(),
        description: bundle.root.description.clone(),
        type_code: ASSET_TYPE_OBJECT as i8,
        local: false,
        temporary: false,
        // `CreateAsset(..., objlist[0].OwnerID.ToString())`: the asset's
        // creator is the bundle owner's id, not the taker's (1411–1420).
        creator_id: bundle.asset_creator.to_string(),
        flags: 0,
        data,
        upload_attempts: 0,
    };
    // C# ignores the store result and keeps the item (605–615): a refusal or
    // a transport failure leaves the item pointing at an asset the service
    // never took, as the pin's outage does. A service that answered a UUID of
    // its own is a third case this write does not yet follow: 615 reads the
    // post-store id, and `AssetServicesConnector.Store` puts that id on
    // `asset.FullID` (`AssetBase.cs` 321-330 and 303-307) while the item keeps
    // the id `CreateAsset` drew. Queued as its own reference mismatch; meanwhile
    // the difference is logged rather than dropped.
    match assets.store(&asset).await {
        Ok(Some(stored)) if stored != asset.id => {
            tracing::warn!(
                "ferroan-region: the take asset service answered {} for the asset {} the item names; \
                 InventoryAccessModule.cs 615 reads the post-store id and this write does not yet",
                stored,
                asset.id
            );
        }
        Ok(Some(_)) => {}
        Ok(None) | Err(_) => {
            tracing::error!(
                "ferroan-region: take asset {} was not stored; the item still points at it",
                asset.id
            );
        }
    }
    // The folder lookup rides the item owner's principal (794–806): the
    // object owner's Trash or Lost and Found folder for a delete, the taker's
    // for a take — the same id the item carries as its owner. A return reads
    // its own tail (813–833), which compares the object's owner with the
    // returner, so it resolves apart.
    let folder = if action == DerezAction::Return {
        let object_owner = bundle
            .groups
            .first()
            .and_then(|group| group.parts.first())
            .map(|part| part.owner_id);
        resolve_return_folder(bundle.item_owner, object_owner, agent, inventory).await
    } else {
        resolve_folder(
            bundle.folder,
            action,
            bundle.item_owner,
            destination,
            inventory,
        )
        .await
    };
    let created = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i32)
        .unwrap_or(0);
    let mut item = InvItem {
        // `CreateItemForObject` 881: `ID = UUID.Random()`. The attachment copy
        // is the one admission whose caller already holds the id
        // (`AttachmentsModule.cs` 1204–1205), and the item carries it, so the
        // group's `FromItemID` and the row it names are one id and not two.
        id: bundle.item_id.unwrap_or_else(Uuid::new_v4),
        asset_id: asset.id,
        folder,
        name: bundle.root.name.clone(),
        description: bundle.root.description.clone(),
        asset_type: ASSET_TYPE_OBJECT,
        inv_type: INV_TYPE_OBJECT,
        current_permissions: bundle.perms.current,
        next_permissions: bundle.perms.next,
        everyone_permissions: bundle.perms.everyone,
        base_permissions: bundle.perms.base,
        group_permissions: bundle.perms.group,
        flags: bundle.flags,
        creator_id: bundle.root.creator_id.clone(),
        creator_data: bundle.root.creator_data.clone(),
        // `CreateItemForObject`'s `Owner = userID` (731–767, 879–886): the
        // taker for a take, the object owner or last owner for a delete or a
        // return.
        owner: bundle.item_owner,
        group_id: Uuid::nil(),
        group_owned: false,
        sale_price: bundle.root.sale_price,
        sale_type: i32::from(bundle.root.sale_type),
        creation_date: created,
        experience_id: Uuid::nil(),
    };
    // C# ignores the add result (623–640), and the fold keeps ignoring the
    // exception too: the take is not one of Q912 FIX 2's three handlers, so the
    // log line is what the fold costs and the reply rides as it always did.
    let outcome = match add_inventory_item(inventory, &mut item).await {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::error!(
                "ferroan-region: the add of taken item {} failed: {error}; the take ignores it, as C# ignores the `bool`",
                item.id
            );
            // 652's success arm never ran, so 661 inside it never ran and the
            // viewer is told nothing. `Refused` is what 671 answers too and the
            // fold has always read the two alike here.
            AddOutcome::Refused
        }
    };
    // `CopyBundleToInventory` 623–640: the reply describes the added item —
    // the folder `AddInventoryItem` left it in when a fallback moved it — and
    // the frame resolves the recipient: the deleter when the item owner is
    // the deleter, the item owner's presence otherwise. C# ignores the add
    // result, so the reply rides regardless; a frame that is gone drops it
    // with its own line, a failure mode C# does not have.
    let reply = create_update_reply(&item);
    if let AddOutcome::Moved { folder } = outcome {
        // 661, ahead of 632–640's reply and for the reason the pin's runs ahead
        // of 664's `return true`: `ChangePlacement` is *inside*
        // `AddInventoryItem` and the packet 267 below is after the call. Both
        // posts go on the frame's one channel, so the frame writes them in this
        // order and the viewer is told where the item went before it is told
        // the item exists. The seat resolves inside `placement_notice` before
        // 680's read; a closed 677 gate answers no notice and posts nothing.
        if let Some(notice) = placement_notice(frame, inventory, &reply, &folder).await
            && let Err(error) = frame.inventory_placement(notice)
        {
            tracing::error!(
                "ferroan-region: the placement of taken item {} was not posted: {error}; the taker is not told which folder it went to",
                item.id
            );
        }
    }
    if let Err(error) = frame.inventory_create_update(agent, reply) {
        tracing::error!(
            "ferroan-region: the create-update reply for item {} was not posted: {error}",
            item.id
        );
    }
    true
}

/// [`CreateUpdateItem`] over an item `AddInventoryItem` has just stored, the
/// shape 632–640's `SendInventoryItemCreateUpdate(item, 0)` writes. Q941
/// extracted it from [`copy_bundle`] so that a fallback's notice and its reply
/// come from **one** call: 682's element and 1777's packet are the pin's same
/// `InventoryItemBase`, and two conversions of one [`InvItem`] could disagree
/// about a field neither of them owns.
fn create_update_reply(item: &InvItem) -> CreateUpdateItem {
    CreateUpdateItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        // `Item.CreatorIdAsUuid` (InventoryItemBase.cs 95–106): the creator
        // text parsed as a uuid, zero when it does not parse.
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

/// `CreateItemForObject`'s folder (785–877) with its null-folder tail. A type
/// lookup that finds nothing, or fails, leaves the packet's destination as the
/// folder — usually zero, and [`add_inventory_item`] falls back below. A
/// non-zero destination is used as it is, without a lookup. A delete gets one
/// more chance first: 813–818 asks for the Trash folder a second time, but
/// only while the destination is zero, because the guard at 813 is
/// `folderID.IsZero() && folder is null`.
async fn resolve_folder(
    spec: FolderSpec,
    action: DerezAction,
    agent: Uuid,
    destination: Uuid,
    inventory: &InventoryClient,
) -> Uuid {
    if let Some(id) = spec.explicit() {
        return id;
    }
    let type_code = spec
        .folder_type()
        .unwrap_or(ferroan_scene::FOLDER_TYPE_OBJECT);
    match inventory.folder_for_type(agent, type_code).await {
        Ok(Some(folder)) => folder.id,
        Ok(None) | Err(_) => {
            // The retry asks Trash whatever the first lookup asked: 815 tests
            // the action, not the folder it missed, so a delete of another's
            // object that found no Lost and Found folder asks for Trash too.
            // A non-zero destination skips it and reaches 869–871 as it is.
            if action == DerezAction::Delete
                && destination.is_nil()
                && let Ok(Some(folder)) = inventory
                    .folder_for_type(agent, ferroan_scene::FOLDER_TYPE_TRASH)
                    .await
            {
                return folder.id;
            }
            destination
        }
    }
}

/// `CreateItemForObject`'s folder for a return (807–811) with its 813–833
/// tail. The Lost and Found lookup rides the item owner's principal; when it
/// finds nothing, the object's own return asks Lost and Found again (829–832)
/// and any other returner asks the Objects folder (820–828). The Objects
/// branch's `FromFolderID = UUID.Zero` write (827) has no Ferroan counterpart:
/// the group's own field dies with the group the return deletes, and no item
/// field reads it. A lookup that fails twice leaves the zero destination
/// `Scene.returnObjects` passed (3557), which `add_inventory_item` falls back
/// from like any zero folder.
async fn resolve_return_folder(
    item_owner: Uuid,
    object_owner: Option<Uuid>,
    returner: Uuid,
    inventory: &InventoryClient,
) -> Uuid {
    if let Some(folder) = folder_lookup(
        inventory,
        item_owner,
        ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND,
    )
    .await
    {
        return folder;
    }
    // 820: the pin compares the root part's owner with the returner — not the
    // last owner the item may carry (748–767 sends a group-deeded object's
    // folder to the last owner, and a group-deeded object's owner is the
    // group, which no returner is).
    let retry = object_owner.is_some_and(|owner| owner == returner);
    let type_code = if retry {
        ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND
    } else {
        ferroan_scene::FOLDER_TYPE_OBJECT
    };
    folder_lookup(inventory, item_owner, type_code)
        .await
        .unwrap_or_default()
}

/// One type-folder lookup: the id when the service answers one, `None` on a
/// refusal, an empty answer or a transport failure, the states 813's
/// `folder is null` reads.
async fn folder_lookup(
    inventory: &InventoryClient,
    principal: Uuid,
    type_code: i32,
) -> Option<Uuid> {
    match inventory.folder_for_type(principal, type_code).await {
        Ok(Some(folder)) => Some(folder.id),
        Ok(None) | Err(_) => None,
    }
}

/// `Scene.AddInventoryItem` (614–672): the item goes to its folder when the
/// service accepts it; a zero folder or a refusal falls back to the type
/// folder — asked for only when 628's `Enum.IsDefined(typeof(FolderType),
/// (sbyte)item.AssetType)` holds, which it does for the object type 6 this
/// module creates and not for a link's 24 — then the root folder. The answer is
/// the method's `bool`: the take's copy ignores it, as C# does (605–615), and
/// the buy's copy branch reads it (`BuySellModule.cs` 230–239). The answer is
/// [`AddOutcome`] rather than that `bool` alone because 661 needs one more
/// thing: the folder the fallback resolved, whose name 683 reads for the alert
/// and whose parent 680 reads. [`placement_notice`] is 676–679's seat, 680 and
/// 683–685's half of `ChangePlacement`, in the pin's order; the frame's
/// `frame/scene_placement.rs` writes 681, 682 and 686 from the notice it hands
/// back (Q941).
///
/// `Err` is a service exception and not a refusal, and the two stay apart
/// because the pin keeps them apart (Q912 FIX 2). `AddItem` (413–445),
/// `GetFolderForType` (190–199) and `GetRootFolder` (180–188) each catch
/// nothing, `MakePostDicRequest` logs and rethrows at 847, and the pin's own
/// `AddInventoryItem` has no `try` — so a throw from 616's add ends the method
/// before 625's fallback and ends the packet behind it, and it does **not** fall
/// through to a second add in another folder. Folding the `Err` into the `false`
/// wrote an item twice where the pin wrote it never, and it let the copy's and
/// the link's blocks behind a failed add run.
pub(crate) async fn add_inventory_item(
    inventory: &InventoryClient,
    item: &mut InvItem,
) -> Result<AddOutcome, InventoryError> {
    let original = item.folder;
    if !original.is_nil() && inventory.add_item(item).await? {
        return Ok(AddOutcome::Added);
    }
    // 628: `if (Enum.IsDefined(typeof(FolderType), (sbyte)item.AssetType))` and
    // only then `GetFolderForType`. A link is asset type 24 and 24 is not a
    // folder type, so the pin asks for no type folder at all and falls straight
    // to the root; the cast is the pin's own unchecked `(sbyte)` truncation,
    // which is why this is `as i8` and not a conversion that can fail. The
    // object type 6 this module's own items carry is defined, so a take and a
    // buy ask exactly as they asked before.
    let typed = if folder_type_defined(item.asset_type as i8) {
        inventory
            .folder_for_type(item.owner, item.asset_type)
            .await?
    } else {
        None
    };
    let folder = match typed {
        Some(folder) => folder,
        None => match inventory.root_folder(item.owner).await? {
            Some(folder) => folder,
            None => {
                tracing::error!(
                    "ferroan-region: could not find a root folder for {} adding item {}",
                    item.owner,
                    item.id
                );
                return Ok(AddOutcome::Refused);
            }
        },
    };
    item.folder = folder.id;
    if inventory.add_item(item).await? {
        if original.is_nil() {
            // 657's `originalFolder.IsNotZero()` is false, so 661 does not run:
            // the viewer named no folder to be told it was wrong about.
            return Ok(AddOutcome::Added);
        }
        // 661: `ChangePlacement(item, f)`. `f` is the folder 628–650 resolved and
        // 658 stored the item in, and 680 and 683 read it off. The pin tells the
        // viewer before it returns true at 664, so the caller builds its notice
        // from this answer and posts it before its own reply.
        return Ok(AddOutcome::Moved { folder });
    }
    tracing::error!(
        "ferroan-region: agent {} could not add item {} {}",
        item.owner,
        item.name,
        item.id
    );
    Ok(AddOutcome::Refused)
}

/// What `Scene.AddInventoryItem` (614–672) answered, and the one thing 661
/// needs beyond the pin's own `bool`.
#[derive(Debug)]
pub(crate) enum AddOutcome {
    /// 616–622's add took the item where the packet named it, or 657's
    /// `originalFolder.IsNotZero()` did not hold and the fallback ran from a
    /// zero folder. Either way nothing tells the viewer where the item went.
    Added,
    /// 671's refusal: the service took the item nowhere, and 652's success arm
    /// — with 661 inside it — never ran.
    Refused,
    /// 658–662's fallback stored the item in `folder` and 657 held, so 661 runs
    /// and the viewer is told. `folder` is the pin's `f`: 680 reads
    /// `f.Owner` and `f.ParentID` off it, 683 reads `f.Name`, and 682's element
    /// carries the folder id 658 wrote into the item.
    Moved { folder: InvFolder },
}

impl AddOutcome {
    /// The pin's own `bool` (605–615), which the take's copy and the buy's copy
    /// branch read and nothing else does. `Refused` is the only false, because
    /// 664's `return true` and 652's arm are both answers the pin counts as
    /// stored.
    pub fn added(&self) -> bool {
        !matches!(self, Self::Refused)
    }
}

/// `ChangePlacement`'s 676–679 seat read, 680 read and 683–685's text — the
/// halves of 661 that are not packets, in the pin's order.
/// [`ferroan_scene::placement::PlacementNotice`] carries them, the item and the
/// seat to the frame, which writes 681, 682 and 686 from it.
///
/// The seat is resolved **first**, before 680's read, because that is the pin's
/// order: `ChangePlacement` reads `GetScenePresence(item.Owner)` (676), gates on
/// `IsActive` (677) and saves `sp.ControllingClient` (679) before the 680
/// service call, and the client it saved is the one the three write on. `None`
/// — 677's gate closed — means the caller posts nothing **and makes no 680
/// read**, as the pin's `return` at 677 precedes 680; a refused or stopped
/// frame answers the seat read as an `Err` and the caller posts nothing either,
/// a Ferroan failure mode the pin does not have, logged here.
///
/// `reply` is the [`CreateUpdateItem`] the caller builds for its own packet 267
/// and the two describe **one** item: 682's element and 1777's packet are the
/// pin's same `InventoryItemBase` after 658–662 moved it, so the notice is built
/// from the caller's own reply and not from a second conversion of the same
/// [`InvItem`] that could disagree with it field for field.
///
/// 680's read itself cannot fail, and the reason is 680's connector and not the
/// fold: `GetFolder` (`XInventoryServicesConnector.cs` 630–647) wraps the whole
/// read in a `try` and answers **null** on any exception, so an outage reads as
/// a missing parent and 684–685's clause is left off the alert — the pin's own
/// answer, and not an `Err` here. That is the one read in this add whose failure
/// the pin catches; 616's, 629's and 641's are not, and they stay [`Err`] as
/// Q912 FIX 2 asks.
pub(crate) async fn placement_notice(
    frame: &TerrainFrame,
    inventory: &InventoryClient,
    reply: &CreateUpdateItem,
    folder: &InvFolder,
) -> Option<PlacementNotice> {
    // 676–679: `GetScenePresence(item.Owner)`, its `IsActive` and its
    // `ControllingClient`, resolved before 680's read and carried on the
    // notice, so a reconnection landing during the read cannot move the seat
    // the three write on (Q941 FIX 3). The frame answers off its own `viewers`;
    // a closed gate is silent, as the pin's `return` at 677 logs nothing, and
    // only a refused or stopped frame — a failure mode the pin does not have —
    // gets a line.
    let seat = match frame.placement_seat(reply.owner_id) {
        Ok(pending) => match pending.wait().await {
            Ok(seat) => seat?,
            Err(error) => {
                tracing::error!(
                    "ferroan-region: the seat read for item {}'s owner {} failed: {error}; no placement trio is posted, a failure mode the pin does not have",
                    reply.item_id,
                    reply.owner_id
                );
                return None;
            }
        },
        Err(error) => {
            tracing::error!(
                "ferroan-region: the seat read for item {}'s owner {} was refused: {error}; no placement trio is posted, a failure mode the pin does not have",
                reply.item_id,
                reply.owner_id
            );
            return None;
        }
    };
    // 680: `InventoryService.GetFolder(f.Owner, f.ParentID)`.
    let parent = match inventory.folder(folder.owner, folder.parent_id).await {
        Ok(parent) => parent,
        Err(error) => {
            // 643–645's `catch`, which logs at error level and falls through to
            // the `return null` at 647.
            tracing::error!(
                "ferroan-region: the parent-folder read of {} for item {} failed: {error}; the pin's `GetFolder` catches and answers null, so the alert loses its clause",
                folder.parent_id,
                reply.item_id
            );
            None
        }
    };
    Some(PlacementNotice {
        // Borrowed and cloned rather than taken, because the caller's own reply
        // is the same item and goes to the frame after this notice: 682's
        // element and 1777's packet are one `InventoryItemBase` at the pin and
        // one value in both hands here.
        item: reply.clone(),
        // 683: `"The item was placed in folder " + f.Name`.
        folder: folder.name.clone(),
        // 684–685: `if (parent is not null) message += " under " + parent.Name`.
        parent: parent.map(|parent| parent.name),
        seat,
    })
}

/// `DeleteSceneObject`'s `RemoveObject` (131–135) through the frame's backup
/// channel: the writer is the one writer of the store, and C#'s delete is the
/// synchronous call this send waits on. A refusal or a stop is logged; the
/// row stays, as it does when the pin's delete throws into its swallow.
async fn queue_store_deletes(
    backup_tx: &tokio::sync::mpsc::Sender<QueuedBackup>,
    uuids: Vec<Uuid>,
) {
    let queued = QueuedBackup {
        batch: BackupBatch {
            save: Vec::new(),
            delete: uuids,
        },
        land: None,
        removals: Vec::new(),
        done: None,
        finish: false,
    };
    match tokio::time::timeout(SEND_TIMEOUT, backup_tx.send(queued)).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => {
            tracing::error!("ferroan-region: the backup queue closed; store rows were not queued");
        }
        Err(_) => {
            tracing::error!("ferroan-region: the backup queue stopped; store rows were not queued");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    fn bundle(groups: usize) -> TakeBundle {
        let groups = (0..groups)
            .map(|index| ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![{
                    let mut part = ferroan_scene::blank_part();
                    part.uuid = Uuid::from_u128(100 + index as u128);
                    part.owner_id = Uuid::from_u128(1);
                    part.name = "box".into();
                    part.shape.pcode = 9;
                    part
                }],
            })
            .collect();
        TakeBundle {
            groups,
            folder: FolderSpec::Objects,
            root: ferroan_scene::take::TakeRoot {
                name: "box".into(),
                description: String::new(),
                sale_type: 0,
                sale_price: 0,
                creator_id: Uuid::from_u128(1).to_string(),
                creator_data: String::new(),
            },
            perms: ferroan_scene::take::ItemPerms {
                base: 0x8e00f,
                current: 0x8e00f,
                next: 0x80000,
                everyone: 0,
                group: 0,
                flags: 0,
            },
            flags: 0,
            asset_creator: Uuid::from_u128(1),
            // A take's item owner is the taker; the delete test below moves
            // it to the object owner.
            item_owner: Uuid::from_u128(1),
            // No admission but the attachment copy names its item.
            item_id: None,
        }
    }

    /// A frame the worker can post its replies to. No viewer is attached, so
    /// the frame resolves no recipient and drops each reply, as it does for a
    /// deleted-away owner.
    fn test_frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().unwrap())
    }

    #[test]
    fn a_single_bundle_serializes_as_original_xml_and_a_pair_as_coalesced() {
        let single = bundle(1);
        let xml = to_original_xml(&single.groups[0]);
        assert!(xml.contains("<SceneObjectGroup"));
        assert!(xml.contains("box"));
        let pair = bundle(2);
        assert!(to_coalesced_xml(&pair.groups).is_some());
    }

    #[test]
    fn store_deletes_collect_every_root_for_a_take_and_a_delete_and_none_for_a_copy() {
        let groups: Vec<_> = (0..2u128)
            .map(|index| ferroan_scene::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![{
                    let mut part = ferroan_scene::blank_part();
                    part.uuid = Uuid::from_u128(200 + index);
                    part.shape.pcode = 9;
                    part
                }],
            })
            .collect();
        let bundles = ferroan_scene::plan_bundles(
            Uuid::from_u128(1),
            DerezAction::Take,
            Uuid::nil(),
            groups,
            true,
        );
        let uuids = vec![Uuid::from_u128(200), Uuid::from_u128(201)];
        assert_eq!(store_delete_ids(DerezAction::Take, &bundles), uuids);
        assert_eq!(
            store_delete_ids(DerezAction::Delete, &bundles),
            uuids,
            "a trashed delete's rows go with the copy, as the worker's DeleteSceneObject does"
        );
        assert!(store_delete_ids(DerezAction::TakeCopy, &bundles).is_empty());
    }

    // The mock services below answer the worker's real HTTP path — the asset
    // document `RemoteAssetService.Store` posts and the
    // `XInventoryServicesConnector` forms — so the wire fields are pinned, not
    // only the plan the oracle replay compares.

    #[derive(Clone, Copy, PartialEq)]
    enum MockMode {
        /// The type lookup finds a folder and every add succeeds.
        Normal,
        /// The type lookup finds nothing.
        NoFolder,
        /// The first type lookup finds nothing and every later one does. This
        /// is what makes `CreateItemForObject`'s second Trash lookup
        /// (813–818) observable: the retry succeeds where the first missed, so
        /// a worker that skips it and one that repeats it cannot both pass.
        FirstLookupFails,
        /// The first add is refused; the later ones succeed.
        AddFails,
        /// The type lookup finds nothing and the root folder does, and the
        /// first add is refused; the later ones succeed.
        RootFolder,
        /// Both folder lookups find nothing and the first add is refused.
        NoFolders,
    }

    struct MockServices {
        mode: MockMode,
        folder: Uuid,
        root: Uuid,
        adds: AtomicUsize,
        type_lookups: AtomicUsize,
        recorded: Mutex<Vec<(String, Vec<u8>)>>,
        /// The asset store's gate (Q512). Empty for every case but the
        /// delayed-copy one: [`MockServices::hold_asset_store`] leaves a
        /// receiver here and the first `/assets/` call takes it and waits for
        /// its sender, so that one copy's store leg lands after whatever the
        /// frame posted next. A case that never arms it sees one uncontended
        /// lock and no delay.
        asset_gate: Arc<tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>>,
    }

    impl MockServices {
        fn record(&self, path: &str, body: Vec<u8>) {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((path.to_owned(), body));
        }

        fn bodies(&self, method: &str) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/xinventory")
                .map(|(_, body)| String::from_utf8_lossy(body).into_owned())
                .filter(|body| body.contains(&format!("METHOD={method}")))
                .collect()
        }

        /// The `TYPE` codes of the folder lookups, in the order the worker
        /// made them, and the principal each rode.
        fn lookup_types(&self) -> Vec<i32> {
            self.bodies("GETFOLDERFORTYPE")
                .iter()
                .map(|body| {
                    form_field(body, "TYPE")
                        .parse()
                        .unwrap_or_else(|_| panic!("the lookup body carries no TYPE: {body}"))
                })
                .collect()
        }

        fn lookup_principals(&self) -> Vec<Uuid> {
            self.bodies("GETFOLDERFORTYPE")
                .iter()
                .map(|body| principal_of(body))
                .collect()
        }

        fn paths(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }

        /// Arm the gate for one copy and hand back the sender that releases it
        /// (Q512's delayed copy). Call it before the copy's job rides: the next
        /// `/assets/` call waits here until the sender is sent, and the case
        /// after it is free to post whatever it likes to the frame.
        async fn hold_asset_store(&self) -> tokio::sync::oneshot::Sender<()> {
            let (sender, receiver) = tokio::sync::oneshot::channel();
            *self.asset_gate.lock().await = Some(receiver);
            sender
        }

        /// What the inventory service saw, in order: each `/xinventory` call's
        /// `METHOD` and the item ids it named. Two workers reach this service —
        /// the copy's add and the delete worker's `DeleteItems` — and their
        /// order is the whole of what a case reading it is for. The add names
        /// its row in `ID` and the delete repeats `ITEMS[]` per id, so both
        /// carry the uuid and the pair tells a case which item each call was
        /// about and not merely that two calls went.
        fn inventory_order(&self) -> Vec<(String, Vec<Uuid>)> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/xinventory")
                .map(|(_, body)| {
                    let body = String::from_utf8_lossy(body).into_owned();
                    let method = form_field(&body, "METHOD");
                    let ids = body
                        .split('&')
                        .filter_map(|pair| pair.split_once('='))
                        .filter(|(key, _)| *key == "ID" || *key == "ITEMS[]")
                        .filter_map(|(_, value)| Uuid::parse_str(value.trim()).ok())
                        .collect();
                    (method, ids)
                })
                .collect()
        }
    }

    /// The .NET serializer string document the asset service answers with.
    fn asset_reply(id: Uuid) -> String {
        crate::remote_asset::serializer_document(&id.to_string())
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    fn folder_reply(folder: Uuid, owner: Uuid, type_code: i32) -> String {
        named_folder_reply(folder, owner, type_code, "fixture")
    }

    /// [`folder_reply`] over a folder carrying a name of the caller's own.
    ///
    /// 680's parent read is the one place a case can tell the folder the item
    /// landed in from the folder above it, and 683–685's sentence names both, so
    /// the parent answers under a name of its own and not "fixture" twice
    /// (Q941).
    fn named_folder_reply(folder: Uuid, owner: Uuid, type_code: i32, name: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><folder type="List"><ParentID>00000000-0000-0000-0000-000000000000</ParentID><Type>{type_code}</Type><Version>1</Version><Name>{name}</Name><Owner>{owner}</Owner><ID>{folder}</ID></folder></ServerResponse>"#
        )
    }

    /// The name the mock's `GETFOLDER` answer carries, so a case that reads
    /// 686's alert can tell the folder the item landed in from the folder above
    /// it.
    const PARENT_NAME: &str = "Fixture root";

    /// One form field's value. Every pair is searched, not only the first:
    /// the requests lead with `METHOD`, so a first-pair-only read returns the
    /// empty string for `TYPE` and `PRINCIPAL`.
    fn form_field(body: &str, text: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == text)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    fn principal_of(body: &str) -> Uuid {
        body.split("PRINCIPAL=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .and_then(|text| Uuid::parse_str(text.trim()).ok())
            .unwrap_or_else(Uuid::nil)
    }

    fn item_fields(body: &str) -> HashMap<String, String> {
        ferroan_http::parse_query_string(body)
            .unwrap()
            .iter()
            .map(|(key, value)| {
                let text = match value {
                    ferroan_http::Field::Str(text) | ferroan_http::Field::Uuid(text) => {
                        text.clone()
                    }
                    _ => String::new(),
                };
                (key.clone(), text)
            })
            .collect()
    }

    /// A numeric field of an [`item_fields`] map, naming the field when the
    /// body lacks it or does not parse. The mock records what the worker sent,
    /// so a missing key means the request builder changed, not that the test
    /// is wrong.
    fn number_field(fields: &HashMap<String, String>, key: &str) -> i64 {
        fields
            .get(key)
            .unwrap_or_else(|| panic!("the recorded body carries no {key}"))
            .parse()
            .unwrap_or_else(|error| panic!("{key}: {error}"))
    }

    /// A uuid field of an [`item_fields`] map, the same way.
    fn uuid_field(fields: &HashMap<String, String>, key: &str) -> Uuid {
        Uuid::parse_str(
            fields
                .get(key)
                .unwrap_or_else(|| panic!("the recorded body carries no {key}")),
        )
        .unwrap_or_else(|error| panic!("{key}: {error}"))
    }

    /// A text field of an [`item_fields`] map, panicking when it is absent.
    fn text_field_of(fields: &HashMap<String, String>, key: &str) -> String {
        fields
            .get(key)
            .cloned()
            .unwrap_or_else(|| panic!("the recorded body carries no {key}"))
    }

    async fn mock_services(
        mode: MockMode,
        folder: Uuid,
        root: Uuid,
    ) -> (String, Arc<MockServices>) {
        let services = Arc::new(MockServices {
            mode,
            folder,
            root,
            adds: AtomicUsize::new(0),
            type_lookups: AtomicUsize::new(0),
            recorded: Mutex::new(Vec::new()),
            asset_gate: Arc::new(tokio::sync::Mutex::new(None)),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let assets = {
            let services = Arc::clone(&services);
            axum::routing::post(move |request: axum::extract::Request| {
                let services = Arc::clone(&services);
                async move {
                    // The gate Q512's delayed copy holds: empty for every other
                    // case, so this is one uncontended lock and no delay.
                    {
                        let mut gate = services.asset_gate.lock().await;
                        if let Some(receiver) = gate.take() {
                            let _ = receiver.await;
                        }
                    }
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    services.record("/assets/", bytes.to_vec());
                    let decoded = ferroan_services::decode_asset(&bytes).unwrap();
                    (axum::http::StatusCode::OK, asset_reply(decoded.asset.id))
                }
            })
        };
        let inventory = {
            let services = Arc::clone(&services);
            axum::routing::post(move |request: axum::extract::Request| {
                let services = Arc::clone(&services);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    services.record("/xinventory", bytes.to_vec());
                    let reply = if body.contains("METHOD=GETFOLDERFORTYPE") {
                        let seen = services.type_lookups.fetch_add(1, Ordering::SeqCst);
                        let misses = matches!(
                            services.mode,
                            MockMode::NoFolder | MockMode::NoFolders | MockMode::RootFolder
                        ) || (services.mode == MockMode::FirstLookupFails
                            && seen == 0);
                        if misses {
                            result_reply(false)
                        } else {
                            let type_code = form_field(&body, "TYPE").parse().unwrap_or(0);
                            folder_reply(services.folder, principal_of(&body), type_code)
                        }
                    } else if body.contains("METHOD=GETROOTFOLDER") {
                        if matches!(services.mode, MockMode::NoFolder | MockMode::NoFolders) {
                            result_reply(false)
                        } else {
                            // The root folder answers with its own id; the
                            // worker reads nothing but the id from either reply.
                            folder_reply(services.root, principal_of(&body), 0)
                        }
                    } else if body.contains("METHOD=GETFOLDER&") {
                        // Q941: 680's read of the folder the fallback landed the
                        // item in, whose name is 684–685's second clause. Before
                        // this arm the request fell into the add branch below and
                        // was counted as one, and its answer — a bare `RESULT`
                        // with no `folder` map — read as no parent at all, so the
                        // clause could not be witnessed here. The pin's own
                        // `GetFolder` wraps the read in a `try` and answers null
                        // on any exception (`XInventoryServicesConnector.cs`
                        // 630–647), which is the `Err` arm `placement_notice`
                        // documents and not this one.
                        named_folder_reply(services.root, principal_of(&body), 0, PARENT_NAME)
                    } else {
                        let seen = services.adds.fetch_add(1, Ordering::SeqCst);
                        let first_refused = matches!(
                            services.mode,
                            MockMode::AddFails | MockMode::RootFolder | MockMode::NoFolders
                        );
                        result_reply(!(first_refused && seen == 0))
                    };
                    (axum::http::StatusCode::OK, reply)
                }
            })
        };
        let app = axum::Router::new()
            .route("/assets/", assets)
            .route("/xinventory", inventory);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (base, services)
    }

    fn mock_clients(base: &str) -> (InventoryClient, AssetClient) {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        (
            InventoryClient::new(base, http.clone()).unwrap(),
            AssetClient::new(base, http).unwrap(),
        )
    }

    /// The stored asset carries the XML and the NUL byte `Utils.StringToBytes`
    /// terminates it with, the bundle owner as its creator (not the part's),
    /// and the root's name, description and object type; the item add carries
    /// every field the plan computed, over the worker's real HTTP path.
    #[tokio::test]
    async fn the_worker_stores_the_terminated_xml_and_every_item_field() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let agent = Uuid::from_u128(1);
        let mut bundle = bundle(1);
        // The asset creator is the bundle owner, which the plan can take from
        // an object the part creator does not own.
        bundle.asset_creator = Uuid::from_u128(9);
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.paths(),
            vec![
                "/assets/".to_owned(),
                "/xinventory".to_owned(),
                "/xinventory".to_owned(),
            ]
        );

        let stored_bytes = services
            .recorded
            .lock()
            .unwrap()
            .first()
            .map(|(_, body)| body.clone())
            .unwrap();
        let stored = ferroan_services::decode_asset(&stored_bytes).unwrap();
        assert!(!stored.data_nil);
        let mut expected = to_original_xml(&bundle.groups[0]).into_bytes();
        expected.push(0);
        assert_eq!(stored.asset.data, expected);
        assert_eq!(stored.asset.creator_id, Uuid::from_u128(9).to_string());
        assert_eq!(stored.asset.name, bundle.root.name);
        assert_eq!(stored.asset.description, bundle.root.description);
        assert_eq!(stored.asset.type_code, ASSET_TYPE_OBJECT as i8);

        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        let item = item_fields(&adds[0]);
        let want = [
            ("METHOD", "ADDITEM".to_owned()),
            ("Folder", Uuid::from_u128(0x10).to_string()),
            ("Owner", agent.to_string()),
            ("InvType", "6".to_owned()),
            ("AssetType", ASSET_TYPE_OBJECT.to_string()),
            ("Name", bundle.root.name.clone()),
            ("Description", bundle.root.description.clone()),
            ("CreatorId", bundle.root.creator_id.clone()),
            ("CreatorData", bundle.root.creator_data.clone()),
            ("CurrentPermissions", bundle.perms.current.to_string()),
            ("NextPermissions", bundle.perms.next.to_string()),
            ("BasePermissions", bundle.perms.base.to_string()),
            ("EveryOnePermissions", bundle.perms.everyone.to_string()),
            ("GroupPermissions", bundle.perms.group.to_string()),
            ("SaleType", bundle.root.sale_type.to_string()),
            ("SalePrice", bundle.root.sale_price.to_string()),
            ("Flags", bundle.flags.to_string()),
            ("GroupOwned", "False".to_owned()),
            ("GroupID", Uuid::nil().to_string()),
        ];
        for (key, value) in want {
            assert_eq!(
                item.get(key).map(String::as_str),
                Some(value.as_str()),
                "field {key}"
            );
        }
        let id = Uuid::parse_str(item.get("ID").unwrap()).unwrap();
        let asset_id = Uuid::parse_str(item.get("AssetID").unwrap()).unwrap();
        assert_ne!(id, Uuid::nil());
        assert_eq!(asset_id, stored.asset.id);
        assert!(item["CreationDate"].parse::<i64>().unwrap() > 0);
    }

    /// The id an attachment copy's row carries (Q512): the frame names the item
    /// before it enqueues the job and writes the same name into the group's
    /// `FromItemID`, because `AttachmentsModule.cs` 1204-1205 reads `items[0].ID`
    /// off the copy the worker made and puts that id on the group — and the
    /// worker has no channel back to the frame (D6), so the name travels in the
    /// job. The row below is therefore the row the group names, and a job that
    /// lost its name would store a `Uuid::new_v4()` no group mentions, which the
    /// 844-846 guard reads as a temporary wear and refuses to lift.
    #[tokio::test]
    async fn the_attachment_copy_stores_the_row_the_job_named() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let named = Uuid::from_u128(0x5120_0700);
        copy_job(
            TakeJob {
                agent: Uuid::from_u128(1),
                action: DerezAction::TakeCopy,
                destination: Uuid::nil(),
                groups: vec![root_group(700, 1)],
                // An attachment copy is the region's own door and parks no
                // script call on its verdict.
                call: None,
                named_item: Some(named),
            },
            &inventory,
            &assets,
            None,
            &test_frame(),
            false,
        )
        .await;

        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1, "the named copy stored no row");
        let item = item_fields(&adds[0]);
        assert_eq!(
            item.get("ID").map(String::as_str),
            Some(named.to_string().as_str()),
            "the row carries the id the caller named"
        );
    }

    /// A folder lookup that finds nothing leaves the packet's destination as
    /// the folder, the way `CreateItemForObject`'s null-folder tail does.
    #[tokio::test]
    async fn a_folder_lookup_that_finds_nothing_leaves_the_packet_destination() {
        let (base, services) = mock_services(
            MockMode::NoFolder,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let agent = Uuid::from_u128(1);
        let bundle = bundle(1);
        let destination = Uuid::from_u128(0x30);
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                destination,
                &inventory,
                &assets
            )
            .await
        );

        let lookups = services.bodies("GETFOLDERFORTYPE");
        assert_eq!(lookups.len(), 1);
        assert!(lookups[0].contains("TYPE=6"));
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(destination.to_string().as_str())
        );
    }

    /// A delete whose packet carries no destination repeats the Trash lookup
    /// when the first finds nothing (`CreateItemForObject` 813–818): the guard
    /// is `folderID.IsZero() && folder is null`, so the repeat runs before the
    /// 869–871 tail and the copy takes the folder the repeat found. The mock
    /// answers every type with one folder id, so what tells the two apart is
    /// the lookup sequence: a worker that skips the repeat asks Objects (6)
    /// from `AddInventoryItem`'s fallback instead, and asks it once, not twice.
    #[tokio::test]
    async fn a_delete_with_no_destination_repeats_the_trash_lookup() {
        let (base, services) = mock_services(
            MockMode::FirstLookupFails,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        bundle.folder = FolderSpec::Trash;
        bundle.item_owner = owner;
        bundle.asset_creator = owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Delete,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![
                ferroan_scene::FOLDER_TYPE_TRASH,
                ferroan_scene::FOLDER_TYPE_TRASH
            ],
            "the Trash lookup and its 813–818 repeat, not a second folder type"
        );
        assert_eq!(
            services.lookup_principals(),
            vec![owner, owner],
            "both lookups ride the item owner"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str()),
            "the folder the repeat found"
        );
    }

    /// A delete whose packet carries a destination does not repeat the lookup:
    /// the guard at 813 is `folderID.IsZero() && folder is null`, so a
    /// non-zero destination skips 815–818 and 869–871 takes the destination as
    /// the folder. The viewer's trash delete sends the Trash category id here,
    /// so a lookup that finds nothing still puts the copy where the viewer
    /// asked. This is the arm Ferroan lost while the destination stayed zero
    /// on every delete.
    #[tokio::test]
    async fn a_delete_with_a_destination_does_not_repeat_the_trash_lookup() {
        let (base, services) = mock_services(
            MockMode::FirstLookupFails,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let owner = Uuid::from_u128(9);
        let destination = Uuid::from_u128(0x30);
        let mut bundle = bundle(1);
        bundle.folder = FolderSpec::Trash;
        bundle.item_owner = owner;
        bundle.asset_creator = owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Delete,
                &frame,
                destination,
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![ferroan_scene::FOLDER_TYPE_TRASH],
            "the 813 guard skips the repeat for a non-zero destination"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(destination.to_string().as_str()),
            "869–871 uses the packet's destination"
        );
    }

    /// The repeat asks Trash whatever the first lookup asked: 815 tests the
    /// action, not the folder it missed. A delete of another's object resolves
    /// Lost and Found (16) at 800, and when that finds nothing the 818 repeat
    /// asks Trash (14), not Lost and Found again.
    #[tokio::test]
    async fn a_delete_of_another_s_object_repeats_with_trash_not_lost_and_found() {
        let (base, services) = mock_services(
            MockMode::FirstLookupFails,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        bundle.folder = FolderSpec::LostAndFound;
        bundle.item_owner = owner;
        bundle.asset_creator = owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Delete,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![
                ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND,
                ferroan_scene::FOLDER_TYPE_TRASH
            ],
            "Lost and Found first, then the 818 Trash repeat"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str()),
            "the Trash folder the repeat found"
        );
    }

    /// A return's folder (Q657): the Lost and Found lookup rides the item
    /// owner's principal (`CreateItemForObject` 807-811 dumps the copy to the
    /// item owner's Lost and Found, whatever the returner asked for), and a
    /// lookup that finds it stops the tail — one lookup, one add.
    #[tokio::test]
    async fn a_return_takes_the_lost_and_found_folder_it_first_finds() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let item_owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        bundle.item_owner = item_owner;
        bundle.asset_creator = item_owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Return,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND],
            "the found lookup ends the tail"
        );
        assert_eq!(
            services.lookup_principals(),
            vec![item_owner],
            "the lookup rides the item owner, not the returner"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str()),
            "the folder the lookup found"
        );
    }

    /// A return of the returner's own box repeats Lost and Found when the
    /// first lookup finds nothing (829-832): the object's owner is the
    /// returner, so the retry asks the same type again on the same principal.
    #[tokio::test]
    async fn a_return_of_one_s_own_box_repeats_lost_and_found() {
        let (base, services) = mock_services(
            MockMode::FirstLookupFails,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let item_owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        // The bundle's box belongs to uuid 1, and the returner is uuid 1.
        bundle.item_owner = item_owner;
        bundle.asset_creator = item_owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Return,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![
                ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND,
                ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND
            ],
            "the 829-832 retry, not a second folder type"
        );
        assert_eq!(
            services.lookup_principals(),
            vec![item_owner, item_owner],
            "both lookups ride the item owner"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str()),
            "the folder the retry found"
        );
    }

    /// A return of another's box asks Objects, not Lost and Found (820-828):
    /// the pin compares the root part's owner with the returner — not the
    /// item's last owner, which a group-deeded box's item carries. Here the
    /// returner is the box's last owner and item owner, and the box is the
    /// group's: a worker that compared the item owner would retry Lost and
    /// Found instead.
    #[tokio::test]
    async fn a_return_of_another_s_box_asks_objects_not_lost_and_found() {
        let (base, services) = mock_services(
            MockMode::FirstLookupFails,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let group = Uuid::from_u128(7);
        let last_owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        let part = &mut bundle.groups[0].parts[0];
        part.owner_id = group;
        part.group_id = group;
        part.last_owner_id = last_owner;
        bundle.item_owner = last_owner;
        bundle.asset_creator = last_owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                last_owner,
                DerezAction::Return,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![
                ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND,
                ferroan_scene::FOLDER_TYPE_OBJECT
            ],
            "the object's owner is the group, not the returner, so the tail asks Objects"
        );
        assert_eq!(
            services.lookup_principals(),
            vec![last_owner, last_owner],
            "both lookups ride the item owner"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str()),
            "the folder the Objects lookup found"
        );
    }

    /// A return whose lookups all miss rides the zero folder `Scene.
    /// returnObjects` passed (3557) into `AddInventoryItem`'s fallback (813-833
    /// ends with the zero destination): the fallback's own type lookup misses,
    /// the root folder answers, and the single add the fallback rode carries
    /// it. (The mock's `RootFolder` mode refuses the first add, so the wire
    /// evidence is the sequence and the folder the add rode, not an accepted
    /// item.)
    #[tokio::test]
    async fn a_return_whose_lookups_all_miss_rides_the_zero_folder_to_the_root() {
        let (base, services) = mock_services(
            MockMode::RootFolder,
            Uuid::from_u128(0x11),
            Uuid::from_u128(0x21),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let item_owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        bundle.item_owner = item_owner;
        bundle.asset_creator = item_owner;
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(2),
                DerezAction::Return,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(
            services.lookup_types(),
            vec![
                ferroan_scene::FOLDER_TYPE_LOST_AND_FOUND,
                ferroan_scene::FOLDER_TYPE_OBJECT,
                ferroan_scene::FOLDER_TYPE_OBJECT,
            ],
            "the miss, the 820-828 Objects tail, and the fallback's type lookup — the zero folder's mark"
        );
        assert_eq!(services.bodies("GETROOTFOLDER").len(), 1);
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x21).to_string().as_str()),
            "the add the fallback rode carries the root folder"
        );
    }

    /// A refused add falls back to the type folder and adds again, the way
    /// `Scene.AddInventoryItem` does; the first add still rode the explicit
    /// folder the packet carried.
    #[tokio::test]
    async fn a_refused_add_falls_back_to_the_type_folder() {
        let (base, services) = mock_services(
            MockMode::AddFails,
            Uuid::from_u128(0x11),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let agent = Uuid::from_u128(1);
        let mut bundle = bundle(1);
        let explicit = Uuid::from_u128(0x30);
        bundle.folder = FolderSpec::Explicit(explicit);
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 2);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(explicit.to_string().as_str())
        );
        assert_eq!(
            item_fields(&adds[1]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x11).to_string().as_str())
        );
        assert_eq!(services.bodies("GETFOLDERFORTYPE").len(), 1);
    }

    /// A refused add whose type folder is gone lands in the principal's root
    /// folder: `Scene.AddInventoryItem`'s `GetRootFolder` step (639–643), over
    /// the worker's real HTTP path. The root folder answers with its own id,
    /// distinct from the type folder the other modes use.
    #[tokio::test]
    async fn a_refused_add_without_a_type_folder_lands_in_the_root_folder() {
        let (base, services) = mock_services(
            MockMode::RootFolder,
            Uuid::from_u128(0x11),
            Uuid::from_u128(0x21),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let agent = Uuid::from_u128(1);
        let mut bundle = bundle(1);
        let explicit = Uuid::from_u128(0x30);
        bundle.folder = FolderSpec::Explicit(explicit);
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(services.bodies("GETFOLDERFORTYPE").len(), 1);
        let roots = services.bodies("GETROOTFOLDER");
        assert_eq!(roots.len(), 1);
        assert!(roots[0].contains(&format!("PRINCIPAL={agent}")));
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 2);
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(explicit.to_string().as_str())
        );
        assert_eq!(
            item_fields(&adds[1]).get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x21).to_string().as_str()),
            "the item landed in the root folder, not the type folder"
        );
    }

    /// When both folder lookups find nothing the fallback refuses: the arm
    /// logs "could not find a root folder" and returns, as the pin's warning
    /// and `return false` do (646–648), so no second add rides and the item
    /// stays out of every folder. The copy keeps the item either way, the
    /// pin dropping `AddInventoryItem`'s result (InventoryAccessModule.cs
    /// 631) as it does the store's.
    #[tokio::test]
    async fn a_missing_root_folder_refuses_the_fallback_add() {
        let (base, services) = mock_services(
            MockMode::NoFolders,
            Uuid::from_u128(0x11),
            Uuid::from_u128(0x21),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let agent = Uuid::from_u128(1);
        let mut bundle = bundle(1);
        let explicit = Uuid::from_u128(0x30);
        bundle.folder = FolderSpec::Explicit(explicit);
        let frame = test_frame();
        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        assert_eq!(services.bodies("GETFOLDERFORTYPE").len(), 1);
        let roots = services.bodies("GETROOTFOLDER");
        assert_eq!(roots.len(), 1);
        assert!(roots[0].contains(&format!("PRINCIPAL={agent}")));
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1, "the refusal arm posts no second add");
        assert_eq!(
            item_fields(&adds[0]).get("Folder").map(String::as_str),
            Some(explicit.to_string().as_str())
        );
    }

    /// Q941: the take's fallback tells its owner where the item landed **before**
    /// it tells it the item exists. 661's `ChangePlacement` is inside
    /// `AddInventoryItem`, so the pin's three messages go out ahead of
    /// `CopyBundleToInventory`'s 632–640 reply, and this is the take road's half
    /// of that order: 681's removal and 682's bulk update on the event-queue sink
    /// the region installs at startup (`startup.rs` 2337), 686's alert on the
    /// owner's own feed, and packet 267 after all three.
    ///
    /// What is pinned here is the road and not the bytes. The two elements'
    /// contents are `placement.rs`'s own tests, transcribed from 13561–13586 and
    /// 13618–13700; what only this case can say is that the take road posts them
    /// at all, to the item's owner and not to the agent who raised the job, with
    /// the seat's own session and not a nil, and ahead of the reply. The folder
    /// names are the mock's service answers — the type folder's and the parent
    /// 680 read — and the sentence over them is 683–685's.
    #[tokio::test]
    async fn a_refused_take_add_tells_the_owner_where_it_landed_before_the_reply() {
        use ferroan_scene::{AvatarLook, AvatarPacket, DeleteRights, ViewerLink};
        use std::sync::atomic::AtomicBool;

        let (base, services) = mock_services(
            MockMode::AddFails,
            Uuid::from_u128(0x11),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        // A take-copy's item owner is the taker (`plan_bundles_named`), so the
        // deleter, the owner and the seated viewer are one agent here and 676's
        // presence read cannot be told apart from the packet's agent. A delete of
        // another's object is the road that moves the owner off the deleter, and
        // no case drives that road's fallback.
        let agent = Uuid::from_u128(1);
        // The seat's own session: the value `circuit_dispatch.rs`'s attach
        // site hands `TerrainFrame::new_feed_for` and 13574 writes into
        // 681's element. Not nil, which is the seam's default and not a
        // circuit's.
        let session = Uuid::from_u128(0x941);
        let mut bundle = bundle(1);
        let explicit = Uuid::from_u128(0x30);
        bundle.folder = FolderSpec::Explicit(explicit);

        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let elements: Arc<Mutex<Vec<(Uuid, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&elements);
        frame
            .set_give_sender(Arc::new(move |to, bytes| {
                sink.lock()
                    .unwrap_or_else(|poison| poison.into_inner())
                    .push((to, String::from_utf8_lossy(bytes).into_owned()));
            }))
            .unwrap()
            .wait()
            .await
            .unwrap();
        let feed = frame.new_feed_for(session);
        frame
            .attach(
                agent,
                ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Take".into(),
                        last_name: "Resident".into(),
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
        // The attach's own announce is not the subject.
        let _ = feed.take_avatar_packets(usize::MAX);

        assert!(
            copy_bundle(
                &bundle,
                agent,
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );
        // The barrier over the frame's one channel: every post the copy made has
        // been applied when this answers, so what is read below is the whole
        // delivery and not its first half.
        frame.frames().unwrap().wait().await.unwrap();

        let recorded = elements
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        assert_eq!(
            recorded.len(),
            2,
            "681's removal and 682's bulk update, and no third element: {recorded:?}"
        );
        assert_eq!(recorded[0].0, agent, "681's element is the owner's own");
        assert_eq!(recorded[1].0, agent, "682's element is the owner's own");
        let (removal, bulk) = (&recorded[0].1, &recorded[1].1);
        assert!(
            removal.contains("<string>RemoveInventoryItem</string>"),
            "the first element is 13575's removal and not the bulk: {removal}"
        );
        assert!(
            removal.contains(&format!("<key>SessionID</key><uuid>{session}</uuid>")),
            "13574's SessionID is the seated viewer's own and neither nil nor the item's id: {removal}"
        );
        assert!(
            bulk.contains("<string>BulkUpdateInventory</string>"),
            "the second element is 13618's bulk update: {bulk}"
        );

        // The two ids the elements must carry are read back off what the service
        // was asked, not off the notice: the fallback's folder and the item the
        // second add stored.
        let added = services.bodies("ADDITEM");
        assert_eq!(
            added.len(),
            2,
            "one refused add and one fallback: {added:?}"
        );
        let stored = uuid_field(&item_fields(&added[1]), "ID");
        assert!(
            bulk.contains(&format!(
                "<key>FolderID</key><uuid>{}</uuid>",
                Uuid::from_u128(0x11)
            )),
            "682's element carries the folder 658 stored the item in, which is the type folder and not the one the packet named: {bulk}"
        );
        assert!(
            bulk.contains(&format!("<key>ItemID</key><uuid>{stored}</uuid>")),
            "682's element carries the one item the second add stored: {bulk}"
        );
        assert!(
            !bulk.contains(&explicit.to_string()) && !removal.contains(&explicit.to_string()),
            "neither element names the folder the packet asked for and was refused: {removal} {bulk}"
        );

        let packets = feed.take_avatar_packets(usize::MAX);
        assert_eq!(
            packets.len(),
            2,
            "686's alert and 632's reply, and nothing else on the owner's feed"
        );
        let AvatarPacket::AgentAlertModal(alert, modal) = &packets[0] else {
            panic!(
                "686's alert is the first packet on the owner's feed, ahead of the reply: \
                 {:?}",
                packets
            );
        };
        assert!(!modal, "686 passes `false`, as 3232's modal caller does");
        assert_eq!(
            alert.as_str(),
            format!("The item was placed in folder fixture under {PARENT_NAME}").as_str(),
            "683–685's sentence over the type folder's name and the parent 680 read"
        );
        assert!(
            matches!(packets[1], AvatarPacket::CreateUpdate(_)),
            "632's reply follows the three and is not one of them: {packets:?}"
        );
    }

    /// One admitted group with a pinned root uuid and owner.
    fn root_group(root: u128, owner: u128) -> ferroan_scene::ObjectGroup {
        let mut part = ferroan_scene::blank_part();
        part.uuid = Uuid::from_u128(root);
        part.owner_id = Uuid::from_u128(owner);
        part.name = format!("box {root}");
        part.shape.pcode = 9;
        ferroan_scene::ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }
    }

    /// One admitted group with a pinned root uuid, local id and owner, and
    /// the masks the frame tests' admitted prims carry, so the store proof's
    /// admission reads the same as the frame's. The creator, the sale fields
    /// and the two outer masks are set to values no other field of the copy
    /// shares: the store proof compares each delivered reply block with the
    /// `ADDITEM` body the worker recorded for it, and a field whose value two
    /// other fields also carry cannot show a mirror that reads the wrong one.
    /// `base_mask` stays equal to `owner_mask` and cannot be given a different
    /// value here: `add_permissions` (`AddPermissions` 665–712) returns the
    /// same value for both in either arm — the propagate arm assigns one `base`
    /// to both fields, and the other arm's `current` is `effective` masked by a
    /// set `effective` is already a subset of — so a mirror that reads the
    /// wrong one produces the same bytes in every implementation.
    fn admitted_group(root: u128, local_id: u32, owner: Uuid) -> ferroan_scene::ObjectGroup {
        use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_MOVE, PERM_TRANSFER};
        let mut group = root_group(root, 0);
        // The owner and the rest move off root_group's placeholders.
        let part = &mut group.parts[0];
        part.local_id = local_id;
        part.owner_id = owner;
        part.last_owner_id = owner;
        part.name = format!("box {root:x}");
        // A creator text that parses, so `Item.CreatorIdAsUuid`'s parse is
        // observable instead of always falling back to zero.
        part.creator_id = Uuid::from_u128(0x45).to_string();
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        part.everyone_mask = PERM_MOVE;
        part.group_mask = PERM_TRANSFER;
        part.sale_price = 250;
        part.sale_type = 1;
        group
    }

    /// The root uuids a stored snapshot holds.
    fn roots_of(stored: &[ferroan_scene::ObjectGroup]) -> Vec<Uuid> {
        stored
            .iter()
            .flat_map(|group| group.parts.iter())
            .map(|part| part.uuid)
            .collect()
    }

    /// The worker's loop and the job's ordering: every job on the channel is
    /// copied, in order, and a take queues its store rows only once the copy
    /// ran (`InventoryDeQueueAndDelete` 123–146 — `DeleteSceneObject` follows
    /// `CopyToInventory`, 131–135). A take-copy leaves the prims, so it queues
    /// nothing. Each receipt frees one `region.take-jobs` slot the frame
    /// reserved before the copy, so the counter ends where it began.
    #[tokio::test]
    async fn the_worker_copies_every_job_and_queues_the_store_rows_once() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (backup_tx, mut backup_rx) = tokio::sync::mpsc::channel(4);
        // The frame reserves one slot per admitted call before it copies.
        let waiting = Arc::new(AtomicUsize::new(0));
        let inbox = TakeInbox::new(rx, Arc::clone(&waiting));
        let worker = tokio::spawn(run(
            inbox,
            inventory,
            assets,
            Some(backup_tx),
            test_frame(),
            true,
        ));
        for index in 0..2u128 {
            let root = root_group(500 + index, 1);
            waiting.fetch_add(1, Ordering::AcqRel);
            tx.send(TakeJob {
                agent: Uuid::from_u128(1),
                // The first job takes, the second copies.
                action: if index == 1 {
                    DerezAction::TakeCopy
                } else {
                    DerezAction::Take
                },
                destination: Uuid::nil(),
                groups: vec![root],
                // A viewer's derez door asks for no verdict.
                call: None,
                named_item: None,
            })
            .await
            .unwrap();
        }
        // The channel closes, the worker drains it and returns.
        drop(tx);
        worker.await.unwrap();
        assert_eq!(
            waiting.load(Ordering::Acquire),
            0,
            "each receipt freed its reserved slot"
        );

        assert_eq!(services.bodies("ADDITEM").len(), 2);
        assert_eq!(
            services
                .paths()
                .iter()
                .filter(|path| *path == "/assets/")
                .count(),
            2
        );
        // Each job queues its own rows, once, after its copy ran: the take's
        // root and nothing of the take-copy's.
        let queued = backup_rx.recv().await.expect("the take queued its rows");
        assert_eq!(queued.batch.delete, vec![Uuid::from_u128(500)]);
        assert!(queued.batch.save.is_empty());
        assert!(!queued.finish);
        assert!(backup_rx.try_recv().is_err(), "the take-copy queued none");
    }

    /// Everything a subscriber formatted, so an assertion's failure can say what
    /// the worker did instead of that it did something else. The same shape
    /// `main.rs`'s and `rez_drive.rs`'s test modules carry; the registration of
    /// the always-interested dispatchers is [`ferroan_testkit::log_capture`]'s,
    /// which is what keeps this capture from losing a line to another test's
    /// thread (`docs/found/Q817.md`).
    #[derive(Clone, Default)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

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

    fn captured_text(lines: &CapturedLines) -> String {
        String::from_utf8(
            lines
                .0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .expect("the subscriber formats UTF-8")
    }

    /// The verdict post itself, witnessed through the one refusal it can meet
    /// from this side of the crate.
    ///
    /// A job carrying a call identifier is a parked script call's, and the
    /// worker posts the copy's verdict for it; a job carrying none is a viewer's
    /// own derez door's, which asks for no verdict and is never posted at all.
    /// The worker's own guard is an `if let Some(call)` around the post, so with
    /// no identifier `TerrainFrame::take_verdict` is never reached: neither the
    /// door nor its error line is met, and the capture below counts one refusal
    /// rather than two. The frame's own `take_verdict` does remove nothing and
    /// return for an identifier no call waits for — that is the viewer's derez
    /// door's case, and it is a different one from this guard. Nothing else
    /// in this crate drives the worker over a job with an identifier — the rig
    /// above takes and deletes through `derez_take` and `derez_delete`, both of
    /// which ask for none, and the scene replay answers its own jobs with a
    /// stand-in copier — so the post could be deleted and every test here stay
    /// green while every parked `llTransferOwnership` fell through to the
    /// lane's deadline unanswered.
    ///
    /// The frame is stopped, which refuses the post and makes the worker's own
    /// error line the observable. The claim is therefore the narrow one: the
    /// worker **reaches the door**, once and only for the job that carries an
    /// identifier. What the frame then does with a verdict that reaches a parked
    /// call — the group gone, the call answered the pin's 0 — is the scene
    /// replay's witness, and it reaches it through the same public
    /// [`TerrainFrame::take_verdict`] the worker posts through. An end-to-end
    /// version of both halves in one test needs a region-side door that parks a
    /// transfer, and there is none: `Request::TransferOwnership` is `pub(crate)`
    /// to the scene crate and the parking happens inside its handler, so it
    /// would mean joining this module's store-and-worker rig with `main.rs`'s
    /// script rig and making two private test helpers reachable across modules.
    ///
    /// The current-thread runtime is declared and not left to the attribute's
    /// default, because the capture is a thread-local default and the worker is
    /// a task this test polls here.
    #[tokio::test(flavor = "current_thread")]
    async fn the_worker_posts_a_verdict_only_for_a_job_that_carries_a_call() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (backup_tx, mut backup_rx) = tokio::sync::mpsc::channel(8);
        let waiting = Arc::new(AtomicUsize::new(0));
        let inbox = TakeInbox::new(rx, Arc::clone(&waiting));
        let frame = test_frame();
        // A stopped frame refuses every post, which is what makes the worker's
        // own readout the observable below and what the two refusals counted
        // there witness about the frame rather than about the worker.
        frame.stop();
        // `stop` only queues the request: the run loop answers it by returning
        // and the receiving end drops with it, so until that has happened a
        // post succeeds and none of the refusals below has occurred yet.
        // Waiting on the door the worker posts through is what makes those
        // counts a witness rather than a race between the worker's speed and
        // the frame thread's, which on a loaded host the worker used to win
        // and the capture come back empty. The bound and the shape are the
        // stopped-region test in `land_console.rs`'s. A verdict no call waits
        // for is dropped, and the frame is on its way out, so the probes cost
        // nothing and the subscriber below is not yet installed to catch them.
        let mut refused = false;
        for _ in 0..500 {
            if frame.take_verdict(0, false).is_err() {
                refused = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
        assert!(
            refused,
            "the stopped frame went on accepting a post, so the refusals \
             counted below would witness nothing"
        );
        let lines = CapturedLines::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(lines.clone())
            .with_max_level(tracing::Level::ERROR)
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);
        let worker = tokio::spawn(run(
            inbox,
            inventory,
            assets,
            Some(backup_tx),
            Arc::clone(&frame),
            true,
        ));
        // One job carrying an identifier, one carrying none: a parked call's and
        // a viewer's derez door's, in the one order that cannot pass by having
        // the two answer the same way.
        for (index, call) in [Some(451u64), None].into_iter().enumerate() {
            waiting.fetch_add(1, Ordering::AcqRel);
            tx.send(TakeJob {
                agent: Uuid::from_u128(1),
                action: DerezAction::Take,
                destination: Uuid::nil(),
                groups: vec![root_group(600 + index as u128, 1)],
                call,
                named_item: None,
            })
            .await
            .unwrap();
        }
        // The channel closes, the worker drains it and returns.
        drop(tx);
        worker.await.unwrap();

        let text = captured_text(&lines);
        // Both jobs ran their copy against the mock services, so the worker
        // reached the end of the loop twice and the frame refused each one's
        // item reply: that is the frame being stopped, witnessed rather than
        // assumed, and without it the missing verdict line below could mean a
        // worker that never got as far as the post.
        assert_eq!(
            services.bodies("ADDITEM").len(),
            2,
            "both jobs copied their bundle; captured:\n{text}"
        );
        assert_eq!(
            text.matches("the create-update reply for item").count(),
            2,
            "the stopped frame refused both jobs' item replies; captured:\n{text}"
        );
        assert_eq!(
            text.matches("the copy verdict for 1 roots was not posted")
                .count(),
            1,
            "exactly one of the two jobs carried a call identifier, so exactly \
             one verdict was posted and exactly one was refused; captured:\n{text}"
        );
        // Each receipt freed its reserved slot, as the ordering test above
        // requires, so the counter ends where it began.
        assert_eq!(waiting.load(Ordering::Acquire), 0);
        let first = backup_rx.recv().await.expect("the take queued its rows");
        assert_eq!(first.batch.delete, vec![Uuid::from_u128(600)]);
        assert!(
            backup_rx.recv().await.is_some(),
            "the second take queued too"
        );
        assert!(backup_rx.try_recv().is_err());
    }

    /// A bundle with no groups has no XML, and `copy_bundle` refuses rather
    /// than store an empty asset; the job then stops before its store rows, as
    /// the C# exception skips every `DeleteSceneObject` with it. The plan never
    /// yields such a bundle — every group it bundles has its root part — so the
    /// refusal is driven here directly.
    #[tokio::test]
    async fn a_bundle_with_no_groups_refuses_rather_than_store_an_empty_asset() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let mut bundle = bundle(1);
        bundle.groups.clear();
        let frame = test_frame();
        assert!(
            !copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Take,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );
        assert!(services.paths().is_empty(), "nothing was stored or added");
    }

    /// A trashed delete's copy (Q213): the item owner is the object owner,
    /// not the deleter; the folder lookup rides that owner's principal
    /// (`CreateItemForObject` 794–806: the deleter's own object goes to
    /// Trash under the owner's id); the item carries the object owner; and
    /// the job queues the group's store rows like a take's.
    #[tokio::test]
    async fn a_trashed_delete_carries_the_object_owner_and_its_store_rows() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        let deleter = Uuid::from_u128(1);
        let object_owner = Uuid::from_u128(9);
        let mut bundle = bundle(1);
        bundle.folder = FolderSpec::Trash;
        bundle.item_owner = object_owner;
        bundle.asset_creator = object_owner;
        assert!(
            copy_bundle(
                &bundle,
                deleter,
                DerezAction::Delete,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );

        // The Trash lookup rides the object owner's principal and type 14.
        let lookups = services.bodies("GETFOLDERFORTYPE");
        assert_eq!(lookups.len(), 1);
        assert!(lookups[0].contains("TYPE=14"), "the Trash folder type");
        assert!(
            lookups[0].contains(&format!("PRINCIPAL={object_owner}")),
            "the lookup principal is the object owner, not the deleter"
        );
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 1);
        let item = item_fields(&adds[0]);
        assert_eq!(
            item.get("Owner").map(String::as_str),
            Some(object_owner.to_string().as_str()),
            "the item owner is the object owner, not the deleter"
        );
        assert_eq!(
            item.get("Folder").map(String::as_str),
            Some(Uuid::from_u128(0x10).to_string().as_str())
        );

        // The job's store rows go like a take's: the bundle's roots.
        let uuids = store_delete_ids(DerezAction::Delete, &[bundle]);
        assert_eq!(uuids, vec![Uuid::from_u128(100)]);
    }

    /// `CreateItemForObject`'s zero-userID guard (764–767): a delete whose
    /// item owner is zero — a group-owned object whose last owner was never
    /// set — copies nothing: no lookup, no asset, no item. The job's store
    /// rows still go, as the worker's `DeleteSceneObject` ignores the copy
    /// result.
    #[tokio::test]
    async fn a_zero_item_owner_skips_the_copy_whole() {
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        let mut bundle = bundle(1);
        bundle.folder = FolderSpec::LostAndFound;
        bundle.item_owner = Uuid::nil();
        assert!(
            copy_bundle(
                &bundle,
                Uuid::from_u128(1),
                DerezAction::Delete,
                &frame,
                Uuid::nil(),
                &inventory,
                &assets
            )
            .await
        );
        assert!(services.paths().is_empty(), "nothing was stored or added");
        let uuids = store_delete_ids(DerezAction::Delete, &[bundle]);
        assert_eq!(uuids, vec![Uuid::from_u128(100)], "the rows still go");
    }

    /// The SQLite delete-to-trash proof (Q213): the rows a Take, a
    /// Delete-with-trash and a Delete-without-trash leave behind go through
    /// the real path — the frame's admission, the copy worker's store-delete
    /// batch and the backup writer's SQL into a copy of the region store
    /// fixture — and the reopened store no longer holds them. The untouched
    /// group stays, and the frame's own shutdown backup (`force_backup`, what
    /// `main.rs` `finish_object_backup` sends) does not bring the deleted
    /// groups back: every group is described before the derez, so each removed
    /// group is dirty *and* hidden, and the batch the frame collects holds only
    /// the survivor. The two admitted copies answer the deleter with
    /// `UpdateCreateInventoryItem` while the plain delete, which copies
    /// nothing, answers nobody. Cross-backend reopens and the viewer-driven
    /// sequences stay in the P2.12 manifest.
    #[tokio::test]
    async fn the_store_loses_taken_and_deleted_groups_and_keeps_the_rest() {
        use ferroan_scene::{
            AvatarLook, AvatarPacket, DeleteRights, ObjectStoreKind, Presence, ViewerLink,
            open_objects,
        };
        use std::sync::atomic::AtomicBool;

        let dir = ferroan_testkit::TempDir::new("ferroan-q213-store");
        let path = dir.path().join("objects.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/regionstore/objects.db"),
            &path,
        )
        .unwrap();
        let connection = format!("Data Source={};Version=3", path.display());
        // The test's own region: the fixture's seeded rows live in another
        // one and stay out of every reading.
        let region = Uuid::parse_str("00000000-0000-4000-8000-000000000213").unwrap();
        let store = crate::config::ObjectStore {
            connection: connection.clone(),
            kind: ObjectStoreKind::Sqlite,
        };

        let owner = Uuid::from_u128(1);
        let taken = Uuid::from_u128(0x41);
        let trashed = Uuid::from_u128(0x42);
        let plain = Uuid::from_u128(0x43);
        let kept = Uuid::from_u128(0x44);
        let groups = vec![
            admitted_group(0x41, 10, owner),
            admitted_group(0x42, 11, owner),
            admitted_group(0x43, 12, owner),
            admitted_group(0x44, 13, owner),
        ];
        let frame =
            Arc::new(TerrainFrame::with_objects(None, Arc::new(groups.clone()), None).unwrap());

        // The writer over the copied fixture: its SQL is what the reopened
        // store is checked against.
        let inbox = frame
            .take_backup_inbox()
            .expect("the frame has a backup inbox");
        let _writer = crate::objects::spawn_backup_writer(
            inbox,
            store,
            region,
            ferroan_scene::DefaultParcel {
                id: Uuid::nil(),
                owner: Uuid::nil(),
                claim_date: 0,
                local_id: 1,
            },
        );
        // The region installs a backup policy at startup (`main.rs`
        // `start_object_backup`) and `Scene` defaults to `use_backup: false`,
        // so without this the forced collection below returns an empty batch
        // and every assertion after it passes on nothing. `periodic` stays
        // off: an automatic backup would commit the dirty marks before the
        // derez, which is the same vacuity by another route.
        frame
            .install_backup(ferroan_scene::BackupPolicy {
                use_backup: true,
                periodic: false,
                ..Default::default()
            })
            .expect("the frame takes the policy request")
            .wait()
            .await
            .expect("the policy installs");

        // Seed the store through the same queue the frame's backups ride.
        let (tx, ack) = tokio::sync::oneshot::channel();
        frame
            .backup_sender()
            .send(QueuedBackup {
                batch: BackupBatch {
                    save: groups.clone(),
                    delete: Vec::new(),
                },
                land: None,
                removals: Vec::new(),
                done: Some(tx),
                finish: false,
            })
            .await
            .unwrap();
        ack.await.unwrap().unwrap();
        let stored = open_objects(&connection, region, ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        let mut present = roots_of(&stored);
        present.sort_unstable();
        let mut wanted = vec![taken, trashed, plain, kept];
        wanted.sort_unstable();
        assert_eq!(present, wanted, "the seed batch stored every group");

        // The copy worker over the mock services, wired the way the region
        // task wires it.
        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        let _worker = spawn(
            frame.take_inbox().expect("the frame has a take inbox"),
            inventory,
            assets,
            Some(frame.backup_sender()),
            Arc::clone(&frame),
            true,
        );

        let feed = frame.new_feed();
        frame
            .attach(
                owner,
                ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Trash".into(),
                        last_name: "Proof".into(),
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
        frame
            .post_login(
                owner,
                Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();

        // The take and the trashed delete ride with the setting on; the
        // flush bounds them before the setting moves. Admission reassigns
        // every part's local id from the frame's counter, so the ids come
        // back off the admitted groups the way the frame tests read them.
        let local = |uuid: Uuid| -> u32 {
            frame
                .stored_groups()
                .iter()
                .flat_map(|group| group.parts.iter())
                .find(|part| part.uuid == uuid)
                .map(|part| part.local_id)
                .unwrap_or_else(|| panic!("the frame admits {uuid}"))
        };
        // Every group is described before the derez, so all four are dirty and
        // a frame that left a removed group in a later batch would save a row
        // the store no longer holds. The description, not the name: the reply
        // names below are the admitted groups' own. Without this the collected
        // batch would be empty and its assertions would pass on nothing.
        frame
            .object_description(
                owner,
                vec![
                    (local(taken), "edited before the take".to_owned()),
                    (
                        local(trashed),
                        "edited before the trashed delete".to_owned(),
                    ),
                    (local(plain), "edited before the plain delete".to_owned()),
                    (local(kept), "edited and kept".to_owned()),
                ],
            )
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        frame
            .derez_take(owner, false, Uuid::nil(), vec![local(taken)])
            .unwrap();
        frame
            .derez_delete(owner, Uuid::nil(), vec![local(trashed)])
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        frame
            .set_use_trash_on_delete(false)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
            .derez_delete(owner, Uuid::nil(), vec![local(plain)])
            .unwrap();
        frame.frames().unwrap().wait().await.unwrap();
        // The admitted copies answered, and nothing else did: the plain
        // delete queued no job, so it copied nothing and answered nobody.
        let mut replies: Vec<ferroan_protocol::msgs::UpdateCreateInventoryItem> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while replies.len() < 2 {
            for packet in feed.take_avatar_packets(64) {
                if let AvatarPacket::CreateUpdate(reply) = packet {
                    // The wire name: the text `StringToBytes256` wrote, NUL
                    // terminated.
                    names.push(
                        String::from_utf8_lossy(&reply.inventory_data[0].name)
                            .trim_end_matches('\0')
                            .to_owned(),
                    );
                    replies.push(*reply);
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the deleter held {} of the two replies: {names:?}",
                replies.len()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        names.sort_unstable();
        assert_eq!(
            names,
            vec!["box 41".to_owned(), "box 42".to_owned()],
            "the take and the trashed delete answered; the plain delete did not"
        );
        // The delivered wire block against the item the worker actually sent to
        // the inventory service. `copy_bundle` mirrors the added `InvItem` into
        // a `CreateUpdateItem` field by field, and nothing else in this item
        // observes that mirror: the frame's replays build their own item, the
        // circuit test builds its own message, and every other worker test posts
        // into a frame with no viewer, so the reply is dropped unread. A swapped
        // pair here — the next-owner mask where the current one belongs, a sale
        // field, the creator, the folder an add fallback moved it to — is
        // wire-visible and passes all of them. The two sides are different code
        // (`inventory.rs`'s request builder and this mirror), and the request
        // builder's own field names are pinned against the bundle by
        // `a_worker_stores_the_terminated_xml_and_every_item_field`, so the
        // chain runs bundle → recorded body → reply block with no Ferroan round
        // trip. Matched by name, the one field both carry in the clear.
        let adds = services.bodies("ADDITEM");
        assert_eq!(adds.len(), 2, "the plain delete queued no copy");
        for reply in &replies {
            assert_eq!(
                reply.agent_data.agent_id, owner,
                "the reply went to the deleter"
            );
            let block = &reply.inventory_data[0];
            assert_eq!(
                block.owner_id, owner,
                "the item owner is the deleter's own object"
            );
            let wire_name = String::from_utf8_lossy(&block.name)
                .trim_end_matches('\0')
                .to_owned();
            let matching: Vec<&String> = adds
                .iter()
                .filter(|body| {
                    item_fields(body).get("Name").map(String::as_str) == Some(wire_name.as_str())
                })
                .collect();
            assert_eq!(
                matching.len(),
                1,
                "exactly one recorded add is named {wire_name}"
            );
            let sent = item_fields(matching[0]);
            assert_eq!(
                block.folder_id,
                uuid_field(&sent, "Folder"),
                "the folder the add left it in"
            );
            assert_eq!(block.item_id, uuid_field(&sent, "ID"), "the item id");
            assert_eq!(block.asset_id, uuid_field(&sent, "AssetID"), "the asset id");
            assert_eq!(block.group_id, uuid_field(&sent, "GroupID"), "the group id");
            assert_eq!(
                block.creator_id,
                Uuid::parse_str(&text_field_of(&sent, "CreatorId")).unwrap_or_default(),
                "the creator, parsed the way `Item.CreatorIdAsUuid` parses it"
            );
            assert_eq!(
                block.group_owned,
                text_field_of(&sent, "GroupOwned") == "True",
                "group owned"
            );
            assert_eq!(
                block.base_mask,
                number_field(&sent, "BasePermissions") as u32,
                "the base mask"
            );
            assert_eq!(
                block.owner_mask,
                number_field(&sent, "CurrentPermissions") as u32,
                "the current permissions are the wire's owner mask"
            );
            assert_eq!(
                block.group_mask,
                number_field(&sent, "GroupPermissions") as u32,
                "the group mask"
            );
            assert_eq!(
                block.everyone_mask,
                number_field(&sent, "EveryOnePermissions") as u32,
                "the everyone mask"
            );
            assert_eq!(
                block.next_owner_mask,
                number_field(&sent, "NextPermissions") as u32,
                "the next-owner mask"
            );
            assert_eq!(
                block.type_,
                number_field(&sent, "AssetType") as i8,
                "the asset type"
            );
            assert_eq!(
                block.inv_type,
                number_field(&sent, "InvType") as i8,
                "the inv type"
            );
            // `LLClientView.cs` 2905: `Flags = Item.Flags & 0x2000ff`. The
            // recorded body carries the item's own flags, so the mask is
            // applied here rather than read off the packet builder, which is
            // what makes this a check of the mirror and not of itself.
            assert_eq!(
                block.flags,
                number_field(&sent, "Flags") as u32 & 0x0020_00ff,
                "the flags, masked as the packet masks them"
            );
            assert_eq!(
                block.sale_type,
                number_field(&sent, "SaleType") as u8,
                "the sale type"
            );
            assert_eq!(
                block.sale_price,
                number_field(&sent, "SalePrice") as i32,
                "the sale price"
            );
            assert_eq!(
                block.creation_date,
                number_field(&sent, "CreationDate") as i32,
                "the creation date the worker stamped"
            );
            assert_eq!(
                String::from_utf8_lossy(&block.name).trim_end_matches('\0'),
                text_field_of(&sent, "Name"),
                "the name on the wire"
            );
            assert_eq!(
                String::from_utf8_lossy(&block.description).trim_end_matches('\0'),
                text_field_of(&sent, "Description"),
                "the description on the wire"
            );
        }

        // The rows go through the worker's queue and the writer's SQL; the
        // reopened store is the check. A snapshot the writer holds retries
        // until the deadline.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        // Every path that reaches the deadline assert assigns `note` first.
        let mut note: String;
        loop {
            match open_objects(&connection, region, ObjectStoreKind::Sqlite).await {
                Ok(stored) => {
                    let present = roots_of(&stored);
                    if !present.contains(&taken)
                        && !present.contains(&trashed)
                        && !present.contains(&plain)
                        && present.contains(&kept)
                    {
                        assert_eq!(present, vec![kept], "only the untouched group remains");
                        break;
                    }
                    note = format!("the reopened store held {present:?}");
                }
                Err(error) => note = format!("the reopened store did not open: {error}"),
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "{note} after the deletes were queued"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // The shutdown backup the region sends (`main.rs`
        // `finish_object_backup`), collected by the frame from its own dirty
        // set rather than a batch this test built. All four groups were
        // described above, so the three the derez removed are dirty and hidden
        // and stay out, and the survivor is the only save: a frame that left a
        // removed group in the batch would put its row back.
        let answer = frame
            .force_backup()
            .expect("the frame takes the backup request")
            .wait()
            .await
            .expect("the frame answers the backup");
        assert!(
            answer.land.is_empty(),
            "object edits queue no parcel store write"
        );
        let batch = answer.batch;
        assert_eq!(
            batch.save.len(),
            1,
            "the edited survivor is the only dirty group the frame still holds"
        );
        assert_eq!(
            batch.save[0].parts.first().map(|part| part.uuid),
            Some(kept),
            "what the frame collected is the untouched group"
        );
        let (tx, ack) = tokio::sync::oneshot::channel();
        frame
            .backup_sender()
            .send(QueuedBackup {
                batch,
                land: None,
                removals: Vec::new(),
                done: Some(tx),
                finish: false,
            })
            .await
            .unwrap();
        ack.await.unwrap().unwrap();
        let stored = open_objects(&connection, region, ObjectStoreKind::Sqlite)
            .await
            .unwrap();
        assert_eq!(
            roots_of(&stored),
            vec![kept],
            "the deleted groups do not come back"
        );
    }

    /// The delayed copy, end to end: the pin's wear copy is synchronous, so
    /// 891's `DeleteItems` always runs after the 1205 add, and this is that
    /// order with the copy held at the asset store.
    ///
    /// One frame over the fixture's parcels with one admitted copyable group,
    /// the attachments module installed through the door the region uses at
    /// startup, both workers wired over the mock services and the store armed
    /// by the test before the wear rides. The wear names its item and the copy
    /// takes it to the store and stops there; the drop the review of Q512
    /// describes lands while it is still gated, so 891 waits for the reply and
    /// the inventory service sees `ADDITEM` before `DELETEITEMS`, both naming
    /// the one item the wear named. The wearer's own feed carries the two
    /// packets in the same order, 623–640's reply and then 892's removal.
    ///
    /// Without the hold the two ride their own workers and nothing orders them:
    /// the delete reaches the service while the copy is still gated and the add
    /// lands behind it, which leaves the wearer holding the inventory copy and
    /// the object on the ground — the duplicate the review found. No other case
    /// in the workspace sees that order. Every one below reads a single worker's
    /// own calls, and the frame-level halves of the hand-off are in
    /// `crates/ferroan-scene/src/frame/tests/attach_copy_handoff.rs`.
    #[tokio::test]
    async fn the_delayed_attachment_copy_leaves_the_add_before_the_delete() {
        use ferroan_scene::{AvatarLook, DeleteRights, Presence, ViewerLink};
        use std::sync::atomic::AtomicBool;

        let owner = Uuid::from_u128(0x512);
        let worn = Uuid::from_u128(0x51);
        // The same door `with_objects` opens, with the parcel map the frame's
        // own attach cases seat over: 854–855's `CanRezObject` reads the parcel
        // at the wearer's pose and a frame with none refuses the drop at 441,
        // before 891 is ever reached.
        let frame = Arc::new(
            TerrainFrame::with_object_settings(
                None,
                Some(ferroan_scene::parcels::test_parcel_cover(owner, 0)),
                Arc::new(vec![admitted_group(0x51, 20, owner)]),
                None,
                ferroan_scene::PhysicsScaleLimits::default(),
                true,
                true,
                "q512-delayed-copy".to_owned(),
                ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n")
                    .expect("the ini the frame's own default carries"),
            )
            .expect("the frame opens over the fixture's parcels"),
        );
        // The module the region installs at startup (`startup.rs` 468–480),
        // before the first client: 828–829's `if (!Enabled) return;` refuses
        // both the wear and the drop of a group the module never took.
        frame
            .set_attachments_config(
                ferroan_scene::attachments::AttachmentsModuleConfig::default(),
                true,
            )
            .expect("the frame takes the config request")
            .wait()
            .await
            .expect("the module installs past the gate");

        let (base, services) = mock_services(
            MockMode::Normal,
            Uuid::from_u128(0x10),
            Uuid::from_u128(0x20),
        )
        .await;
        let (inventory, assets) = mock_clients(&base);
        // Armed before the wear rides, so the copy's first store call waits here
        // for this sender and everything the frame posts next lands behind it.
        let release = services.hold_asset_store().await;
        let _copy = spawn(
            frame.take_inbox().expect("the frame has a take inbox"),
            inventory.clone(),
            assets,
            // A take-copy leaves the prims and queues no store rows, so the
            // region's writer is not part of this shape.
            None,
            Arc::clone(&frame),
            true,
        );
        let _delete = crate::item_delete::spawn(
            frame
                .item_delete_inbox()
                .expect("the frame has an item delete inbox"),
            inventory,
        );

        let feed = frame.new_feed();
        frame
            .attach(
                owner,
                ViewerLink {
                    feed: Arc::clone(&feed),
                    seeds_sent: Arc::new(AtomicBool::new(false)),
                    circuit_open: Arc::new(AtomicBool::new(true)),
                    look: Arc::new(AvatarLook {
                        outfit: Default::default(),
                        first_name: "Wear".into(),
                        last_name: "Proof".into(),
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
            .expect("the frame takes the attach")
            .wait()
            .await
            .expect("the viewer seats");
        frame
            .post_login(
                owner,
                Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .expect("the frame takes the pose")
            .wait()
            .await
            .expect("the wearer lands");

        // Admission reassigns every part's local id from the frame's counter,
        // so the id comes back off the admitted group as the store proof reads
        // it and not off the fixture.
        let local = frame
            .stored_groups()
            .iter()
            .flat_map(|group| group.parts.iter())
            .find(|part| part.uuid == worn)
            .map(|part| part.local_id)
            .unwrap_or_else(|| panic!("the frame admits {worn}"));

        frame
            .object_attach(owner, local, 1)
            .expect("the frame takes the wear");
        frame
            .frames()
            .expect("the frame counts")
            .wait()
            .await
            .expect("the wear ran");
        // The drop the review names: the same script raises it while the copy is
        // still at the store.
        frame
            .object_drop(owner, local)
            .expect("the frame takes the drop");
        frame
            .frames()
            .expect("the frame counts")
            .wait()
            .await
            .expect("the drop ran");

        // The copy is free now, so its add and the delete held behind it both
        // reach the service.
        release
            .send(())
            .expect("the store handler still waits on the gate");

        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        // Every path that reaches the deadline assert assigns `order` first, as
        // the store proof's loop does.
        let mut order: Vec<(String, Vec<Uuid>)>;
        loop {
            order = services.inventory_order();
            let seen = order
                .iter()
                .filter(|(method, _)| method == "ADDITEM" || method == "DELETEITEMS")
                .count();
            if seen == 2 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the service saw {order:?} after the gate opened"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let named = order
            .iter()
            .find(|(method, _)| method == "ADDITEM")
            .and_then(|(_, ids)| ids.first())
            .copied()
            .expect("the add names its item");
        let calls: Vec<(&str, Vec<Uuid>)> = order
            .iter()
            .filter(|(method, _)| method == "ADDITEM" || method == "DELETEITEMS")
            .map(|(method, ids)| (method.as_str(), ids.clone()))
            .collect();
        assert_eq!(
            calls,
            vec![("ADDITEM", vec![named]), ("DELETEITEMS", vec![named]),],
            "1205's add precedes 891's delete and both name the item the wear named; \
             the folder lookups either side are not the pair this reads"
        );

        // The wearer's own feed carries the same order: 623–640's reply goes out
        // inside the wear's copy, and 892's removal behind the delete the reply
        // released. Neither names anything but the copied item, so the wear's
        // and the drop's own object updates are not in this reading.
        let packets: Vec<&str> = feed
            .take_avatar_packets(usize::MAX)
            .iter()
            .filter_map(|packet| match packet {
                ferroan_scene::AvatarPacket::CreateUpdate(update) => {
                    (update.inventory_data[0].item_id == named).then_some("copy")
                }
                ferroan_scene::AvatarPacket::RemoveInventoryItem(message) => {
                    (message.inventory_data[0].item_id == named).then_some("remove")
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            packets,
            vec!["copy", "remove"],
            "the reply and the removal, in the order the service saw them"
        );
    }
}
