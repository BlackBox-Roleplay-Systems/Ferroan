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
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   Source/OpenSim.Services.Connectors/Inventory/XInventoryServicesConnector.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/Serialization/SceneObjectSerializer.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The region's worn-attachment inventory save worker (Q571h, P2.13f1).
//!
//! One task drains the queue the frame's exits fill
//! (`crates/ferroan-scene/src/frame/scene_attachment_save.rs`), the shape
//! [`crate::item_delete`] (Q571d), [`crate::take_drive`] (Q212) and
//! [`crate::buy_drive`] (Q711) carry. Each job is one worn attachment leaving
//! an avatar: the logout derez (546) and the inventory detach (916) post one
//! each, and the moved-away delete (576) posts none because it deletes and
//! clears without writing. The worker runs
//! `AttachmentsModule.UpdateKnownItem`
//! (`Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs`
//! 1028–1108 at Pin10 `7dbaf74dd6`) over the frame's snapshot: read the item
//! back under the wearer, fold the permissions the pin folds, serialize the
//! group, store a **new** asset for it, repoint the item at that asset and
//! write the item back through `InventoryAccessModule.UpdateInventoryItemAsset`
//! (`Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs`
//! 422–440). The reply `SendInventoryItemCreateUpdate(item, 0)` (1106) owes
//! rides the frame's create-update door.
//!
//! The pin runs all of it synchronously on the module's own thread inside
//! `DeRezAttachments`; Ferroan's frame thread does not block on HTTP (D6), so
//! the frame thread takes the snapshot, applies the un-attach writes at 1262
//! and 1269 to it and hands the job over. The queue's depth is
//! [`ferroan_scene::attachment_save::ATTACHMENT_SAVE_JOBS`] and reports as
//! `region.attachment-save-jobs`; this worker is the one consumer.
//!
//! A region stop waits for the queued saves with a limit and then ends the
//! task ([`SaveWorker::stop`]); the pin's own equivalent has no bound and no
//! shutdown save at all, since `Scene.Close()` never derezes attachments. A
//! failed grid registration takes that same bounded wait rather than an abort —
//! the neighbouring workers around it are aborted, and this one is not — and
//! loses nothing: logins are not enabled yet, so no avatar was ever worn and the
//! queue is necessarily empty.

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicU32;

use ferroan_scene::{
    ASSET_TYPE_OBJECT, CreateUpdateItem, INV_TYPE_OBJECT, TerrainFrame,
    attachment_save::AttachmentSave, attachment_save::ITEM_FLAGS_TO_CLEAR,
    attachment_save::update_known_item_perms, to_original_xml_in_region,
};
use ferroan_services::Asset;
use uuid::Uuid;

use crate::inventory::{InvItem, InventoryClient};
use crate::region_stop::STOP_BOUND;
use crate::remote_asset::AssetClient;

/// The save worker's task, and the signal its region stop drains it with.
///
/// The queue's only sender lives in the frame's `Scene`
/// (`crates/ferroan-scene/src/frame/scene_state.rs`), which dies with the frame
/// thread; a stop that waits for the task to finish on its own would wait for
/// that drop, and the frame is still held for the shutdown backup at that
/// point. The signal is therefore its own, and [`SaveWorker::stop`] bounds the
/// wait rather than the drain.
pub struct SaveWorker {
    task: tokio::task::JoinHandle<()>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl SaveWorker {
    /// Spawn the one save worker. The inbox comes from
    /// [`TerrainFrame::attachment_save_inbox`]; `region_handle` is the region's
    /// own handle, which the serializer stamps into every part's `RegionHandle`
    /// the way the buy copy's asset does (`buy_drive.rs` 160–166).
    pub fn spawn(
        inbox: tokio::sync::mpsc::Receiver<AttachmentSave>,
        inventory: InventoryClient,
        assets: AssetClient,
        frame: Arc<TerrainFrame>,
        region_handle: u64,
    ) -> Self {
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            run(inbox, inventory, assets, frame, region_handle, stopped).await;
        });
        Self {
            task,
            stop: Some(stop),
        }
    }

    /// The region stop's bounded wait: signal the drain, give it
    /// [`STOP_BOUND`], and end the task when it runs past.
    ///
    /// A wait that crosses the bound is reported through
    /// `region.attachment-save-drain` under the step `attachment-save-drain`
    /// and the task is aborted, which is what every other worker
    /// `stage_shutdown` meets does without waiting first
    /// (`crates/ferroan-region/src/startup.rs`). A save the drain did not reach
    /// is lost the way the pin loses every one at process shutdown — the item
    /// keeps the asset it had before the detach — and the readout is the worker's
    /// own last log line, not a retry: the pin's `UpdateKnownItem` has no retry
    /// and no queue to retry from.
    ///
    /// The five seconds are `region.stop-bound`'s own figure and carry their own
    /// id, because that row enumerates the six waits of a runtime region stop and
    /// one file per entry (D-Q790) puts a seventh in its own file
    /// (`docs/limits/region.attachment-save-drain.md`). This wait is in the
    /// process shutdown and in the registration-failure cascade, so the subject
    /// differs as well.
    pub async fn stop(&mut self) {
        let Some(stop) = self.stop.take() else {
            // A second stop has nothing left to signal, and the task has either
            // finished or already been aborted by the first.
            return;
        };
        let _ = stop.send(());
        if self.task.is_finished() {
            return;
        }
        if tokio::time::timeout(STOP_BOUND, &mut self.task)
            .await
            .is_err()
        {
            let millis = u64::try_from(STOP_BOUND.as_millis()).unwrap_or(u64::MAX);
            ferroan_diag::drop_bound(
                ferroan_diag::REGION_ATTACHMENT_SAVE_DRAIN,
                ferroan_diag::Kind::Hard,
                millis,
                millis,
                "attachment-save-drain",
            );
            self.task.abort();
            let _ = (&mut self.task).await;
        }
    }
}

async fn run(
    mut inbox: tokio::sync::mpsc::Receiver<AttachmentSave>,
    inventory: InventoryClient,
    assets: AssetClient,
    frame: Arc<TerrainFrame>,
    region_handle: u64,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            job = inbox.recv() => match job {
                Some(job) => save(&inventory, &assets, &frame, region_handle, &job).await,
                // Every sender went, which is the frame's: its scene holds the
                // only one, so the frame thread is gone and the queue is closed.
                None => return,
            },
            _ = &mut stopped => {
                // The region is stopping. Finish the jobs the frame already
                // handed over and stop taking. The drain is bounded by the
                // queue's own depth — one job per worn attachment, at most
                // `ferroan_scene::attachments::MAX_AGENT_ATTACHMENTS` per
                // presence — and `SaveWorker::stop` bounds the wait itself, so
                // a service that stops answering costs the stop its bound and
                // no more.
                while let Ok(job) = inbox.try_recv() {
                    save(&inventory, &assets, &frame, region_handle, &job).await;
                }
                return;
            }
        }
    }
}

/// `AttachmentsModule.UpdateKnownItem` (1028–1108) over the frame's snapshot.
///
/// Four of the pin's guards have no counterpart here and each is recorded in
/// docs/found/Q571h.md: `grp.HasGroupChanged` (1030 and 1040) is a bool the pin
/// carries and Ferroan does not, so the job is posted unconditionally and an
/// asset is stored for a detach the pin would have skipped; 1042's
/// `m_invAccessModule is null` is the frame's no-channel arm; 1045's
/// `FromItemID.IsZero()` is tested on the frame thread, which reads
/// `grp.FromItemID` before `remove_group` retires it; and 1051's `sp.IsNPC`
/// cannot be reached, because `UpdateDetachedObject`'s 1250–1251 excludes an
/// NPC from the `saveChanged` path and the frame posts no job for one.
async fn save(
    inventory: &InventoryClient,
    assets: &AssetClient,
    frame: &Arc<TerrainFrame>,
    region_handle: u64,
    job: &AttachmentSave,
) {
    // 1058 `InventoryItemBase item =
    // m_scene.InventoryService.GetItem(sp.UUID, grp.FromItemID);` under 1059's
    // `if (item is not null)`. `GetItem` (`XInventoryServicesConnector.cs`
    // 536–560) answers null for a refusal and for an exception it catches, and
    // the client maps a transport failure to the same `None`
    // (`crates/ferroan-region/src/inventory.rs` 207–225), so both legs are the
    // pin's null: the branch writes nothing and the worker keeps draining.
    let stored = match inventory.get_item(job.agent, job.item).await {
        Ok(Some(item)) => item,
        Ok(None) => {
            tracing::warn!(
                "ferroan-region: the inventory service had no item {} for {}; the attachment save wrote nothing",
                job.item,
                job.agent
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the inventory read of item {} for {} failed: {error}; the attachment save wrote nothing",
                job.item,
                job.agent
            );
            return;
        }
    };
    // 1061–1065: the item belongs to another agent, so this attachment's save
    // is not this agent's to write. The pin logs it at debug and returns; the
    // module's own owner guard (InventoryAccessModule.cs 424) can no longer
    // fire from here, because this is the same comparison it makes.
    if stored.owner != job.agent {
        tracing::debug!(
            "ferroan-region: attachment item {} is owned by {} and not by the wearer {}; nothing was written",
            job.item,
            stored.owner,
            job.agent
        );
        return;
    }
    // 1078–1084 read `grp.RootPart` three times and 1093–1094 read it twice, so
    // a group with no root part cannot run the branch; the fold answers `None`
    // for exactly that group. The pin would throw a `NullReferenceException`
    // there into its module's caller, so the job is logged and nothing is
    // written, as `buy_drive.rs`'s copy branch logs a group with no root part.
    let (Some(root), Some(perms)) = (job.group.parts.first(), update_known_item_perms(&job.group))
    else {
        tracing::error!(
            "ferroan-region: an attachment save job carried a group without a root part; item {} of {} was not saved",
            job.item,
            job.agent
        );
        return;
    };
    // 1067 `string sceneObjectXml =
    // SceneObjectSerializer.ToOriginalXmlFormat(grp, scriptedState);` and
    // `Utils.StringToBytes`'s NUL terminator, the shape the buy copy's asset
    // carries. `scriptedState` is the gap this item names: Ferroan's
    // serializer takes no script state and writes no `<SavedScriptState>`
    // element, so the asset carries the geometry, the permissions and the names
    // and no script state, and a re-rez starts every script fresh.
    let xml = to_original_xml_in_region(&job.group, region_handle);
    let mut data = xml.as_bytes().to_vec();
    data.push(0);
    // 1096–1097 `AssetBase asset = m_scene.CreateAsset(name, desc,
    // (sbyte)AssetType.Object, Utils.StringToBytes(sceneObjectXml), sp.UUID);`
    // (`Scene.Inventory.cs` 1650–1657): the creator is the **wearer**, not the
    // part's creator, which is the one field where this path differs from the
    // buy copy's, and `UUID.Random()` is a fresh asset id every time.
    let asset = Asset {
        id: Uuid::new_v4(),
        name: root.name.clone(),
        description: root.description.clone(),
        type_code: ASSET_TYPE_OBJECT as i8,
        local: false,
        temporary: false,
        creator_id: job.agent.to_string(),
        flags: 0,
        data,
        upload_attempts: 0,
    };
    // `UpdateInventoryItemAsset`'s `m_Scene.AssetService.Store(asset)`
    // (InventoryAccessModule.cs 431): the pin discards the answer, as it does
    // on the take and buy paths, so a refusal or a transport failure leaves the
    // item pointing at an asset the service never took. The readout is
    // Ferroan's, following `buy_drive.rs` 183–194.
    //
    // An id the service replaced is discarded here too, and that is the pin's
    // and not an oversight (Q911 finding 1): `AttachmentsModule.UpdateKnownItem`
    // writes `item.AssetID = asset.FullID` at 1101, **before** 1105 calls the
    // module whose 430 stores and 431 persists that item, so nothing on this
    // path reads `FullID` after the store. The landmark's 218 does read it, and
    // is the caller this return now serves.
    match assets.store(&asset).await {
        Ok(Some(_)) => {}
        Ok(None) | Err(_) => {
            tracing::error!(
                "ferroan-region: attachment asset {} was not stored; item {} of {} still points at it",
                asset.id,
                job.item,
                job.agent
            );
        }
    }
    // 1070–1072's six flag bits, 1080–1084's five permission words, 1099–1100
    // the names and 1101–1103 the asset the store took. `CreationDate` is not
    // written: the branch names no such field, so the item keeps the one the
    // service read back at 1058, and `Owner`, `Folder`, `CreatorId`,
    // `CreatorData`, `GroupID`, `GroupOwned`, the sale pair and `ExperienceID`
    // stay as read back for the same reason.
    let mut item: InvItem = stored;
    item.flags &= !ITEM_FLAGS_TO_CLEAR;
    item.base_permissions = perms.base;
    item.current_permissions = perms.current;
    item.next_permissions = perms.next;
    item.everyone_permissions = perms.everyone;
    item.group_permissions = perms.group;
    item.name = root.name.clone();
    item.description = root.description.clone();
    item.asset_id = asset.id;
    item.asset_type = ASSET_TYPE_OBJECT;
    item.inv_type = INV_TYPE_OBJECT;
    // 1105 `m_invAccessModule.UpdateInventoryItemAsset(sp.UUID, item, asset)`
    // and its two service calls (InventoryAccessModule.cs 431 and 433), whose
    // answers the pin discards. A refusal and a transport failure each leave a
    // readout and the reply below still goes, because the module's guard — a
    // non-null item, a non-null asset and a matching owner — is satisfied by
    // this point whatever the service said.
    match inventory.update_item(&item).await {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "ferroan-region: the inventory service refused the update of attachment item {} for {}",
            item.id,
            job.agent
        ),
        Err(error) => tracing::warn!(
            "ferroan-region: the inventory update of attachment item {} for {} failed: {error}",
            item.id,
            job.agent
        ),
    }
    // 1106 `sp.ControllingClient?.SendInventoryItemCreateUpdate(item, 0);`. The
    // packet is the copy reply's own (`crates/ferroan-scene/src/create_update.rs`),
    // an upsert as far as a viewer is concerned. At logout the frame has already
    // taken the wearer out of its viewer registry when the job reaches this
    // worker, so the packet finds no recipient and is dropped; the pin sends it
    // to a client its own 4085–4091 kill loop is about to close. The item and
    // the asset are written either way, which is what the detach owes.
    let reply = CreateUpdateItem {
        item_id: item.id,
        asset_id: item.asset_id,
        folder: item.folder,
        creator_id: crate::xmlrpc::try_parse_uuid(&item.creator_id).unwrap_or_default(),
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
    };
    if let Err(error) = frame.inventory_create_update(job.agent, reply) {
        tracing::error!(
            "ferroan-region: the create-update reply for saved attachment item {} was not posted: {error}",
            item.id
        );
    }
}

#[cfg(test)]
mod tests {
    // The worker's half of the save over the real HTTP path: the
    // `XInventoryServicesConnector` forms and the `RemoteAssetService.Store`
    // document, the shape `take_drive.rs` and `buy_drive.rs` mock. What these
    // pin is the wire the worker writes and the readouts it leaves; the
    // permission fold's own arithmetic and the snapshot the frame hands over
    // belong to the frame tests.

    use super::*;
    use ferroan_scene::terse::ViewerFeed;
    use ferroan_scene::{AvatarLook, AvatarPacket, DeleteRights, ViewerLink};
    use ferroan_types::{PERM_ALL_AND_EXPORT, PERM_COPY, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// A fixture uuid of this item's own block, so an id that leaked from one
    /// job into another could not be the same id twice.
    fn fixture(n: u128) -> Uuid {
        Uuid::from_u128(0x5710_0000_0000_0000_0000_0000_0000_0000 | n)
    }

    /// `sp.UUID` (1058): the call's principal, the asset's creator (1097) and
    /// the owner the branch checks (1061–1065).
    fn wearer() -> Uuid {
        fixture(1)
    }

    /// The agent another item belongs to, which 1061–1065 refuses.
    fn stranger() -> Uuid {
        fixture(2)
    }

    /// `grp.FromItemID` (1045), read before the group left the scene.
    fn worn_item() -> Uuid {
        fixture(3)
    }

    /// The asset the item points at before the save, which 1101–1103 repoints.
    fn old_asset() -> Uuid {
        fixture(4)
    }

    fn object_folder() -> Uuid {
        fixture(5)
    }

    fn group_id() -> Uuid {
        fixture(6)
    }

    /// The part's own creator, which stays on the item where the asset's does
    /// not: 1097 passes `sp.UUID` to `CreateAsset`, and the branch names no
    /// `CreatorId` write.
    fn item_creator() -> Uuid {
        fixture(8)
    }

    fn experience_id() -> Uuid {
        fixture(9)
    }

    /// The region's own handle, which the serializer stamps into every part's
    /// `RegionHandle` (SceneObjectSerializer.cs 1672) as the buy copy's asset
    /// does.
    const REGION_HANDLE: u64 = 0x0102_0304_0506_0708;

    /// `CreatorData`, the `home_url;name` form the read brings back and the
    /// branch leaves alone.
    const CREATOR_DATA: &str = "home.example.test;Worn";

    /// The stored row's flags: the six bits 1070–1072 clears and two the branch
    /// names no field for. The values are the pin's own compiled enum, read out
    /// of `fixtures/give/cases.json`'s `enums.inventoryItemFlags` block —
    /// `ObjectSlamPerm` 256, the five overwrite options 65536 through 1048576,
    /// `ObjectSlamSale` 4096 and `ObjectHasMultipleItems` 2097152.
    const STORED_FLAGS: u32 =
        256 | 4_096 | 65_536 | 131_072 | 262_144 | 524_288 | 1_048_576 | 2_097_152;

    /// What the row carries after 1070–1072's clear: the slam-sale and
    /// multiple-items bits, which the six do not name.
    const CLEARED_FLAGS: u32 = 4_096 | 2_097_152;

    /// 1080's `permsBase`: the six-bit mask of 1074–1076 (Copy, Transfer,
    /// Modify, Move, Export and the folded bits) narrowed by the group's
    /// current-and-folded next permissions (1078) with Move forced on (1079).
    /// For the snapshot below — a part with no task items and
    /// `PERM_ALL_AND_EXPORT` owner and base masks — that narrowing leaves
    /// `PERM_ALL | PERM_FOLDED_MASK`, 0x8e00f.
    const PERMS_BASE: u32 = 0x0008_e00f;

    /// The root's three masks, four distinct words apart from the base and from
    /// each other, so a fold that paired a word with the wrong mask reddens
    /// instead of cancelling out.
    const NEXT_OWNER_MASK: u32 = PERM_MOVE | PERM_TRANSFER;
    const EVERYONE_MASK: u32 = PERM_COPY | PERM_MOVE;
    const GROUP_MASK: u32 = PERM_TRANSFER | PERM_MODIFY;

    /// The capture the worker's readout tests install. Each module in this
    /// crate carries its own copy and none is exported (`item_delete.rs` 68).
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
            CapturedLines(Arc::clone(&self.0))
        }
    }

    /// What the mock inventory service answers `GETITEM` with.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ItemAnswer {
        /// A row owned by the wearer, the shape a worn attachment has.
        Worn,
        /// A row owned by another agent, which 1061–1065 refuses.
        OtherOwned,
        /// `RESULT False`, which the connector answers null for
        /// (`XInventoryServicesConnector.cs` 536–560).
        Refused,
        /// A true result with no `item` element, the other null.
        Missing,
        /// No answer at all. The handler records the request and then never
        /// returns, which holds the worker inside `save()` past any bound —
        /// the shape a service that stops answering has in production, where
        /// `post_raw`'s own per-request timeout outlasts the drain's.
        Hangs,
    }

    /// What the mock answers `UPDATEITEM` with. `Down` is a 500, which
    /// `post_raw` maps to `InventoryError::Transport` — the transport leg, not
    /// a refusal.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Answer {
        Admitted,
        Refused,
        Down,
    }

    /// The mock's shared state: what each service answers and every body it
    /// recorded. The handlers hold an `Arc` of it, so it needs no `Clone`.
    struct MockServices {
        item: ItemAnswer,
        update: Answer,
        /// The asset service refuses the store, which `AssetClient::store`
        /// reports as `Ok(None)` (`remote_asset.rs` 134–148).
        store_refused: AtomicBool,
        recorded: Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl MockServices {
        fn record(&self, path: &str, body: Vec<u8>) {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push((path.to_owned(), body));
        }

        /// Every route the worker reached, in order.
        fn paths(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .map(|(path, _)| path.clone())
                .collect()
        }

        /// Every `xinventory` form, in the order the worker made them.
        fn forms(&self) -> Vec<String> {
            self.recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/xinventory")
                .map(|(_, body)| String::from_utf8_lossy(body).into_owned())
                .collect()
        }

        /// Every asset document the store posted, decoded.
        fn stored_assets(&self) -> Vec<Asset> {
            let bodies: Vec<Vec<u8>> = self
                .recorded
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .iter()
                .filter(|(path, _)| path == "/assets/")
                .map(|(_, body)| body.clone())
                .collect();
            bodies
                .iter()
                .map(|body| ferroan_services::decode_asset(body).unwrap().asset)
                .collect()
        }

        /// The one asset document the store posted.
        fn stored_asset(&self) -> Asset {
            let mut assets = self.stored_assets();
            assert_eq!(assets.len(), 1, "one store per save");
            assets.pop().expect("one asset")
        }
    }

    /// The two services the worker writes through, on one listener: the
    /// inventory forms and the asset document.
    async fn mock_services(
        item: ItemAnswer,
        update: Answer,
        store_refused: bool,
    ) -> (String, Arc<MockServices>) {
        let services = Arc::new(MockServices {
            item,
            update,
            store_refused: AtomicBool::new(store_refused),
            recorded: Mutex::new(Vec::new()),
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let assets = {
            let services = Arc::clone(&services);
            axum::routing::post(move |request: axum::extract::Request| {
                let services = Arc::clone(&services);
                async move {
                    let bytes = axum::body::to_bytes(request.into_body(), 1024 * 1024)
                        .await
                        .unwrap();
                    services.record("/assets/", bytes.to_vec());
                    if services.store_refused.load(Ordering::SeqCst) {
                        return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new());
                    }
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
                    let reply = if body.contains("METHOD=GETITEM") {
                        match services.item {
                            ItemAnswer::Refused => result_reply(false),
                            ItemAnswer::Missing => result_reply(true),
                            ItemAnswer::Worn => {
                                item_row(worn_item(), wearer(), old_asset(), STORED_FLAGS)
                            }
                            ItemAnswer::OtherOwned => {
                                item_row(worn_item(), stranger(), old_asset(), STORED_FLAGS)
                            }
                            // `pending`'s output is the reply's own type, so
                            // the arm needs no value it can never produce.
                            ItemAnswer::Hangs => std::future::pending::<String>().await,
                        }
                    } else if body.contains("METHOD=UPDATEITEM") {
                        match services.update {
                            Answer::Admitted => result_reply(true),
                            Answer::Refused => result_reply(false),
                            Answer::Down => {
                                return (
                                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                                    result_reply(false),
                                );
                            }
                        }
                    } else {
                        result_reply(true)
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

    /// A frame the worker can post its replies to. No viewer is attached, so
    /// the frame resolves no recipient and drops each reply — which is the
    /// logout case, where the frame has already taken the wearer out of its
    /// registry by the time the job reaches this worker.
    fn test_frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().unwrap())
    }

    /// One worn attachment leaving, as the frame's snapshot door posts it: the
    /// group with `UpdateDetachedObject`'s two writes already on it (the root's
    /// parent word at 1262 and every part's group position at 1269).
    fn job() -> AttachmentSave {
        AttachmentSave {
            agent: wearer(),
            item: worn_item(),
            group: worn_group(),
        }
    }

    fn worn_group() -> ferroan_scene::ObjectGroup {
        let mut part = ferroan_scene::blank_part();
        part.uuid = fixture(7);
        part.name = "Worn attachment".to_owned();
        part.description = "what the wearer has on".to_owned();
        part.owner_id = wearer();
        part.shape.pcode = 9;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.next_owner_mask = NEXT_OWNER_MASK;
        part.everyone_mask = EVERYONE_MASK;
        part.group_mask = GROUP_MASK;
        // 1269: every part's group position is the root's attached position.
        part.group_position = [1.0, 2.0, 3.0];
        ferroan_scene::ObjectGroup {
            from_item_id: worn_item(),
            rez_parameter: None,
            parts: vec![part],
        }
    }

    /// One job through the worker over the real HTTP path, with this thread's
    /// log capture installed for the duration: the recorded bodies are read
    /// back from the mock and the readouts from the capture.
    async fn one_job(
        frame: &Arc<TerrainFrame>,
        inventory: InventoryClient,
        assets: AssetClient,
    ) -> String {
        one_job_with(frame, inventory, assets, job()).await
    }

    /// [`one_job`] over a snapshot this case builds itself, so a mask the
    /// fixture's root does not carry can reach the fold and land on the wire.
    async fn one_job_with(
        frame: &Arc<TerrainFrame>,
        inventory: InventoryClient,
        assets: AssetClient,
        save: AttachmentSave,
    ) -> String {
        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(save).await.unwrap();
        // The frame's sender going away is what ends the drain, so the worker
        // is released only by having answered the job.
        drop(tx);
        let (_keep, stopped) = tokio::sync::oneshot::channel();
        run(
            rx,
            inventory,
            assets,
            Arc::clone(frame),
            REGION_HANDLE,
            stopped,
        )
        .await;

        String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .unwrap()
    }

    /// Attach a viewer so the frame's delivery door is observable: the attach
    /// registers the viewer in the scene's registry and `Scene.send` checks
    /// nothing but that registry, so a reply rides with no presence behind it
    /// (`buy_drive.rs`'s helper, which the take worker's tests copy too).
    async fn attach(frame: &TerrainFrame, agent: Uuid) -> Arc<ViewerFeed> {
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(false)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: Arc::new(AvatarLook {
                outfit: Default::default(),
                first_name: "Wearer".to_owned(),
                last_name: "Attachment".to_owned(),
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
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        feed
    }

    /// Every packet the wearer's feed carries, waiting up to the crate's other
    /// delivery bound for at least one create-update. The frame delivers on its
    /// own thread, so the await of the job is not the delivery, and
    /// `take_avatar_packets` removes what it hands over — so every poll's
    /// packets are kept and the predicate reads their union
    /// (`buy_drive.rs`'s Q811 note).
    async fn delivered(feed: &ViewerFeed) -> Vec<AvatarPacket> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let mut arrived: Vec<AvatarPacket> = Vec::new();
        loop {
            arrived.extend(feed.take_avatar_packets(usize::MAX));
            if arrived
                .iter()
                .any(|packet| matches!(packet, AvatarPacket::CreateUpdate(_)))
            {
                return arrived;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "no create-update reached the wearer in 20 s: {} packet(s) arrived",
                arrived.len(),
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// The .NET serializer string document the asset service answers with, the
    /// id it echoes being what makes `AssetClient::store` answer true.
    fn asset_reply(id: Uuid) -> String {
        crate::remote_asset::serializer_document(&id.to_string())
    }

    fn result_reply(success: bool) -> String {
        format!(
            "<?xml version=\"1.0\"?><ServerResponse><RESULT>{}</RESULT></ServerResponse>",
            if success { "True" } else { "False" }
        )
    }

    /// One form field's value, searching every pair: the requests lead with
    /// `METHOD`, so a first-pair-only read returns the empty string for the
    /// rest.
    fn form_field(body: &str, key: &str) -> String {
        body.split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_owned())
            .unwrap_or_default()
    }

    /// A recorded form as fields, decoded the way the service decodes it.
    fn fields_of(body: &str) -> HashMap<String, String> {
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

    /// One `GETITEM` answer's `item` map. Every field `build_item` reads carries
    /// a value no other field could be confused with, so the update body the
    /// test reads back shows which fields the branch wrote and which it left as
    /// read back. The two type fields stand at the pin's own values — a worn
    /// attachment's item is an Object of InvType Object — so those two writes
    /// are not observable here and the assertions name them as such.
    fn item_row(id: Uuid, owner: Uuid, asset: Uuid, flags: u32) -> String {
        format!(
            r#"<?xml version="1.0"?><ServerResponse><RESULT>True</RESULT><item type="List"><AssetID>{asset}</AssetID><AssetType>6</AssetType><BasePermissions>1</BasePermissions><CreationDate>1700000000</CreationDate><CreatorId>{creator}</CreatorId><CreatorData>{creator_data}</CreatorData><CurrentPermissions>2</CurrentPermissions><Description>the worn description</Description><EveryOnePermissions>4</EveryOnePermissions><ExperienceID>{experience}</ExperienceID><Flags>{flags}</Flags><Folder>{folder}</Folder><GroupID>{group}</GroupID><GroupOwned>True</GroupOwned><GroupPermissions>8</GroupPermissions><ID>{id}</ID><InvType>6</InvType><Name>the worn name</Name><NextPermissions>16</NextPermissions><Owner>{owner}</Owner><SalePrice>137</SalePrice><SaleType>2</SaleType></item></ServerResponse>"#,
            creator = item_creator(),
            creator_data = CREATOR_DATA,
            experience = experience_id(),
            folder = object_folder(),
            group = group_id(),
        )
    }

    /// `UpdateKnownItem` 1028–1108 over the real HTTP path: the item is read
    /// back under the wearer (1058), a **new** asset is stored for the
    /// serialized group (1096–1097, through `InventoryAccessModule.cs` 431),
    /// and the item is repointed at it and written back (1099–1103, through
    /// 433), with the six flag bits cleared (1070–1072) and the five permission
    /// words the fold computes (1080–1084). Every field the branch names no
    /// write for keeps the value the read brought back.
    ///
    /// No viewer is attached, so the reply at 1106 finds no recipient and is
    /// dropped — which is the logout case, where the frame has already taken
    /// the wearer out of its registry by the time this job reaches the worker.
    /// The save is complete without one, and that is the point: the item and
    /// the asset are written either way. The test below it attaches the viewer
    /// and pins the packet.
    ///
    /// Expectation source: the C# at Pin10 — `AttachmentsModule.UpdateKnownItem`
    /// 1028–1108 and `Scene.Inventory.CreateAsset` (`Scene.Inventory.cs`
    /// 1650–1657) — plus the pin's own compiled `InventoryItemFlags` enum in
    /// `fixtures/give/cases.json`'s `enums.inventoryItemFlags` block.
    #[tokio::test]
    async fn the_worker_stores_a_new_asset_and_repoints_the_item_at_it() {
        let (base, services) = mock_services(ItemAnswer::Worn, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        one_job(&frame, inventory, assets).await;

        assert_eq!(
            services.paths(),
            ["/xinventory", "/assets/", "/xinventory"],
            "the read, the store and the write, in the pin's order (1058, then 431 and 433)"
        );
        let forms = services.forms();
        let methods: Vec<String> = forms
            .iter()
            .map(|body| form_field(body, "METHOD"))
            .collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM"],
            "the connector's two verbs, and no folder read: the save repoints an item \
             that already exists"
        );
        assert_eq!(
            form_field(&forms[0], "PRINCIPAL"),
            wearer().to_string(),
            "1058's read is under sp.UUID"
        );
        assert_eq!(
            form_field(&forms[0], "ID"),
            worn_item().to_string(),
            "the read names grp.FromItemID"
        );

        let asset = services.stored_asset();
        assert_ne!(
            asset.id,
            old_asset(),
            "UUID.Random() (Scene.Inventory.cs 1650): a fresh asset id every time"
        );
        assert_eq!(
            asset.type_code, ASSET_TYPE_OBJECT as i8,
            "(sbyte)AssetType.Object at 1097"
        );
        assert_eq!(
            asset.creator_id,
            wearer().to_string(),
            "1097 passes sp.UUID — the wearer, not the part's creator, which is the one \
             field where this differs from the buy copy"
        );
        assert_eq!(asset.name, "Worn attachment", "1093's RootPart name");
        assert_eq!(
            asset.description, "what the wearer has on",
            "1094's RootPart description"
        );
        let data = asset.data.clone();
        assert_eq!(
            data.last(),
            Some(&0),
            "Utils.StringToBytes terminates the xml"
        );
        let xml = String::from_utf8(data[..data.len() - 1].to_vec()).unwrap();
        assert!(xml.contains("<SceneObjectGroup"), "{xml}");
        assert!(
            xml.contains(&format!("<RegionHandle>{REGION_HANDLE}</RegionHandle>")),
            "the serializer stamps the region's handle (SceneObjectSerializer.cs 1672): {xml}"
        );
        assert!(
            !xml.contains("SavedScriptState"),
            "the gap this item names: Ferroan's serializer takes no script state, so the \
             asset carries none and a re-rez starts every script fresh: {xml}"
        );

        let update = fields_of(&forms[1]);
        let text = |key: &str| {
            update
                .get(key)
                .cloned()
                .unwrap_or_else(|| panic!("the update body carries no {key}"))
        };
        assert_eq!(
            text("ID"),
            worn_item().to_string(),
            "the item the repoint writes"
        );
        assert_eq!(
            text("AssetID"),
            asset.id.to_string(),
            "1101–1103 repoint the item at the asset the store took"
        );
        assert_eq!(
            text("AssetType"),
            ASSET_TYPE_OBJECT.to_string(),
            "1102, at the pin's own value the row already carried"
        );
        assert_eq!(
            text("InvType"),
            INV_TYPE_OBJECT.to_string(),
            "1103, likewise"
        );
        assert_eq!(text("Name"), "Worn attachment", "1093");
        assert_eq!(text("Description"), "what the wearer has on", "1094");
        assert_eq!(
            text("Flags"),
            CLEARED_FLAGS.to_string(),
            "1070–1072 clears the six bits and names no other, so the slam-sale and \
             multiple-items bits survive"
        );

        // 1080–1084: the base against the root's three masks, the four words
        // distinct from each other and from the base.
        assert_eq!(text("BasePermissions"), PERMS_BASE.to_string(), "1080");
        assert_eq!(
            text("CurrentPermissions"),
            PERMS_BASE.to_string(),
            "1081, then narrowed by UPDATE_MASK again at 1085–1091, which cannot change it"
        );
        assert_eq!(
            text("NextPermissions"),
            (PERMS_BASE & NEXT_OWNER_MASK).to_string(),
            "1082"
        );
        assert_eq!(
            text("EveryOnePermissions"),
            (PERMS_BASE & EVERYONE_MASK).to_string(),
            "1083"
        );
        assert_eq!(
            text("GroupPermissions"),
            (PERMS_BASE & GROUP_MASK).to_string(),
            "1084"
        );

        // What stays as read back, because the branch names no write for it.
        assert_eq!(
            text("Owner"),
            wearer().to_string(),
            "the wearer owns it, which 1061–1065 has just checked"
        );
        assert_eq!(text("Folder"), object_folder().to_string());
        assert_eq!(
            text("CreatorId"),
            item_creator().to_string(),
            "the part's creator stays on the item where the asset's does not"
        );
        assert_eq!(text("CreatorData"), CREATOR_DATA);
        assert_eq!(text("GroupID"), group_id().to_string());
        assert_eq!(text("GroupOwned"), "True");
        assert_eq!(text("SalePrice"), "137");
        assert_eq!(text("SaleType"), "2");
        assert_eq!(text("ExperienceID"), experience_id().to_string());
        assert_eq!(
            text("CreationDate"),
            "1700000000",
            "the branch names no CreationDate write, so the item keeps the date the read \
             brought back"
        );
    }

    /// 1106 `sp.ControllingClient?.SendInventoryItemCreateUpdate(item, 0)`: the
    /// saved item rides back to the wearer as a create-update, which a viewer
    /// reads as an upsert. The packet is the builder the buy copy's reply uses
    /// (`crates/ferroan-scene/src/create_update.rs`), so what this pins is that
    /// the worker posts it and that it carries the saved item's ids and the five
    /// folded masks.
    ///
    /// Expectation source: `LLClientView.SendInventoryItemCreateUpdate`
    /// 2861–2918 at Pin10, including the `& 0x2000ff` wire mask at 2901.
    #[tokio::test]
    async fn the_reply_carries_the_saved_item_to_the_wearer() {
        let (base, services) = mock_services(ItemAnswer::Worn, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        let feed = attach(&frame, wearer()).await;
        one_job(&frame, inventory, assets).await;

        let packets = delivered(&feed).await;
        let updates: Vec<_> = packets
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::CreateUpdate(update) => Some(update),
                _ => None,
            })
            .collect();
        assert_eq!(updates.len(), 1, "the save's one reply");
        let update = updates[0];

        // The agent data (2876–2878): the wearer, sim-approved, and the call
        // site's zero transaction.
        assert_eq!(update.agent_data.agent_id, wearer(), "the recipient");
        assert!(update.agent_data.sim_approved, "sim approved");
        assert_eq!(
            update.agent_data.transaction_id,
            Uuid::nil(),
            "the call site's zero transaction"
        );

        assert_eq!(update.inventory_data.len(), 1, "the one block");
        let block = &update.inventory_data[0];
        let asset = services.stored_asset();
        assert_eq!(block.item_id, worn_item(), "the saved item");
        assert_eq!(block.asset_id, asset.id, "the asset the save stored");
        assert_eq!(block.folder_id, object_folder(), "the folder as read back");
        assert_eq!(
            block.creator_id,
            item_creator(),
            "the item's own creator, not the asset's wearer"
        );
        assert_eq!(block.owner_id, wearer());
        assert_eq!(block.group_id, group_id());
        assert!(block.group_owned, "the row as read back");

        // The five masks (2886–2900), the wire's OwnerMask being
        // CurrentPermissions and its NextOwnerMask being NextPermissions.
        assert_eq!(block.base_mask, PERMS_BASE);
        assert_eq!(block.owner_mask, PERMS_BASE);
        assert_eq!(block.next_owner_mask, PERMS_BASE & NEXT_OWNER_MASK);
        assert_eq!(block.everyone_mask, PERMS_BASE & EVERYONE_MASK);
        assert_eq!(block.group_mask, PERMS_BASE & GROUP_MASK);

        // The flags: the row's cleared flags, and the wire mask at 2901 cuts
        // the slam-sale bit 12 and keeps `ObjectHasMultipleItems` 21.
        assert_eq!(
            block.flags, 2_097_152,
            "0x0020_00ff cuts the slam-sale bit and keeps multiple-items"
        );

        assert_eq!(block.type_, ASSET_TYPE_OBJECT as i8);
        assert_eq!(block.inv_type, INV_TYPE_OBJECT as i8);
        assert_eq!(block.sale_type, 2);
        assert_eq!(block.sale_price, 137);
        assert_eq!(block.name, wire_text("Worn attachment"));
        assert_eq!(block.description, wire_text("what the wearer has on"));
        assert_eq!(block.creation_date, 1_700_000_000);
    }

    /// `Utils.StringToBytes256`'s shape the packet's text fields carry: the
    /// text's bytes and one NUL terminator (`buy_drive.rs`'s helper).
    fn wire_text(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    /// 1058–1059: `GetItem` answers null for a refusal and for an exception the
    /// connector catches, and the client maps a transport failure to the same
    /// `None`, so both legs are the pin's null. The branch writes nothing and
    /// the worker keeps draining.
    ///
    /// Expectation source: `XInventoryServicesConnector.GetItem` 536–560 at
    /// Pin10, and 1059's `if (item is not null)`.
    #[tokio::test]
    async fn nothing_is_written_when_the_service_has_no_item_for_the_wearer() {
        // The two shapes of the pin's null: a refusal, and a true result with
        // no item element. Both reach the client as `Ok(None)` and both take
        // the same branch, so both are run.
        for answer in [ItemAnswer::Refused, ItemAnswer::Missing] {
            let (base, services) = mock_services(answer, Answer::Admitted, false).await;
            let (inventory, assets) = mock_clients(&base);
            let frame = test_frame();
            let log = one_job(&frame, inventory, assets).await;

            assert_eq!(
                services.paths(),
                ["/xinventory"],
                "the read and nothing else, for a {answer:?}"
            );
            assert!(
                services.forms()[0].contains("METHOD=GETITEM"),
                "the one form is the read"
            );
            assert!(
                log.contains("ferroan-region: the inventory service had no item"),
                "the null leaves a readout naming the item and the wearer: {log}"
            );
            assert!(
                log.contains(&worn_item().to_string()) && log.contains(&wearer().to_string()),
                "the readout names both: {log}"
            );
        }
    }

    /// 1061–1065: the item belongs to another agent, so this attachment's save
    /// is not this agent's to write. The pin logs it at debug and returns; the
    /// module's own owner guard (`InventoryAccessModule.cs` 424) can no longer
    /// fire from here, because this is the same comparison it makes.
    ///
    /// Expectation source: `AttachmentsModule.UpdateKnownItem` 1061–1065 at
    /// Pin10.
    #[tokio::test]
    async fn nothing_is_written_when_the_item_belongs_to_another_agent() {
        let (base, services) = mock_services(ItemAnswer::OtherOwned, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        let log = one_job(&frame, inventory, assets).await;

        assert_eq!(
            services.paths(),
            ["/xinventory"],
            "the read and nothing else: no asset is stored and the item is not rewritten"
        );
        assert!(
            log.contains("ferroan-region: attachment item"),
            "the refusal leaves a readout: {log}"
        );
        assert!(
            log.contains(&stranger().to_string()) && log.contains(&wearer().to_string()),
            "the readout names the owner it found and the wearer it was for: {log}"
        );
    }

    /// `UpdateInventoryItemAsset` discards `AssetService.Store`'s answer
    /// (`InventoryAccessModule.cs` 431), so a refused store leaves the item
    /// pointing at an asset the service never took and 1105's `if` still holds:
    /// the item is rewritten and the reply still goes. The readout is
    /// Ferroan's, following `buy_drive.rs` 183–194.
    #[tokio::test]
    async fn a_refused_store_leaves_a_readout_and_the_item_is_still_rewritten() {
        let (base, services) = mock_services(ItemAnswer::Worn, Answer::Admitted, true).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();
        let log = one_job(&frame, inventory, assets).await;

        assert_eq!(
            services.paths(),
            ["/xinventory", "/assets/", "/xinventory"],
            "the refusal costs the store, not the repoint"
        );
        assert!(
            log.contains("was not stored") && log.contains("still points at it"),
            "the readout names the asset and the item it left pointing at it: {log}"
        );
        let refused_asset = services.stored_asset().id;
        let refused_text = refused_asset.to_string();
        assert!(
            log.contains(&refused_text),
            "the readout names the asset id: {log}"
        );
        let update = fields_of(&services.forms()[1]);
        assert_eq!(
            update.get("AssetID").map(String::as_str),
            Some(refused_text.as_str()),
            "the item is repointed at the asset the store refused"
        );
    }

    /// A refused and a failed update each leave a readout, and in both the
    /// reply at 1106 still goes, because the module's guard — a non-null item,
    /// a non-null asset and a matching owner — is satisfied by this point
    /// whatever the service said.
    ///
    /// Expectation source: `InventoryAccessModule.UpdateInventoryItemAsset`
    /// 422–440 at Pin10, which discards both service answers and returns true.
    #[tokio::test]
    async fn a_refused_and_a_failed_update_each_leave_a_readout_and_the_reply_still_goes() {
        for (answer, words) in [
            (Answer::Refused, "refused the update"),
            (Answer::Down, "failed:"),
        ] {
            let (base, services) = mock_services(ItemAnswer::Worn, answer, false).await;
            let (inventory, assets) = mock_clients(&base);
            let frame = test_frame();
            let feed = attach(&frame, wearer()).await;
            let log = one_job(&frame, inventory, assets).await;

            assert_eq!(
                services.paths(),
                ["/xinventory", "/assets/", "/xinventory"],
                "the failure costs the answer, not the write, for a {answer:?}"
            );
            assert!(
                log.contains("ferroan-region: the inventory") && log.contains(words),
                "the leg leaves its own readout for a {answer:?}: {log}"
            );
            assert!(
                log.contains(&worn_item().to_string()),
                "the readout names the item whose update failed: {log}"
            );

            let packets = delivered(&feed).await;
            assert!(
                packets
                    .iter()
                    .any(|packet| matches!(packet, AvatarPacket::CreateUpdate(_))),
                "the reply still goes for a {answer:?}"
            );
        }
    }

    /// The region stop's bounded wait: the signal ends the taking, the drain
    /// finishes the jobs the frame already handed over, and the wait is the five
    /// seconds `region.attachment-save-drain` bounds. The pin has no shutdown
    /// save at all — `Scene.Close()` never derezes attachments — so what this
    /// pins is Ferroan's, and a save the drain did not reach is lost the way the
    /// pin loses every one at process shutdown.
    #[tokio::test]
    async fn the_region_stop_drains_the_queued_saves() {
        let (base, services) = mock_services(ItemAnswer::Worn, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(job()).await.unwrap();
        tx.send(job()).await.unwrap();
        let mut worker =
            SaveWorker::spawn(rx, inventory, assets, Arc::clone(&frame), REGION_HANDLE);
        worker.stop().await;
        drop(tx);

        let assets = services.stored_assets();
        assert_eq!(
            assets.len(),
            2,
            "both queued saves ran before the drain ended the worker"
        );
        assert!(
            assets
                .iter()
                .all(|asset| asset.creator_id == wearer().to_string()),
            "each save stored its own asset for the wearer"
        );
        let forms = services.forms();
        let methods: Vec<String> = forms
            .iter()
            .map(|body| form_field(body, "METHOD"))
            .collect();
        assert_eq!(
            methods,
            ["GETITEM", "UPDATEITEM", "GETITEM", "UPDATEITEM"],
            "the two saves in the order they were queued"
        );
        assert!(
            assets[0].id != assets[1].id,
            "UUID.Random() at Scene.Inventory.cs 1650 gives each save its own asset"
        );
    }

    /// The drop count for the drain's own id in the process-wide ferroan-diag
    /// readout. The counter is the witness rather than the line, because the
    /// rate limit suppresses a duplicate line while always incrementing the
    /// count — a second crossing in one process still moves it.
    fn drain_hits() -> u64 {
        let needle = format!(
            "ferroan_limit_hits_total{{limit=\"{}\",action=\"drop\"}} ",
            ferroan_diag::REGION_ATTACHMENT_SAVE_DRAIN
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The drain bound crossing, which the case above cannot reach: a service
    /// that never answers holds the worker inside `save()` past the five
    /// seconds `region.attachment-save-drain` bounds, so the wait times out, the
    /// readout is the worker's own last line and the task is aborted. The pin has
    /// no equivalent — `Scene.Close()` never derezes attachments — so what this
    /// pins is Ferroan's bound, and the crossing is reachable in production
    /// rather than only here: `post_raw` sets a per-request thirty-second
    /// timeout that overrides the client builder's, so a service that stops
    /// answering holds the worker well past the bound instead of giving up with
    /// it.
    ///
    /// The clock is real, not paused: this case is about an actual wait, and a
    /// virtual one would let the auto-advance fire inside the mock service's own
    /// I/O.
    ///
    /// Expectation source: [`SaveWorker::stop`]'s timeout arm and
    /// `docs/limits/region.attachment-save-drain.md`. The readout's two figures
    /// are read from [`STOP_BOUND`] rather than written out, so the case pins
    /// that the line reports the bound the wait actually used.
    #[tokio::test]
    async fn the_drain_bound_ends_a_save_the_service_never_answers() {
        let (base, services) = mock_services(ItemAnswer::Hangs, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();

        let lines = Arc::new(Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(CapturedLines(Arc::clone(&lines)))
            .finish();
        let _guard = ferroan_testkit::log_capture::set_default(subscriber);

        let (tx, rx) = tokio::sync::mpsc::channel(4);
        tx.send(job()).await.unwrap();
        // The sender stays alive across the stop: dropping it first would close
        // the queue, and a closed queue ends the drain without crossing anything.
        let mut worker =
            SaveWorker::spawn(rx, inventory, assets, Arc::clone(&frame), REGION_HANDLE);

        let before = drain_hits();
        worker.stop().await;
        drop(tx);

        // The bound was crossed inside a save and not over a queued job: the
        // service took the item's form and never answered it.
        assert_eq!(
            services.paths(),
            ["/xinventory"],
            "the worker was in flight at the item's GETITEM when the bound expired"
        );
        assert_eq!(
            drain_hits(),
            before + 1,
            "the crossing is counted once, under the drain's own id"
        );
        assert!(
            services.stored_assets().is_empty(),
            "a save the drain did not reach writes nothing, so the item keeps the asset it had"
        );
        assert!(
            worker.task.is_finished(),
            "the task was ended rather than left running past the bound, which is what every other worker a region stop meets does"
        );

        let millis = u64::try_from(STOP_BOUND.as_millis()).unwrap_or(u64::MAX);
        let log = String::from_utf8(
            lines
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        )
        .unwrap();
        assert!(
            log.contains(&format!(
                "limit {} hard drop configured={millis} observed={millis} route=attachment-save-drain",
                ferroan_diag::REGION_ATTACHMENT_SAVE_DRAIN
            )),
            "the readout names the id, the kind, the action, the bound and the step: {log}"
        );
    }

    /// 1082's Move force, which the fixture's masks hide. `item.NextPermissions`
    /// is `permsBase & grp.RootPart.NextOwnerMask | (uint)PermissionMask.Move`
    /// (1082), and the force is the one write in this fold that is not a
    /// narrowing. `NEXT_OWNER_MASK` carries Move, so under it
    /// `(PERMS_BASE & NEXT_OWNER_MASK) | PERM_MOVE` equals `PERMS_BASE &
    /// NEXT_OWNER_MASK` and a fold that dropped 1079's and 1082's Move would
    /// answer the same on every case above — no fixture then exercises a root
    /// whose next-owner mask lacks Move. This is that root: the wire's
    /// `NextPermissions` must carry the bit the mask omits, and the other four
    /// words must not move, which is what says the case differs from the one
    /// above only in the mask.
    ///
    /// Expectation source: `AttachmentsModule.cs` 1074–1084 at Pin10
    /// `7dbaf74dd6` — 1079 `permsBase |= (uint)PermissionMask.Move`, then 1082
    /// the narrowing and the second force.
    #[tokio::test]
    async fn the_fold_forces_move_onto_next_a_root_mask_omits() {
        let (base, services) = mock_services(ItemAnswer::Worn, Answer::Admitted, false).await;
        let (inventory, assets) = mock_clients(&base);
        let frame = test_frame();

        let mut save = job();
        // Transfer and nothing else: no Move bit for 1082's force to find.
        save.group.parts[0].next_owner_mask = PERM_TRANSFER;

        one_job_with(&frame, inventory, assets, save).await;

        let forms = services.forms();
        let methods: Vec<String> = forms
            .iter()
            .map(|body| form_field(body, "METHOD"))
            .collect();
        assert_eq!(methods, ["GETITEM", "UPDATEITEM"], "one save ran");
        let update = fields_of(&forms[1]);
        let text = |key: &str| {
            update
                .get(key)
                .cloned()
                .unwrap_or_else(|| panic!("the update body carries no {key}"))
        };
        // Without 1082's `| PermissionMask.Move` the narrowing leaves Transfer
        // alone and this reddens; with it the Move bit is there though the root
        // never named it.
        assert_eq!(
            text("NextPermissions"),
            ((PERMS_BASE & PERM_TRANSFER) | PERM_MOVE).to_string(),
            "1082 narrows by the root's mask and forces Move on, which that mask omits"
        );
        assert_eq!(text("BasePermissions"), PERMS_BASE.to_string(), "1080");
        assert_eq!(text("CurrentPermissions"), PERMS_BASE.to_string(), "1081");
        assert_eq!(
            text("EveryOnePermissions"),
            (PERMS_BASE & EVERYONE_MASK).to_string(),
            "1083"
        );
        assert_eq!(
            text("GroupPermissions"),
            (PERMS_BASE & GROUP_MASK).to_string(),
            "1084"
        );
    }
}
